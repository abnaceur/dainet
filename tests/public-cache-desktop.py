#!/usr/bin/python3
"""Actual source GTK cache consent against an existing live public fixture."""
import argparse, json, os, select, subprocess, sys, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('config'); p.add_argument('root')
p.add_argument('--phase', choices=['configure', 'stop'], required=True)
p.add_argument('--xvfb', required=True)
p.add_argument('--cli', default=str(ROOT / 'target/debug/dainet'))
args = p.parse_args()
assert os.geteuid() != 0
server = subprocess.Popen([args.xvfb, '-screen', '0', '1280x1024x24', '-nolisten', 'tcp', '-displayfd', '1'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
assert select.select([server.stdout], [], [], 10)[0]
os.environ['DISPLAY'] = ':' + server.stdout.readline().decode().strip()
sys.path.insert(0, str(ROOT / 'desktop'))
from app import App, Window, Gtk, GLib
from client import Client
from preferences import Preferences
from gi.repository import Gio

client = Client(args.config, args.cli)
app = App(client); app.set_flags(Gio.ApplicationFlags.NON_UNIQUE); app.register(None)
window = Window(app, client, Preferences(args.config, Path(args.config).parent / 'cache-desktop-preferences.json'))
reviews = []

def wait(predicate, seconds=60):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        while Gtk.events_pending(): Gtk.main_iteration_do(False)
        if predicate(): return
        time.sleep(.02)
    raise AssertionError(window.status.get_text())

def respond(title, response, expected):
    for dialog in Gtk.Window.list_toplevels():
        if isinstance(dialog, Gtk.MessageDialog) and dialog.get_property('text') == title:
            text = dialog.get_property('secondary-text')
            assert dialog.get_default_widget().get_label() in ('_Cancel', 'Cancel')
            for part in expected: assert part in text, (part, text)
            reviews.append(text); dialog.response(response); return False
    return True

def click(button, title, accept, expected):
    assert button.get_sensitive(), button.get_label()
    previous = len(reviews)
    GLib.timeout_add(25, respond, title, Gtk.ResponseType.OK if accept else Gtk.ResponseType.CANCEL, expected)
    button.clicked()
    wait(lambda: len(reviews) == previous + 1 and not window.busy)

try:
    wait(lambda: window.state is not None and not window.busy, 30)
    window.stack.set_visible_child_name('models')
    assert window.stored_model_choice.set_active_id(args.root)
    before = client.call('credits')['public_account']
    requests = client.call('public-requests')['requests']
    original = Path(args.config).read_bytes()
    cache_review = ['No automatic credit spending or earnings', 'node restart', args.root]
    if args.phase == 'configure':
        window.cache_cycle_bytes.set_value(65540); window.cache_interval.set_value(5)
        cache_review += ['65,540 bytes', '5 seconds', 'failed attempts also consume']
        click(window.cache_repair_button, 'Review automatic cache repair?', False, cache_review)
        assert Path(args.config).read_bytes() == original
        click(window.storage_sharing_button, 'Disable storage sharing?', False, ['disable automatic cache repair', 'Existing content remains'])
        assert Path(args.config).read_bytes() == original
        click(window.cache_repair_button, 'Review automatic cache repair?', True, cache_review)
        snapshot = client.call('snapshot')
        assert snapshot['saved_cache_repair']['enabled'] and snapshot['saved_cache_repair']['roots'] == [args.root]
        assert snapshot['saved_cache_repair']['max_cycle_bytes'] == 65540
        assert snapshot['restart_pending'] and snapshot['saved_storage_serving']
    else:
        assert 'verified local copy' in window.cache_status.get_text()
        click(window.cache_stop_button, 'Review automatic cache repair?', False, cache_review)
        assert Path(args.config).read_bytes() == original
        click(window.cache_stop_button, 'Review automatic cache repair?', True, cache_review)
        snapshot = client.call('snapshot')
        assert not snapshot['saved_cache_repair']['enabled'] and snapshot['saved_cache_repair']['roots'] == [args.root]
        click(window.cache_remove_button, 'Review automatic cache repair?', True, ['Selected models:\nNone', 'keeps existing files'])
        snapshot = client.call('snapshot')
        assert not snapshot['saved_cache_repair']['enabled'] and snapshot['saved_cache_repair']['roots'] == []
        click(window.storage_sharing_button, 'Disable storage sharing?', True, ['disable automatic cache repair', 'Existing content remains'])
        snapshot = client.call('snapshot')
        assert not snapshot['saved_storage_serving'] and snapshot['saved_sharing']
    after = client.call('credits')['public_account']
    assert (after['available'], after['sequence']) == (before['available'], before['sequence'])
    assert client.call('public-requests')['requests'] == requests
    print(json.dumps({'scope': 'source GTK with real local public daemons; no independent acceptance', 'passed': True, 'phase': args.phase, 'reviews': len(reviews), 'cancel_preserved_config': True, 'public_balance_unchanged': True}), flush=True)
finally:
    window.destroy(); client.close(); server.terminate(); server.wait(timeout=5)
