"""Job and peer controls using only the bounded, authenticated management client."""
from gi.repository import Gtk

TERMINAL_JOBS = frozenset({'SETTLED', 'CANCELLED', 'EXPIRED', 'FAILED', 'DISPUTED'})


class OperationsPage(Gtk.Box):
    def __init__(self, window, kind):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        self.window = window
        self.kind = kind
        self.records = {}
        self.fresh = False
        self.locked = False
        description = (
            'Recent jobs on this node, including work started outside this window. '
            'Cancellation does not erase completed work or its receipts. Older uncharged local jobs enter signed archives; 256 recent completed local jobs remain available.'
            if kind == 'jobs' else
            'Peers known to this node. Banning disconnects a peer and blocks local '
            'reconnection; it can interrupt jobs and transfers. This is a local decision.'
        )
        self.notice = Gtk.Label(label=description, xalign=0)
        self.notice.set_line_wrap(True)
        self.pack_start(self.notice, False, False, 0)
        self.choice = Gtk.ComboBoxText()
        self.choice.connect('changed', lambda _: self.show_selection())
        self.pack_start(self.choice, False, False, 0)
        row = Gtk.Box(spacing=10)
        self.pack_start(row, False, False, 0)
        self.refresh_button = Gtk.Button(label='Refresh jobs' if kind == 'jobs' else 'Refresh peers')
        self.refresh_button.connect('clicked', lambda _: window.refresh())
        row.pack_start(self.refresh_button, False, False, 0)
        self.actions = {}
        actions = [('cancel', 'Cancel selected job')] if kind == 'jobs' else [('ban', 'Ban peer'), ('unban', 'Unban peer')]
        for action, label in actions:
            button = Gtk.Button(label=label)
            button.connect('clicked', lambda _, selected=action: self.act(selected))
            row.pack_start(button, False, False, 0)
            self.actions[action] = button
        self.details = Gtk.TextView(editable=False, cursor_visible=False, monospace=True)
        self.details.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        scroll = Gtk.ScrolledWindow()
        scroll.add(self.details)
        self.pack_start(scroll, True, True, 0)
        self.status = Gtk.Label(label='Connect to load current node state.', xalign=0)
        self.status.set_line_wrap(True)
        self.pack_start(self.status, False, False, 0)
        self.show_selection()

    def render(self, snapshot):
        selected = self.choice.get_active_id()
        rows = snapshot['jobs'] if self.kind == 'jobs' else (snapshot.get('network') or {}).get('peers', [])
        key = 'id' if self.kind == 'jobs' else 'peer_id'
        self.records = {row[key]: dict(row) for row in rows}
        self.choice.remove_all()
        for identity, row in self.records.items():
            state = row['state'] if self.kind == 'jobs' else ('Banned' if row['banned'] else 'Connected' if row['connected'] else 'Disconnected')
            self.choice.append(identity, f'{state} · {identity}')
        if selected in self.records:
            self.choice.set_active_id(selected)
        elif self.records:
            self.choice.set_active(0)
        self.fresh = True
        self.status.set_text(
            f'{len(rows)} recent jobs (up to 32). Refresh to update.' if self.kind == 'jobs'
            else f'{len(rows)} known peers. Unbanning does not admit an unknown peer or guarantee reconnection.'
        )
        self.show_selection()

    def stale(self):
        self.fresh = False
        self.status.set_text('State could not be verified. Displayed records may be stale; refresh before taking an action.')
        self.update_controls()

    def set_locked(self, value):
        self.locked = value
        self.update_controls()

    def update_controls(self):
        self.refresh_button.set_sensitive(not self.locked)
        row = self.records.get(self.choice.get_active_id())
        enabled = bool(row and self.fresh and not self.locked)
        for action, button in self.actions.items():
            allowed = False
            if enabled:
                allowed = row['state'] not in TERMINAL_JOBS if self.kind == 'jobs' else row['banned'] == (action == 'unban')
            button.set_sensitive(allowed)

    def show_selection(self):
        row = self.records.get(self.choice.get_active_id())
        if not row:
            text = 'No recent jobs.' if self.kind == 'jobs' else 'No peers are configured. No verified public network profile is available.'
        elif self.kind == 'jobs':
            text = (f"Job: {row['id']}\nModel: {row['model']}\nRole: {row['role']}\n"
                    f"State: {row['state']}\nAttempts: {row['attempts']}\n"
                    f"Recorded provisional units: {row['provisional_units']}\nDeadline (Unix seconds): {row['deadline']}")
        else:
            latency = f"{row['latency_ms']} ms (last measured)" if row['latency_ms'] else 'No nonzero measurement available'
            text = (f"Peer: {row['peer_id']}\nNode: {row['node_id']}\n"
                    f"Connection: {'Connected' if row['connected'] else 'Disconnected'}\n"
                    f"Local ban: {'Yes' if row['banned'] else 'No'}\n"
                    f"Signed announcement: {'Fresh' if row['fresh'] else 'Stale or unavailable'}\n"
                    f"Advertises compute: {'Yes' if row['compute'] else 'No'}\nLatency: {latency}")
        self.details.get_buffer().set_text(text)
        self.update_controls()

    def act(self, action):
        if action not in self.actions or not self.actions[action].get_sensitive() or self.window.busy:
            return
        identity = self.choice.get_active_id()
        original = dict(self.records[identity])
        title = 'Cancel this job?' if action == 'cancel' else 'Ban this peer?' if action == 'ban' else 'Unban this peer?'
        explanation = {
            'cancel': 'The daemon will cancel unfinished work if it is still active. Completed work and signed receipts remain in history.',
            'ban': 'This node will disconnect the peer and retain the ban across restarts. Current work involving this peer may fail. Other nodes are unaffected.',
            'unban': 'This removes your local ban. The existing network admission policy still applies; a connection is not guaranteed.',
        }[action]
        dialog = Gtk.MessageDialog(transient_for=self.window, modal=True, message_type=Gtk.MessageType.QUESTION,
                                   buttons=Gtk.ButtonsType.OK_CANCEL, text=title)
        dialog.format_secondary_text(identity + '\n\n' + explanation)
        dialog.set_default_response(Gtk.ResponseType.CANCEL)
        response = dialog.run()
        dialog.destroy()
        if response != Gtk.ResponseType.OK:
            return

        def work():
            # Confirmation names a fixed identity. Refresh before mutation; a
            # changed selection or reordered snapshot cannot redirect the action.
            if self.kind == 'jobs':
                current = self.window.client.call('job-status', {'job': identity})
                if current['id'] != identity or current['model'] != original['model'] or current['role'] != original['role']:
                    raise RuntimeError('Job identity changed. Refresh before retrying.')
                if current['state'] in TERMINAL_JOBS:
                    return f"Job already finished with state {current['state']}. No cancellation was sent."
                result = self.window.client.call('job-cancel', {'job': identity})
                if result['id'] != identity:
                    raise RuntimeError('Cancellation returned a different job. Refresh to inspect its state.')
                return f"Job {identity}: {result['state']}. Completed receipts remain in history."
            snapshot = self.window.client.call('snapshot')
            current = next((peer for peer in (snapshot.get('network') or {}).get('peers', []) if peer['peer_id'] == identity), None)
            if current is None or current['banned'] != original['banned']:
                raise RuntimeError('Peer state changed since review. Refresh before retrying.')
            self.window.client.call('peer-' + action, {'peer': identity})
            return ('Local ban saved for ' if action == 'ban' else 'Local ban removed for ') + identity + '. Refresh shows observed connectivity.'

        self.window.task(work, lambda message: self.window.refresh(message), self.stale)
