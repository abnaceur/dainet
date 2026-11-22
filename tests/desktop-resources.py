#!/usr/bin/python3
"""Resource review against a real private daemon; no installed host state is used."""
import argparse
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--installed',action='store_true')
parser.add_argument('--inference-accessibility',action='store_true')
parser.add_argument('--transfer-prices',action='store_true',help='Exercise separate verified-byte pricing review, cancellation, save and disable')
parser.add_argument('--pipeline-prices',action='store_true',help='Exercise separate pipeline pricing review, cancellation, save and disable')
parser.add_argument('--validation-prices',action='store_true',help='Exercise separate validation price review, cancellation, save and disable')
parser.add_argument('--custody-prices',action='store_true',help='Exercise sampled storage lease pricing review, cancellation, save and disable')
parser.add_argument('--gpu-allocation',action='store_true',help='Exercise explicit allocation of an actually detected NVIDIA GPU in the disposable node')
parser.add_argument('--xvfb',help='Start an isolated X server instead of using DISPLAY')
args=parser.parse_args()
assert os.geteuid()!=0
root=Path(__file__).resolve().parent.parent
server=None
if args.xvfb:
    server=subprocess.Popen([args.xvfb,'-screen','0','1280x900x24','-nolisten','tcp','-displayfd','1'],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
    assert select.select([server.stdout],[],[],10)[0]
    os.environ['DISPLAY']=':'+server.stdout.readline().decode().strip()
sys.path.insert(0,'/usr/lib/dainet/desktop' if args.installed else str(root/'desktop'))
from app import App,Window,Gtk,GLib
from client import Client
from preferences import Preferences
from gi.repository import Gio
cli='/usr/bin/dainet' if args.installed else str(root/'target/debug/dainet')
binary='/usr/bin/dainetd' if args.installed else str(root/'target/debug/dainetd')
window=None

def wait(predicate,message):
    end=time.monotonic()+12
    while time.monotonic()<end:
        while Gtk.events_pending():Gtk.main_iteration_do(False)
        if predicate():return
        time.sleep(.02)
    raise AssertionError(message+(': '+window.status.get_text() if window else ''))

def respond(answer,review=None):
    for dialog in Gtk.Window.list_toplevels():
        if isinstance(dialog,Gtk.MessageDialog):
            if review:review(dialog)
            dialog.response(answer)
            return False
    return True

try:
    with tempfile.TemporaryDirectory(prefix='dn-gui-resources-') as name:
        home=Path(name);config=home/'config.toml'
        # Fractional display units and sixteen intervals exercise preservation
        # of a valid operator policy without hand-editing a database or identity.
        schedule=[f'{hour:02}:00-{hour:02}:30' for hour in range(16)]
        config.write_text(f'schema_version=1\nmode="private"\nsharing=false\ndata_dir="{home}/data"\ncache_dir="{home}/cache"\nsocket_path="{home}/run/control.sock"\nstorage_quota=1073741825\n[resources]\nram_bytes=1073741831\nminimum_disk_bytes=104857601\ningress_bytes_per_second=1234567\nmax_output_bytes=65535\ngpu_devices=["cuda:0"]\ngpu_vram_bytes=123456789\nschedule_utc={json.dumps(schedule)}\n')
        client=Client(str(config),cli)
        log=(home/'daemon.log').open('ab')
        process=None
        def start():
            global process
            process=subprocess.Popen([binary,'--config',str(config)],stdout=log,stderr=log)
            def ready():
                try:return bool(client.call('snapshot')['node_id'])
                except RuntimeError:return False
            wait(ready,'daemon startup')
        try:
            start()
            initial=client.call('snapshot')
            app=App(client);app.set_flags(Gio.ApplicationFlags.NON_UNIQUE);app.register(None)
            window=Window(app,client,Preferences(str(config),home/'preferences'))
            window.refresh();wait(lambda:window.state is not None and not window.busy,'initial snapshot')
            if args.inference_accessibility:
                window.stack.set_visible_child_name('inference')
                while Gtk.events_pending():Gtk.main_iteration_do(False)
                for widget,title in [(window.model_choice,'Model'),(window.mode_choice,'Execution mode'),(window.budget,'Maximum credits'),(window.tokens,'Output tokens'),(window.prompt,'Prompt'),(window.inference_status,'Inference status'),(window.answer,'Model response')]:
                    assert widget.get_accessible().get_name()==title
                assert not window.prompt.get_accepts_tab() and not window.answer.get_accepts_tab()
                window.prompt.grab_focus();assert window.get_focus()==window.prompt
                assert window.child_focus(Gtk.DirectionType.TAB_FORWARD)
                assert window.get_focus()!=window.prompt
                # Traversing controls must not submit a job or reserve credits.
                assert not window.generating and not window.busy
                print('DESKTOP_INFERENCE_ACCESSIBLE_NAMES_FOCUS_GATE_PASS',flush=True)
            window.stack.set_visible_child_name('resources')
            assert window.schedule.get_text()==', '.join(schedule)
            assert 'Whole-device VRAM allowance' in window.gpu_status.get_text()
            assert 'cuda:0' in window.gpu_status.get_text()
            for key,(field,_) in window.fields.items():
                assert field.get_accessible().get_name()==window.field_labels[key]
                assert field.get_can_focus()
            window.schedule.grab_focus();assert window.get_focus()==window.schedule
            output=window.fields['max_output_bytes'][0]
            output.grab_focus();assert window.get_focus()==output
            assert isinstance(window.stack.get_child_by_name('resources'),Gtk.ScrolledWindow)
            # Hardware is a live local helper observation, not fabricated GPU
            # capacity or a claim that the model has run on a GPU.
            window.hardware_button.clicked();wait(lambda:not window.busy,'hardware inspection')
            observed=client.call('hardware')
            assert window.hardware_state['logical_cpus']==observed['logical_cpus']
            assert window.hardware_state['nvidia_observed']==observed['nvidia_observed']
            assert window.hardware_state['amd_observed']==observed['amd_observed']
            assert window.hardware_state['available_ram_bytes']>0
            assert window.hardware_state['version']==1
            assert window.hardware_state['gpu_allocation_available']==any(d['total_vram_bytes']>=2*1024**3 for d in observed['nvidia_devices'])
            assert window.hardware_state['nvidia_status']==observed['nvidia_status']
            for device in window.hardware_state['nvidia_devices']:
                actual=next(item for item in observed['nvidia_devices'] if item['uuid']==device['uuid'])
                assert device['total_vram_bytes']==actual['total_vram_bytes']
                assert 0<=device['free_vram_bytes']<=device['total_vram_bytes']
                assert device['driver_version']==actual['driver_version']
                assert device['uuid'] in window.hardware_status.get_text()
            assert 'not verified' in window.hardware_status.get_text()
            if not args.installed:
                wait(lambda:not window.stack.get_transition_running(),'resource page transition')
                import gi
                gi.require_version('Gdk','3.0')
                from gi.repository import Gdk
                window.stack.get_child_by_name('resources').get_vadjustment().set_value(0)
                while Gtk.events_pending():Gtk.main_iteration_do(False)
                screenshot=Gdk.pixbuf_get_from_window(window.get_window(),0,0,window.get_allocated_width(),window.get_allocated_height())
                (root/'.build').mkdir(exist_ok=True)
                screenshot.savev(str(root/'.build/desktop-resources.png'),'png',[],[])
            # Saving another control must not round unedited byte limits or
            # erase externally configured GPU settings.
            before=config.read_bytes()
            window.apply_button.clicked();wait(lambda:not window.busy,'no-op preview')
            assert window.status.get_text()=='No changes to save'
            assert config.read_bytes()==before
            for invalid in ('', '23:00-01:00', '09:60-12:00', '24:00-24:00', ','.join(['01:00-02:00']*17)):
                window.schedule.set_text(invalid);window.apply_button.clicked()
                assert not window.busy and 'UTC intervals' in window.status.get_text()
                assert config.read_bytes()==before
            window.schedule.set_text('08:00-12:00, 13:00-18:00')
            window.fields['minimum_disk_bytes'][0].set_value(200)
            output.set_value(32)
            def review(dialog):
                text=dialog.get_property('secondary-text')
                assert 'Allowed hours (UTC)' in text and '08:00-12:00' in text
                assert 'Keep free disk (MiB)' in text and 'Maximum job output (KiB)' in text
            GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL,review)
            window.apply_button.clicked();wait(lambda:not window.busy,'cancelled review')
            assert config.read_bytes()==before
            GLib.timeout_add(25,respond,Gtk.ResponseType.OK,review)
            window.apply_button.clicked();wait(lambda:not window.busy and window.state['saved_resources']['max_output_bytes']==32768,'saved review')
            saved=client.call('snapshot')
            expected=dict(initial['saved_resources'],minimum_disk_bytes=200*2**20,max_output_bytes=32768,schedule_utc=['08:00-12:00','13:00-18:00'])
            assert saved['saved_resources']==expected
            assert saved['saved_storage_quota']==initial['saved_storage_quota']
            assert not saved['sharing'] and saved['restart_pending']
            assert saved['resources']==initial['resources']
            process.terminate();process.wait(timeout=5);start()
            running=client.call('snapshot')
            assert running['resources']==expected and not running['restart_pending']
            assert running['node_id']==initial['node_id']
            window.refresh();wait(lambda:not window.busy,'restart refresh')
            if args.transfer_prices:
                assert window.state['saved_public_transfer_pricing'] is None
                old_inference=window.state['saved_public_pricing']
                before=config.read_bytes()
                window.transfer_price_enabled.set_active(True)
                window.transfer_prices['byte_numerator'].set_value(2)
                window.transfer_prices['byte_denominator'].set_value(1048576)
                def review_transfer(dialog):
                    text=dialog.get_property('secondary-text')
                    assert '2 credits per 1048576 unique verified bytes' in text and 'separate opt-in' in text
                GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL,review_transfer)
                window.transfer_prices_button.clicked();wait(lambda:not window.busy,'cancel transfer prices')
                assert config.read_bytes()==before
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK,review_transfer)
                window.transfer_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_transfer_pricing'] is not None,'confirmed transfer prices')
                saved=client.call('snapshot')
                assert saved['saved_public_transfer_pricing']=={'byte_numerator':2,'byte_denominator':1048576,'verification_numerator':1,'verification_denominator':1}
                assert saved['saved_public_pricing']==old_inference and not saved['saved_sharing']
                assert saved['saved_resources']==expected and saved['node_id']==initial['node_id']
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'transfer price restart')
                assert window.state['saved_public_transfer_pricing']==saved['saved_public_transfer_pricing']
                window.transfer_price_enabled.set_active(False)
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
                window.transfer_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_transfer_pricing'] is None,'disable transfer prices')
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'transfer disable restart')
                assert window.state['saved_public_pricing']==old_inference and not window.state['saved_sharing']
                print('DESKTOP_TRANSFER_PRICES_REVIEW_CANCEL_CONFIRM_RESTART_DISABLE_PASS')
            if args.custody_prices:
                assert window.state['saved_public_custody_pricing'] is None
                old_inference=window.state['saved_public_pricing']
                before=config.read_bytes()
                window.custody_price_enabled.set_active(True)
                window.custody_prices['byte_second_numerator'].set_value(2)
                window.custody_prices['byte_second_denominator'].set_value(62914560)
                def review_custody(dialog):
                    text=dialog.get_property('secondary-text')
                    assert '2 credits per 62914560 byte-seconds' in text and 'separate opt-in' in text
                GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL,review_custody)
                window.custody_prices_button.clicked();wait(lambda:not window.busy,'cancel custody prices')
                assert config.read_bytes()==before
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK,review_custody)
                window.custody_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_custody_pricing'] is not None,'confirmed custody prices')
                saved=client.call('snapshot')
                assert saved['saved_public_custody_pricing']=={'byte_second_numerator':2,'byte_second_denominator':62914560,'verification_numerator':1,'verification_denominator':1}
                assert saved['saved_public_pricing']==old_inference and not saved['saved_sharing']
                assert saved['saved_resources']==expected and saved['node_id']==initial['node_id']
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'custody price restart')
                assert window.state['saved_public_custody_pricing']==saved['saved_public_custody_pricing']
                window.custody_price_enabled.set_active(False)
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
                window.custody_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_custody_pricing'] is None,'disable custody prices')
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'custody disable restart')
                assert window.state['saved_public_pricing']==old_inference and not window.state['saved_sharing']
                print('DESKTOP_CUSTODY_PRICES_REVIEW_CANCEL_CONFIRM_RESTART_DISABLE_PASS')
            if args.validation_prices:
                assert window.state['saved_public_validation_pricing'] is None
                old_inference=window.state['saved_public_pricing']
                before=config.read_bytes()
                window.validation_price_enabled.set_active(True)
                window.validation_prices['run_numerator'].set_value(2)
                window.validation_prices['run_denominator'].set_value(1)
                def review_validation(dialog):
                    text=dialog.get_property('secondary-text')
                    assert '2 credits per 1 completed suites' in text and 'negative verdicts can be paid' in text and 'does not admit a model' in text
                    assert dialog.get_default_widget().get_label() in ('_Cancel','Cancel')
                GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL,review_validation)
                window.validation_prices_button.clicked();wait(lambda:not window.busy,'cancel validation prices')
                assert config.read_bytes()==before
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK,review_validation)
                window.validation_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_validation_pricing'] is not None,'confirmed validation prices')
                saved=client.call('snapshot')
                assert saved['saved_public_validation_pricing']=={'run_numerator':2,'run_denominator':1,'verification_numerator':1,'verification_denominator':1}
                assert saved['saved_public_pricing']==old_inference and not saved['saved_sharing']
                assert saved['saved_resources']==expected and saved['node_id']==initial['node_id']
                assert not saved['saved_validation_consent']
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'validation price restart')
                assert window.state['saved_public_validation_pricing']==saved['saved_public_validation_pricing']
                window.validation_price_enabled.set_active(False)
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
                window.validation_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_validation_pricing'] is None,'disable validation prices')
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'validation disable restart')
                assert window.state['saved_public_pricing']==old_inference and not window.state['saved_sharing']
                print('DESKTOP_VALIDATION_PRICES_REVIEW_CANCEL_CONFIRM_RESTART_DISABLE_PASS')
            if args.pipeline_prices:
                assert window.state['saved_public_pipeline_pricing'] is None
                old_inference=window.state['saved_public_pricing']
                before=config.read_bytes()
                window.pipeline_price_enabled.set_active(True)
                window.pipeline_prices['stage_numerator'].set_value(2)
                window.pipeline_prices['stage_denominator'].set_value(1)
                def review_pipeline(dialog):
                    text=dialog.get_property('secondary-text')
                    assert '2 credits per 1 completed stages' in text and 'independent CPU recomputation' in text
                    assert dialog.get_default_widget().get_label() in ('_Cancel','Cancel')
                GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL,review_pipeline)
                window.pipeline_prices_button.clicked();wait(lambda:not window.busy,'cancel pipeline prices')
                assert config.read_bytes()==before
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK,review_pipeline)
                window.pipeline_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_pipeline_pricing'] is not None,'confirmed pipeline prices')
                saved=client.call('snapshot')
                assert saved['saved_public_pipeline_pricing']=={'stage_numerator':2,'stage_denominator':1,'verification_numerator':1,'verification_denominator':1}
                assert saved['saved_public_pricing']==old_inference and not saved['saved_sharing']
                assert saved['saved_resources']==expected and saved['node_id']==initial['node_id']
                assert not saved['saved_validation_consent']
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'pipeline price restart')
                assert window.state['saved_public_pipeline_pricing']==saved['saved_public_pipeline_pricing']
                window.pipeline_price_enabled.set_active(False)
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
                window.pipeline_prices_button.clicked()
                wait(lambda:not window.busy and window.state['saved_public_pipeline_pricing'] is None,'disable pipeline prices')
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'pipeline disable restart')
                assert window.state['saved_public_pricing']==old_inference and not window.state['saved_sharing']
                print('DESKTOP_PIPELINE_PRICES_REVIEW_CANCEL_CONFIRM_RESTART_DISABLE_PASS')
            if args.gpu_allocation:
                assert observed['nvidia_devices'],'actual NVIDIA hardware required'
                shown=[]
                def close_notices():
                    for dialog in Gtk.Window.list_toplevels():
                        if isinstance(dialog,Gtk.Dialog) and dialog.get_title()=='CUDA runtime dependency notices':
                            scroll=next(child for child in dialog.get_content_area().get_children() if isinstance(child,Gtk.ScrolledWindow))
                            buffer=scroll.get_child().get_buffer();value=buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)
                            assert value.startswith('CUDA reference runtime dependency notices') and len(value.encode())>1024**2
                            shown.append(True);dialog.response(Gtk.ResponseType.CLOSE);return False
                    return True
                window.setup_profile.set_active_id('cuda');GLib.timeout_add(25,close_notices);window.runtime_notices(None)
                assert shown
                selected=next(device for device in observed['nvidia_devices'] if device['total_vram_bytes']>=2*1024**3)
                # Only this test-owned configuration changes; installed services
                # and runtime devices are never altered by allocation review.
                current=client.call('snapshot')
                expected=dict(expected,ram_bytes=2*1024**3,enabled=True)
                client.call('resource-apply',{'edit':{'version':1,'expected_revision':current['saved_revision'],'resources':expected,'storage_quota':current['saved_storage_quota'],'accept_restart':True}})
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'GPU prerequisites')
                def select_gpu(disable=False):
                    for dialog in Gtk.Window.list_toplevels():
                        if isinstance(dialog,Gtk.Dialog) and dialog.get_title()=='Allocate a GPU':
                            combo=next(child for child in dialog.get_content_area().get_children() if isinstance(child,Gtk.ComboBoxText))
                            combo.set_active_id('none' if disable else str(observed['nvidia_devices'].index(selected)))
                            dialog.response(Gtk.ResponseType.OK);return False
                    return True
                def review_gpu(dialog):
                    detail=dialog.get_property('secondary-text')
                    assert selected['uuid'] in detail and 'Whole-device VRAM allowance' in detail
                    assert 'Fractional hard VRAM limits are unsupported' in detail
                before=config.read_bytes()
                GLib.timeout_add(25,select_gpu)
                GLib.timeout_add(25,respond,Gtk.ResponseType.CANCEL,review_gpu)
                window.gpu_allocate_button.clicked();wait(lambda:not window.busy,'cancel GPU allocation')
                assert config.read_bytes()==before
                GLib.timeout_add(25,select_gpu)
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK,review_gpu)
                window.gpu_allocate_button.clicked()
                device='cuda:'+str(selected['index'])
                expected=dict(expected,gpu_devices=[device],gpu_uuids={device:selected['uuid']},gpu_vram_bytes=selected['total_vram_bytes'])
                wait(lambda:not window.busy and window.state['saved_resources']==expected,'confirmed GPU allocation')
                assert not client.call('snapshot')['sharing']
                process.terminate();process.wait(timeout=5);start()
                assert client.call('snapshot')['resources']==expected
                window.refresh();wait(lambda:not window.busy,'GPU allocation restart')
                GLib.timeout_add(25,select_gpu,True)
                GLib.timeout_add(25,respond,Gtk.ResponseType.OK)
                window.gpu_allocate_button.clicked()
                expected=dict(expected,gpu_devices=[],gpu_vram_bytes=0)
                expected.pop('gpu_uuids',None)
                wait(lambda:not window.busy and window.state['saved_resources']==expected,'disable GPU allocation')
                process.terminate();process.wait(timeout=5);start()
                window.refresh();wait(lambda:not window.busy,'GPU disable restart')
                print('DESKTOP_ACTUAL_GPU_REVIEW_CANCEL_UUID_ALLOCATION_RESTART_DISABLE_PASS',flush=True)
            # A concurrent real management update must invalidate the older
            # reviewed revision; GUI must not overwrite the other administrator.
            window.fields['cores'][0].set_value(2)
            def concurrent(_):
                current=client.call('snapshot')
                edited=dict(current['saved_resources'],max_seconds=45)
                client.call('resource-apply',{'edit':{'version':1,'expected_revision':current['saved_revision'],'resources':edited,'storage_quota':current['saved_storage_quota'],'accept_restart':True}})
            GLib.timeout_add(25,respond,Gtk.ResponseType.OK,concurrent)
            window.apply_button.clicked();wait(lambda:not window.busy,'stale update')
            assert 'configuration_changed' in window.status.get_text()
            assert not window.resources_fresh and not window.apply_button.get_sensitive()
            assert client.call('snapshot')['saved_resources']==dict(expected,max_seconds=45)
            process.terminate();process.wait(timeout=5)
            window.refresh();wait(lambda:not window.busy,'disconnected refresh')
            assert not window.resources_fresh and not window.apply_button.get_sensitive()
            before=config.read_bytes();window.preview(None)
            assert config.read_bytes()==before
            print('DESKTOP_RESOURCE_REAL_HARDWARE_SCHEDULE_REVIEW_PRESERVATION_RESTART_STALE_GATE_PASS',flush=True)
        finally:
            if window:window.destroy()
            client.close()
            if process and process.poll() is None:process.terminate();process.wait(timeout=5)
            log.close()
finally:
    if server:server.terminate();server.wait(timeout=5)
