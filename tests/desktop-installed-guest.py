#!/usr/bin/python3
"""Actual installed GTK package, unprivileged isolated node on each baseline OS."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

assert os.geteuid() != 0
sys.path.insert(0, '/usr/lib/dainet/desktop')
from app import App, Window, Gtk
from client import Client
from preferences import Preferences
from gi.repository import Gio

# Minimal installations may omit GTK recommendations. The desktop package must
# supply the accessibility bus itself; a local Atk object alone is insufficient.
accessibility = Gio.DBusProxy.new_for_bus_sync(
    Gio.BusType.SESSION, Gio.DBusProxyFlags.NONE, None,
    'org.a11y.Bus', '/org/a11y/bus', 'org.a11y.Bus', None)
address = accessibility.call_sync('GetAddress', None, Gio.DBusCallFlags.NONE, 5000, None).unpack()[0]
assert isinstance(address, str) and address.startswith('unix:'), 'accessibility bus unavailable'
print('DESKTOP_INSTALLED_ACCESSIBILITY_BUS_GATE_PASS', flush=True)

with tempfile.TemporaryDirectory(prefix='dainet-installed-gui-') as name:
    folder=Path(name);config=folder/'config.toml'
    config.write_text(f'schema_version=1\nmode="private"\nsharing=false\ndata_dir="{folder}/data"\ncache_dir="{folder}/cache"\nsocket_path="{folder}/run/control.sock"\n')
    daemon=subprocess.Popen(['/usr/bin/dainetd','--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    client=Client(str(config));window=None
    try:
        end=time.monotonic()+15
        while time.monotonic()<end:
            try:client.call('snapshot');break
            except RuntimeError:time.sleep(.1)
        else:raise AssertionError('installed daemon did not start')
        application=App(client);application.register(None)
        window=Window(application,client,Preferences(str(config),folder/'preferences'))
        def wait(predicate):
            end=time.monotonic()+15
            while time.monotonic()<end:
                while Gtk.events_pending():Gtk.main_iteration_do(False)
                if predicate():return
                time.sleep(.01)
            raise AssertionError(window.status.get_text())
        window.refresh();wait(lambda:window.state is not None and not window.busy)
        assert window.pause_button.get_sensitive() and window.apply_button.get_sensitive()
        assert not window.state['sharing'] and not window.state['public_network_ready']
        assert window.tray.indicator is not None
        window.tray.pause_item.activate();wait(lambda:not window.busy and window.state['paused'])
        assert client.call('snapshot')['paused']
        window.tray.pause_item.activate();wait(lambda:not window.busy and not window.state['paused'])
        window.tray.stale();assert not window.tray.pause_item.get_sensitive()
        window.tray.change_pause(None);assert not client.call('snapshot')['paused']
        window.refresh();wait(lambda:not window.busy)
        print('DESKTOP_INSTALLED_INDICATOR_AND_REAL_NODE_PAUSE_GATE_PASS',flush=True)
        assert client.call('credits')['report'] is None
        assert window.credit_values['public'].get_text()=='Unavailable — no verified public network'
        assert window.credit_values['available'].get_text()=='Not configured'
        window.pause_button.clicked();wait(lambda:not window.busy and window.state['paused'])
        window.pause_button.clicked();wait(lambda:not window.busy and not window.state['paused'])
        window.stack.set_visible_child_name('settings')
        window.close_choice.set_active_id('pause');window.save_preferences.clicked()
        window.request_close();wait(lambda:window.closed)
        assert client.call('snapshot')['paused']
        print('DESKTOP_INSTALLED_UNPRIVILEGED_GTK_PAUSE_CLOSE_GATE_PASS',flush=True)
    finally:
        if window and not window.closed:window.destroy()
        client.close();daemon.terminate();daemon.wait(timeout=5)
subprocess.run(['/usr/bin/python3',str(Path(__file__).with_name('desktop-operations.py')),'--installed'],check=True,timeout=150)

subprocess.run(['/usr/bin/python3',str(Path(__file__).with_name('desktop-resources.py')),'--installed','--inference-accessibility'],check=True,timeout=150)
