#!/usr/bin/python3
"""Actual installed GTK package, unprivileged isolated node on each baseline OS."""
import json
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

# Exercise the installed public-profile UI boundary with a real pinned profile.
# The deliberately unreachable loopback finality witnesses must fail closed: no
# numeric public balance and no funding action may be exposed.
with tempfile.TemporaryDirectory(prefix='dainet-installed-public-gui-') as name:
    folder=Path(name);config=folder/'config.toml'
    config.write_text(f'schema_version=1\nmode="private"\nsharing=false\ndata_dir="{folder}/data"\ncache_dir="{folder}/cache"\nsocket_path="{folder}/run/control.sock"\n')
    daemon=subprocess.Popen(['/usr/bin/dainetd','--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    bootstrap_client=Client(str(config))
    try:
        end=time.monotonic()+15
        while time.monotonic()<end:
            try:bootstrap_client.call('snapshot');break
            except RuntimeError:time.sleep(.1)
        else:raise AssertionError('identity bootstrap daemon did not start')
    finally:
        bootstrap_client.close();daemon.terminate();daemon.wait(timeout=5)

    identity=json.loads(subprocess.check_output(
        ['/usr/bin/dainet','--config',str(config),'identity','show','--json'],text=True))
    bootstrap=f"/ip4/127.0.0.1/tcp/9/p2p/{identity['peer_id']}"
    profile={
        'schema_version':1,
        'kind':'invited-testnet',
        'network_id':'installed-public-candidate',
        'genesis_hash':'11'*32,
        'chain_id':'dainet-'+'11'*20,
        'checkpoint_height':2,
        'trusted_checkpoint':'22'*32,
        'trust_period_seconds':86400,
        'maximum_header_age_seconds':5,
        'reservation_genesis':'33'*32,
        'work_policy':'44'*32,
        'protocol':'/dainet/identify/6',
        'bootstrap':[bootstrap],
        'relays':[],
        'finality_sources':['http://127.0.0.1:9','http://127.0.0.1:10'],
    }
    profile_input=folder/'profile-input.json';profile_input.write_text(json.dumps(profile))
    profile_output=folder/'profile-output';profile_output.mkdir(mode=0o700)
    fingerprint=subprocess.check_output([
        '/usr/lib/dainet/operator/dainet-profile-generate',str(profile_input),str(profile_output)
    ],text=True).strip()
    assert len(fingerprint)==64
    profile=json.loads((profile_output/'network-profile.json').read_text())
    config.write_text(
        'schema_version=1\n'
        'mode="public-testnet"\n'
        'sharing=false\n'
        'production_enabled=false\n'
        f'data_dir={json.dumps(str(folder/"data"))}\n'
        f'cache_dir={json.dumps(str(folder/"cache"))}\n'
        f'socket_path={json.dumps(str(folder/"run/control.sock"))}\n'
        f'trusted_profile_fingerprint={json.dumps(fingerprint)}\n'
        '[network]\n'
        'mode="public-testnet"\n'
        'serve_storage=false\n'
        'serve_compute=false\n'
        'listen=["/ip4/127.0.0.1/tcp/0"]\n'
        f'bootstrap={json.dumps([bootstrap])}\n'
        f'allowlist={json.dumps([identity["node_id"]])}\n'
        '[network_profile]\n'
        +''.join(f'{key}={json.dumps(value)}\n' for key,value in profile.items())
    )
    validated=subprocess.check_output(
        ['/usr/bin/dainet','--config',str(config),'config','validate'],text=True)
    assert validated.strip()=='Configuration valid (public-testnet, sharing disabled).'
    daemon=subprocess.Popen(['/usr/bin/dainetd','--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    client=Client(str(config));window=None
    try:
        end=time.monotonic()+15
        while time.monotonic()<end:
            try:
                state=client.call('snapshot')
                if state['release_stage']=='invited-public-testnet-candidate':break
            except RuntimeError:pass
            time.sleep(.1)
        else:raise AssertionError('installed public-profile daemon did not start')
        application.client=client
        window=Window(application,client,Preferences(str(config),folder/'preferences'))
        def wait_public(predicate):
            end=time.monotonic()+15
            while time.monotonic()<end:
                while Gtk.events_pending():Gtk.main_iteration_do(False)
                if predicate():return
                time.sleep(.01)
            raise AssertionError(window.status.get_text())
        window.refresh();wait_public(lambda:window.state is not None and not window.busy)
        credits=client.call('credits')
        assert window.state['release_stage']=='invited-public-testnet-candidate'
        assert not window.state['public_network_ready']
        assert credits['public_account']['status']=='unavailable'
        assert window.credit_values['public'].get_text()=='Unavailable — unavailable'
        assert not window.funding_button.get_sensitive()
        assert 'Public-network candidate' in window.notice.get_text()
        assert 'not accepted production' in window.notice.get_text()
        print('DESKTOP_INSTALLED_PUBLIC_PROFILE_FAIL_CLOSED_FUNDING_GATE_PASS',flush=True)
    finally:
        if window and not window.closed:window.destroy()
        client.close();daemon.terminate();daemon.wait(timeout=5)
subprocess.run(['/usr/bin/python3',str(Path(__file__).with_name('desktop-operations.py')),'--installed'],check=True,timeout=150)

subprocess.run(['/usr/bin/python3',str(Path(__file__).with_name('desktop-resources.py')),'--installed','--inference-accessibility'],check=True,timeout=150)
