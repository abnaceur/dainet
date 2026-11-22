#!/usr/bin/env python3
"""Actual GTK window + real user daemon. Essential controls, not screenshot matching."""
import json,os,select,subprocess,sys,tempfile,time
from pathlib import Path
root=Path(__file__).resolve().parent.parent
assert os.geteuid()!=0
xvfb=sys.argv[1] if len(sys.argv)>1 else 'Xvfb'
xserver=subprocess.Popen([xvfb,'-screen','0','1280x900x24','-nolisten','tcp','-displayfd','1'],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
assert select.select([xserver.stdout],[],[],10)[0]
os.environ['DISPLAY']=':'+xserver.stdout.readline().decode().strip()
sys.path.insert(0,str(root/'desktop'))
try:
    from app import App,Window,Gtk,GLib,read_local_request
    from client import Client
    from bridge import command, bounded_run
    from preferences import Preferences
    import gi
    gi.require_version('Gdk','3.0')
    from gi.repository import Gdk
    for bad in [
        {'version':1,'id':1,'operation':'snapshot','arguments':{'config':'/etc/shadow'}},
        {'version':1,'id':1,'operation':'shell','arguments':{}},
        {'version':1,'id':1,'operation':'sharing-preview','arguments':{'edit':{},'shell':'arbitrary'}},
        {'version':1,'id':1,'operation':'network-join-preview','arguments':{'edit':{},'config':'/etc/shadow'}},
        {'version':1,'id':True,'operation':'snapshot','arguments':{}},
        {'version':1,'id':1,'operation':'model-pin','arguments':{'root':'../../etc/shadow'}},
        {'version':1,'id':1,'operation':'runtime-plan','arguments':{'path':'/etc/shadow'}},
        {'version':1,'id':1,'operation':'runtime-install','arguments':{'expected_lock_sha256':'0'*64,'accept_install':False}},
        {'version':1,'id':1,'operation':'runtime-install','arguments':{'expected_lock_sha256':'0'*64,'accept_install':True,'wheelhouse':'/tmp'}},
        {'version':1,'id':1,'operation':'credits','arguments':{'account':'other-account'}},
        {'version':1,'id':1,'operation':'public-cancel','arguments':{'intent':'00'*32,'accept':False}},
        {'version':1,'id':1,'operation':'public-quote-submit','arguments':{'intent':'00'*32,'accept':True,'maximum_debit':True,'plan_hex':'00'}},
        {'version':1,'id':1,'operation':'public-quote','arguments':{'root':'blake3:'+'00'*32,'prompt':'x','max_tokens':True,'budget':1}},
        {'version':1,'id':1,'operation':'public-pricing-apply','arguments':{'edit':{},'shell':'arbitrary'}},
        {'version':1,'id':1,'operation':'web-ui-url','arguments':{'listen':'0.0.0.0:80'}},
        {'version':1,'id':1,'operation':'public-funding-preview','arguments':{'funding_hex':'0'}},
        {'version':1,'id':1,'operation':'public-funding-preview','arguments':{'funding_hex':'gg'}},
        {'version':1,'id':1,'operation':'public-funding-submit','arguments':{'funding_hex':'00','intent':'0'*64,'maximum_debit':1,'accept':False}},
        {'version':1,'id':1,'operation':'public-funding-submit','arguments':{'funding_hex':'00','intent':'0'*64,'maximum_debit':True,'accept':True}},
    ]:
        try:command(bad)
        except ValueError:pass
        else:raise AssertionError('unsafe helper request accepted')
    download={'root':'blake3:'+'01'*32,'assignment':'02'*32,'profile_fingerprint':'03'*32,'maximum_bytes':271176505,'providers':['1'*40],'accept':True}
    command({'version':1,'id':1,'operation':'public-model-download','arguments':download})
    for changed in [dict(download,accept=False),dict(download,maximum_bytes=True),dict(download,providers=[';touch /tmp/unsafe']),dict(download,providers=['1'*40]*2),dict(download,assignment='x'),dict(download,path='/tmp/model')]:
        try:command({'version':1,'id':1,'operation':'public-model-download','arguments':changed})
        except ValueError:pass
        else:raise AssertionError('unsafe public model download accepted')
    preview=command({'version':1,'id':1,'operation':'public-funding-preview','arguments':{'funding_hex':'00'}})
    assert preview[0]==['management','public-funding-preview'] and json.loads(preview[1])=={'funding_hex':'00'} and preview[2:] == (True,30)
    submit=command({'version':1,'id':1,'operation':'public-funding-submit','arguments':{'funding_hex':'00','intent':'1'*64,'maximum_debit':7,'accept':True}})
    assert submit[0]==['management','public-funding-submit'] and json.loads(submit[1])=={'funding_hex':'00','intent':'1'*64,'maximum_debit':7,'accept':True} and submit[2:] == (True,30)
    web=command({'version':1,'id':1,'operation':'web-ui-url','arguments':{}})
    assert web == (['management','web-ui-url'],'',True,30)
    print('DESKTOP_PUBLIC_FUNDING_HELPER_BOUNDARY_GATE_PASS')
    try:bounded_run(['/usr/bin/python3','-c','raise SystemExit(99)'],'',3,cancelled=lambda:True)
    except ValueError as error:assert 'cancelled' in str(error)
    else:raise AssertionError('cancelled command was launched')
    # An authorized helper child still has strict output and elapsed-time bounds.
    assert bounded_run(['/usr/bin/python3','-c','import sys; sys.stdout.write(sys.stdin.read())'],'x'*16384,3,20000).stdout=='x'*16384
    for program,deadline in [('print("x"*100000)',3),('import sys; sys.stderr.write("x"*100000)',3),('import time; time.sleep(5)',.1)]:
        try:bounded_run(['/usr/bin/python3','-c',program],'',deadline)
        except ValueError:pass
        else:raise AssertionError('unbounded helper child')
    with tempfile.TemporaryDirectory(prefix='dn-gui-') as name:
        folder=Path(name);config=folder/'config.toml'
        unsafe=folder/'request-fifo';os.mkfifo(unsafe)
        try:read_local_request(str(unsafe),24000)
        except ValueError:pass
        else:raise AssertionError('FIFO request accepted')
        config.write_text(f'schema_version=1\nmode="private"\nsharing=false\ndata_dir="{folder}/data"\ncache_dir="{folder}/cache"\nsocket_path="{folder}/run/control.sock"\n')
        daemon=subprocess.Popen([str(root/'target/debug/dainetd'),'--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
        client=Client(str(config),str(root/'target/debug/dainet'))
        try:
            end=time.monotonic()+10
            while time.monotonic()<end:
                try:client.call('snapshot');break
                except RuntimeError:time.sleep(.1)
            else:raise AssertionError('daemon readiness')
            preferences=Preferences(str(config),folder/'preferences')
            app=App(client);app.register(None);window=Window(app,client,preferences)
            def wait(predicate):
                end=time.monotonic()+12
                while time.monotonic()<end:
                    while Gtk.events_pending():Gtk.main_iteration_do(False)
                    if predicate():return
                    time.sleep(.01)
                raise AssertionError(window.status.get_text())
            window.refresh();wait(lambda:window.state is not None and not window.busy)
            assert window.pause_button.get_sensitive() and window.apply_button.get_sensitive()
            assert not window.sharing_button.get_sensitive()
            assert window.state['saved_sharing'] is False
            assert window.join_button.get_sensitive() and window.state['network_join_available']
            # Real tray menu actions use the authenticated live node API. No
            # watcher/panel is invented; platform visibility is a separate check.
            assert window.tray.pause_item.get_sensitive()
            window.tray.pause_item.activate();wait(lambda:not window.busy and window.state['paused'])
            assert client.call('snapshot')['paused']
            window.tray.pause_item.activate();wait(lambda:not window.busy and not window.state['paused'])
            window.tray.stale();assert not window.tray.pause_item.get_sensitive()
            window.tray.change_pause(None);assert not client.call('snapshot')['paused']
            window.refresh();wait(lambda:not window.busy)
            assert window.tray.pause_item.get_sensitive()
            print('DESKTOP_TRAY_REAL_NODE_PAUSE_RESUME_STALE_GATE_PASS')
            if window.tray.available:
                # Use the session's actual watcher if present. Never stop or
                # impersonate the user's panel to manufacture this evidence.
                preferences.save('background')
                window.request_close();wait(lambda:not window.busy and not window.get_visible())
                assert not window.closed and window in app.get_windows()
                assert not client.call('snapshot')['paused']
                window.tray.open_item.activate();wait(window.get_visible)
                preferences.save('ask')
                print('DESKTOP_ACTUAL_WATCHER_HIDE_REOPEN_GATE_PASS')
            else:
                assert 'No connected tray' in window.tray_status.get_text()
                print('DESKTOP_NO_WATCHER_FALLBACK_VISIBLE; connected-panel lifecycle not exercised')
            assert not window.setup_check_button.get_sensitive() and not window.setup_install_button.get_sensitive()
            assert window.state['public_network_ready'] is False
            assert window.credit_values['public'].get_text()=='Unavailable — no verified public network'
            assert window.credit_values['available'].get_text()=='Not configured'
            assert window.credit_values['sponsored'].get_text()=='Not configured'
            assert client.call('credits')['report'] is None
            public_candidate=client.call('credits')
            public_candidate['release_stage']='public-candidate'
            public_candidate['public_account']={'status':'finalized','available':17}
            window.render_credits(public_candidate)
            assert window.credit_values['public'].get_text()=='17 finalized credits'
            assert window.funding_button.get_sensitive()
            window.render_credits(client.call('credits'))
            assert not window.funding_button.get_sensitive()
            print('DESKTOP_PUBLIC_FUNDING_FINALITY_DISPLAY_GATE_PASS')
            window.pause_button.clicked();wait(lambda:not window.busy and window.state['paused'])
            assert client.call('snapshot')['paused']
            window.pause_button.clicked();wait(lambda:not window.busy and not window.state['paused'])
            window.stack.set_visible_child_name('resources')
            window.fields['cores'][0].set_value(2)
            def respond(response):
                for widget in Gtk.Window.list_toplevels():
                    if isinstance(widget,Gtk.MessageDialog):widget.response(response);return False
                return True
            # Real backend preview + actual GUI cancellation, with isolated
            # transport identities; not a live or independently trusted network.
            contacts=[];addresses=[]
            for number in range(2):
                contact=folder/f'join-contact-{number}';contact.mkdir(mode=0o700);contact_config=contact/'config.toml'
                environment=dict(os.environ,XDG_DATA_HOME=str(contact/'data'),XDG_CACHE_HOME=str(contact/'cache'),XDG_RUNTIME_DIR=str(contact/'run'))
                subprocess.run([str(root/'target/debug/dainet'),'--config',str(contact_config),'init','--user'],check=True,capture_output=True,env=environment)
                identity=json.loads(subprocess.check_output([str(root/'target/debug/dainet'),'--config',str(contact_config),'identity','show','--json']))
                contacts.append(identity['node_id']);addresses.append('/ip4/127.0.0.1/tcp/9/p2p/'+identity['peer_id'])
            profile={'schema_version':2,'kind':'permissionless-testnet','network_id':'desktop-join-check','genesis_hash':'11'*32,'chain_id':'dainet-'+'11'*20,'checkpoint_height':10,'trusted_checkpoint':'22'*32,'trust_period_seconds':86400,'maximum_header_age_seconds':15,'reservation_genesis':'33'*32,'work_policy':'44'*32,'protocol':'/dainet/identify/6','bootstrap':addresses,'relays':[],'finality_sources':[],'finality_peers':contacts}
            join_input=folder/'join-profile.json';join_input.write_text(json.dumps(profile));join_output=folder/'join-output';join_output.mkdir()
            fingerprint=subprocess.check_output([str(root/'target/debug/dainet-profile-generate'),str(join_input),str(join_output)],text=True).strip()
            join_edit={'version':1,'expected_revision':window.state['saved_revision'],'profile':profile,'registry':None,'expected_fingerprint':fingerprint}
            before=config.read_bytes();GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL)
            window.review_network_join(join_edit);wait(lambda:not window.busy)
            assert config.read_bytes()==before and 'join cancelled' in window.status.get_text()
            assert 'accept_restart' not in join_edit and not client.call('snapshot')['saved_sharing']
            print('DESKTOP_REAL_PEER_JOIN_PREVIEW_CANCEL_PRESERVATION_PASS')
            before=config.read_bytes()
            GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL)
            window.apply_button.clicked();wait(lambda:not window.busy)
            assert config.read_bytes()==before
            GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
            window.apply_button.clicked();wait(lambda:not window.busy and window.state['saved_resources']['cores']==2)
            assert window.state['restart_pending'] and window.state['resources']['cores']==1
            # Generated storage-only fixture: exercise real signed manifests and
            # pin/GC protection without claiming useful model inference here.
            source=folder/'artifacts';source.mkdir();(source/'weights.safetensors').write_bytes(os.urandom(65536))
            spec={'version':1,'name':'desktop-storage-fixture','model_version':'1','source':'project generated integrity fixture','author':'dainet','license':'Apache-2.0','architecture':'fixture','task':'storage-integrity','quantization':'none','runtime':'none','runtime_version':'1','strategies':['whole'],'tested_compatibility':'not an executable model','validation_suite':'desktop-storage-v1','chunk_size':4096,'weight_format':'safetensors','artifacts':[{'path':'weights.safetensors'}]}
            specfile=folder/'spec.json';specfile.write_text(json.dumps(spec))
            cli=[str(root/'target/debug/dainet'),'--config',str(config),'model']
            model=json.loads(subprocess.check_output(cli+['import',str(specfile),str(source)]))['root']
            window.refresh();wait(lambda:not window.busy and model in window.state['models'])
            # Review must cancel before any job submission, even with an
            # incompatible stored model. Inspect the actual daemon journal.
            jobs_before=client.call('snapshot')['jobs']
            window.prompt.get_buffer().set_text('Do not submit this prompt')
            window.mode_choice.set_active_id('community');window.tokens.set_value(5);window.budget.set_value(4)
            window.generate_button.clicked()
            assert not window.generating and 'Maximum credits must be at least' in window.inference_status.get_text()
            assert client.call('snapshot')['jobs']==jobs_before
            for mode in ('community','auto'):
                window.mode_choice.set_active_id(mode);window.tokens.set_value(5);window.budget.set_value(5)
                GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL)
                window.generate_button.clicked();wait(lambda:not window.generating)
                assert window.inference_client is None
                assert client.call('snapshot')['jobs']==jobs_before
                assert 'No credits reserved' in window.status.get_text()
            print('DESKTOP_CREDIT_AVAILABILITY_AND_SPEND_CANCEL_GATE_PASS')
            private_state=window.state;window.state=dict(private_state,release_stage='public-candidate')
            window.generate_button.clicked();wait(lambda:not window.busy)
            assert not window.generating and window.inference_client is None
            assert 'Public quote unavailable' in window.inference_status.get_text()
            assert client.call('snapshot')['jobs']==jobs_before
            assert client.call('public-requests')['requests']==[]
            window.state=private_state
            def detail():
                buffer=window.model_details.get_buffer();return buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)
            window.model_operation('inspect');wait(lambda:not window.busy)
            assert 'desktop-storage-fixture' in detail() and 'Apache-2.0' in detail()
            window.model_operation('health');wait(lambda:not window.busy)
            assert '16 / 16' in detail()
            GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL)
            window.model_operation('unpin');wait(lambda:not window.busy)
            assert json.loads(subprocess.check_output(cli+['gc']))['ids']==[]
            GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
            window.model_operation('unpin');wait(lambda:not window.busy)
            window.model_operation('pin');wait(lambda:not window.busy)
            assert json.loads(subprocess.check_output(cli+['gc']))['ids']==[]
            GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
            window.model_operation('unpin');wait(lambda:not window.busy)
            assert len(json.loads(subprocess.check_output(cli+['gc']))['ids'])==16
            window.model_operation('health');wait(lambda:not window.busy)
            assert '0 / 16' in detail()
            print('DESKTOP_SIGNED_MODEL_INSPECTION_PIN_GC_AND_HELPER_BOUNDS_GATE_PASS')
            window.stack.set_visible_child_name('overview')
            while Gtk.events_pending():Gtk.main_iteration_do(False)
            pixbuf=Gdk.pixbuf_get_from_window(window.get_window(),0,0,window.get_allocated_width(),window.get_allocated_height())
            (root/'.build').mkdir(exist_ok=True);pixbuf.savev(str(root/'.build/desktop-candidate.png'),'png',[],[])
            print('DESKTOP_REAL_DAEMON_PREVIEW_PAUSE_APPLY_GATE_PASS')
            # Default close is reversible, and the explicit background choice does
            # not alter contribution. Exercise actual dialogs and the live daemon.
            before=config.read_bytes()
            GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL)
            window.request_close();wait(lambda:not window.busy)
            assert not window.closed and not client.call('snapshot')['paused']
            GLib.timeout_add(25,respond,1)
            window.request_close(force_exit=True);wait(lambda:window.closed)
            assert not client.call('snapshot')['paused'] and config.read_bytes()==before
            # Save the node-specific preference through Settings, then reopen.
            window=Window(app,client,preferences)
            window.close_choice.set_active_id('pause');window.save_preferences.clicked()
            loaded=Preferences(str(config),folder/'preferences')
            assert loaded.close_action=='pause' and loaded.path.stat().st_mode & 0o777==0o600
            assert Preferences(str(folder/'other.toml'),folder/'preferences').close_action=='ask'
            window.destroy();window=Window(app,client,loaded)
            # The app must not close or claim successful pause when the daemon is
            # unavailable; test this by stopping the real daemon, not a fake API.
            daemon.terminate();daemon.wait(timeout=5)
            window.refresh();wait(lambda:not window.busy)
            assert 'earlier snapshot' in window.credit_status.get_text()
            window.request_close();wait(lambda:not window.busy)
            assert not window.closed
            daemon=subprocess.Popen([str(root/'target/debug/dainetd'),'--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
            end=time.monotonic()+10
            while time.monotonic()<end:
                try:client.call('snapshot');break
                except RuntimeError:time.sleep(.1)
            else:raise AssertionError('daemon restart readiness')
            window.request_close();wait(lambda:window.closed)
            assert client.call('snapshot')['paused'] and config.read_bytes()==before
            # Damaged or unsafe local preferences must return to asking.
            loaded.path.write_text('{"version":1,"close_action":"background","unexpected":true}')
            fallback=Preferences(str(config),folder/'preferences')
            assert fallback.close_action=='ask' and fallback.warning
            loaded.save('background');loaded.path.chmod(0o644)
            fallback=Preferences(str(config),folder/'preferences')
            assert fallback.close_action=='ask' and fallback.warning
            print('DESKTOP_CLOSE_PREFERENCE_BACKGROUND_PAUSE_FAILURE_GATE_PASS')
        finally:
            client.close();daemon.terminate();daemon.wait(timeout=5)
    subprocess.run(['/usr/bin/python3', str(root/'tests/desktop-operations.py')],check=True,timeout=150)
finally:
    xserver.terminate();xserver.wait(timeout=5)
