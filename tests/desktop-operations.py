#!/usr/bin/python3
"""Actual GTK actions against two private daemons; caller supplies the X display."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

assert os.geteuid() != 0
root = Path(__file__).resolve().parent.parent
installed = '--installed' in sys.argv
sys.path.insert(0, '/usr/lib/dainet/desktop' if installed else str(root / 'desktop'))
from app import App, Window, Gtk, GLib
from client import Client
from preferences import Preferences
from bridge import command
from gi.repository import Gio

cli = '/usr/bin/dainet' if installed else str(root / 'target/debug/dainet')
binary = '/usr/bin/dainetd' if installed else str(root / 'target/debug/dainetd')
for op in ('job-status', 'job-cancel', 'peer-ban', 'peer-unban'):
    for arguments in ({}, {'job': '../../etc/shadow'}, {'peer': '--help'}, {'job': '0' * 32, 'config': '/etc/shadow'}):
        try:
            command({'version': 1, 'id': 1, 'operation': op, 'arguments': arguments})
        except ValueError:
            pass
        else:
            raise AssertionError('unbounded operation accepted')

with tempfile.TemporaryDirectory(prefix='dn-gui-operations-') as name:
    folder = Path(name)
    nodes = []
    processes = []
    window = None

    def wait(predicate, message, seconds=35):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            if predicate():
                return
            time.sleep(.04)
        raise AssertionError(message + (': ' + window.status.get_text() if window else ''))

    def start(node):
        log = (node['home'] / 'daemon.log').open('ab')
        process = subprocess.Popen([binary, '--config', str(node['config'])], stdout=log, stderr=log)
        processes.append((process, log))
        node['process'] = process
        def ready():
            try:
                return bool(node['client'].call('snapshot')['network']['listeners'])
            except RuntimeError:
                return False
        wait(ready, 'daemon listener')

    def respond(value, before=None):
        for dialog in Gtk.Window.list_toplevels():
            if isinstance(dialog, Gtk.MessageDialog):
                if before:
                    before()
                dialog.response(value)
                return False
        return True

    try:
        for index in range(2):
            home = folder / str(index)
            home.mkdir(mode=0o700)
            config = home / 'config.toml'
            env = dict(os.environ, XDG_DATA_HOME=str(home / 'data'), XDG_CACHE_HOME=str(home / 'cache'), XDG_RUNTIME_DIR=str(home / 'run'))
            subprocess.run([cli, '--config', str(config), 'init', '--user'], env=env, check=True, stdout=subprocess.DEVNULL)
            identity = json.loads(subprocess.check_output([cli, '--config', str(config), 'identity', 'show', '--json']))
            nodes.append({'home': home, 'config': config, 'client': Client(str(config), cli), **identity})
        bootstrap = []
        for node in nodes:
            with node['config'].open('a') as target:
                target.write('\n[network]\nlisten=["/ip4/127.0.0.1/tcp/0"]\nallowlist=' + json.dumps([n['node_id'] for n in nodes]) + '\nbootstrap=' + json.dumps(bootstrap) + '\n')
            start(node)
            bootstrap = [node['client'].call('snapshot')['network']['listeners'][0] + '/p2p/' + node['peer_id']]

        owner, remote = nodes
        client = owner['client']
        peer_id = remote['peer_id']
        def peer():
            return next(p for p in client.call('snapshot')['network']['peers'] if p['peer_id'] == peer_id)
        wait(lambda: peer()['connected'], 'real peer connection')
        app = App(client)
        # The caller already owns the normal application ID. This isolated test
        # window must not forward activation to that blocked parent process.
        app.set_flags(Gio.ApplicationFlags.NON_UNIQUE)
        app.register(None)
        window = Window(app, client, Preferences(str(owner['config']), folder / 'preferences'))
        window.refresh()
        wait(lambda: window.state is not None and not window.busy, 'initial snapshot')
        page = window.operation_pages['peers']
        window.stack.set_visible_child_name('peers')
        assert page.choice.get_active_id() == peer_id
        assert page.actions['ban'].get_sensitive() and not page.actions['unban'].get_sensitive()
        GLib.timeout_add(25, respond, Gtk.ResponseType.CANCEL)
        page.actions['ban'].clicked()
        assert not peer()['banned'] and peer()['connected']
        GLib.timeout_add(25, respond, Gtk.ResponseType.OK)
        page.actions['ban'].clicked()
        wait(lambda: not window.busy and peer()['banned'] and not peer()['connected'], 'ban disconnect')
        assert page.actions['unban'].get_sensitive() and not page.actions['ban'].get_sensitive()
        before = owner['config'].read_bytes()
        owner['process'].terminate()
        owner['process'].wait(timeout=5)
        window.refresh()
        wait(lambda: not window.busy, 'failed refresh')
        assert not page.fresh and not any(button.get_sensitive() for button in page.actions.values())
        start(owner)
        assert peer()['banned'] and owner['config'].read_bytes() == before
        assert client.call('snapshot')['node_id'] == owner['node_id']
        window.refresh()
        wait(lambda: not window.busy and page.fresh, 'restart snapshot')
        # Another local administrator changes the peer while the dialog is open.
        GLib.timeout_add(25, respond, Gtk.ResponseType.OK, lambda: client.call('peer-unban', {'peer': peer_id}))
        page.actions['unban'].clicked()
        wait(lambda: not window.busy, 'stale peer action')
        assert not page.fresh and 'state changed' in window.status.get_text()
        window.refresh()
        wait(lambda: not window.busy, 'refresh after external change')
        GLib.timeout_add(25, respond, Gtk.ResponseType.OK)
        page.actions['ban'].clicked()
        wait(lambda: not window.busy and peer()['banned'], 'second ban')
        GLib.timeout_add(25, respond, Gtk.ResponseType.OK)
        page.actions['unban'].clicked()
        wait(lambda: not window.busy and not peer()['banned'] and peer()['connected'], 'unban and reconnect')
        print('DESKTOP_REAL_PEER_BAN_CANCEL_RESTART_STALE_UNBAN_GATE_PASS', flush=True)

        # A real rejected submission creates a terminal job in the daemon's
        # journal; no database fixtures or simulated response are inserted.
        result = subprocess.run([cli, '--config', str(owner['config']), 'job', 'submit', 'blake3:' + '0' * 64, 'test', '--mode', 'local', '--max-tokens', '1'], capture_output=True, timeout=10)
        assert result.returncode != 0
        window.refresh()
        wait(lambda: not window.busy, 'failed job snapshot')
        activity = window.operation_pages['activity']
        assert len(activity.records) == 1
        job_id = activity.choice.get_active_id()
        job = client.call('job-status', {'job': job_id})
        assert job['state'] == 'FAILED' and not activity.actions['cancel'].get_sensitive()
        assert client.call('job-cancel', {'job': job_id})['state'] == 'FAILED'
        assert client.call('credits')['report'] is None
        print('DESKTOP_REAL_FAILED_JOB_INSPECTION_TERMINAL_NOOP_GATE_PASS', flush=True)
    finally:
        if window:
            window.destroy()
        for node in nodes:
            node['client'].close()
        for process, log in processes:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=5)
            log.close()
