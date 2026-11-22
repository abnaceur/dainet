#!/usr/bin/python3
"""Actual GTK finite-consent cancellation and stop against the live campaign."""
import argparse, json, os, select, subprocess, sys, time
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('config'); p.add_argument('root'); p.add_argument('--xvfb', required=True)
p.add_argument('--cli', default=str(ROOT / 'target/debug/dainet'))
args = p.parse_args()
assert os.geteuid() != 0
server = subprocess.Popen([args.xvfb, '-screen', '0', '1280x900x24', '-nolisten', 'tcp', '-displayfd', '1'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
assert select.select([server.stdout], [], [], 10)[0]
os.environ['DISPLAY'] = ':' + server.stdout.readline().decode().strip()
sys.path.insert(0, str(ROOT/'desktop'))
from app import App, Window, Gtk, GLib
from client import Client
from preferences import Preferences
from gi.repository import Gio
client = Client(args.config, args.cli)
app = App(client); app.set_flags(Gio.ApplicationFlags.NON_UNIQUE); app.register(None)
window = Window(app, client, Preferences(args.config, Path(args.config).parent/'replica-desktop-preferences.json'))
reviews = []


def wait(predicate, seconds=90):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        while Gtk.events_pending(): Gtk.main_iteration_do(False)
        if predicate(): return
        time.sleep(.02)
    raise AssertionError(window.status.get_text())


def answer_consent(response):
    for dialog in Gtk.Window.list_toplevels():
        if not isinstance(dialog, Gtk.Dialog): continue
        if dialog.get_title() == 'Bounded storage renewals':
            assert dialog.get_default_widget().get_label() == 'Cancel'
            dialog.response(Gtk.ResponseType.OK)
            return True
        if isinstance(dialog, Gtk.MessageDialog) and dialog.get_property('text') == 'Authorize these bounded storage renewals?':
            text = dialog.get_property('secondary-text')
            for required in ['Total ceiling: 80', 'Maximum attempts: 2', 'Allowed providers:', 'Exact chunks:', args.root, 'full ceiling even if refunded', 'Already-started work can be charged']:
                assert required in text, (required, text)
            assert dialog.get_default_widget().get_label() in ('Cancel', '_Cancel')
            reviews.append(text); dialog.response(response); return False
    return True


try:
    wait(lambda: window.state is not None and not window.busy, 30)
    window.stack.set_visible_child_name('models')
    assert window.stored_model_choice.set_active_id(args.root)
    window.custody_seconds.set_value(30); window.custody_response.set_value(15)
    before = client.call('public-replica-list')['policies']
    credits = client.call('credits')['public_account']
    GLib.timeout_add(25, answer_consent, Gtk.ResponseType.CANCEL)
    window.replica_button.clicked()
    wait(lambda: not window.busy and 'Storage plan cancelled.' in window.status.get_text())
    assert client.call('public-replica-list')['policies'] == before
    after = client.call('credits')['public_account']
    assert (after['available'], after['sequence']) == (credits['available'], credits['sequence'])
    GLib.timeout_add(25, answer_consent, Gtk.ResponseType.OK)
    window.replica_button.clicked()
    wait(lambda: not window.busy and 'Storage plan approved:' in window.status.get_text())
    rows = client.call('public-replica-list')['policies']
    added = next(r for r in rows if r['id'] not in {r['id'] for r in before})
    assert len(rows) == len(before) + 1
    def stop_dialogs():
        for dialog in Gtk.Window.list_toplevels():
            if isinstance(dialog, Gtk.Dialog) and dialog.get_title() == 'Storage renewal plans':
                def choose(widget):
                    if isinstance(widget, Gtk.ComboBoxText): assert widget.set_active_id(added['id'])
                    if isinstance(widget, Gtk.Container):
                        for child in widget.get_children(): choose(child)
                choose(dialog); dialog.response(Gtk.ResponseType.OK); return True
            if isinstance(dialog, Gtk.MessageDialog) and dialog.get_property('text') == 'Storage renewal plan':
                assert 'Already-started work may still be charged' in dialog.get_property('secondary-text')
                assert dialog.get_default_widget().get_label() == 'Close'
                dialog.response(Gtk.ResponseType.OK); return False
        return True
    GLib.timeout_add(25, stop_dialogs)
    window.replica_history_button.clicked()
    wait(lambda: not window.busy and 'Storage plan stopped;' in window.status.get_text())
    stopped = client.call('public-replica-status', {'id': added['id']})
    assert stopped['stopped'] and stopped['allocated_ceiling'] <= 80
    print(json.dumps({'passed': True, 'default_cancel_and_unchanged_balance': True,
                      'review_count': len(reviews), 'stopped': stopped,
                      'scope': 'actual source GTK and same-host peers; no installed or independent claim'}))
finally:
    window.destroy(); client.close(); server.terminate(); server.wait(timeout=5)
