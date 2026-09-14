#!/usr/bin/python3
"""Installed native UI and real Polkit helper under a scoped VM test authorization."""
import os
import sys
import time
sys.path.insert(0,'/usr/lib/dainet/desktop')
from app import App, Window, Gtk, GLib
from client import Client
assert os.geteuid()!=0
client=Client();application=App(client);application.register(None);window=Window(application,client)
def wait(predicate,seconds=210):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        while Gtk.events_pending():Gtk.main_iteration_do(False)
        if predicate():return
        time.sleep(.02)
    raise AssertionError(window.status.get_text())
def response(value):
    for dialog in Gtk.Window.list_toplevels():
        if isinstance(dialog,Gtk.MessageDialog):dialog.response(value);return False
    return True
try:
    window.refresh();wait(lambda:not window.busy and window.state is not None)
    before=set(window.state['models'])
    window.stack.set_visible_child_name('models')
    assert window.catalog_download_button.get_sensitive() and window.catalog_install_button.get_sensitive()
    GLib.timeout_add(25,response,Gtk.ResponseType.CANCEL)
    window.catalog_download_button.clicked();assert not window.busy and not window.catalog_downloading
    GLib.timeout_add(25,response,Gtk.ResponseType.OK)
    window.catalog_download_button.clicked();wait(lambda:not window.busy)
    assert 'All publisher files verified' in window.catalog_progress.get_text(),window.status.get_text()
    GLib.timeout_add(25,response,Gtk.ResponseType.CANCEL)
    window.catalog_install_button.clicked();assert not window.busy
    assert set(client.call('snapshot')['models'])==before
    GLib.timeout_add(25,response,Gtk.ResponseType.OK)
    activation_started=time.monotonic()
    window.catalog_install_button.clicked();wait(lambda:not window.busy)
    print('TRAINED_MODEL_ACTIVATION_ELAPSED_SECONDS='+str(round(time.monotonic()-activation_started,3)),flush=True)
    after=set(window.state['models']);assert len(after-before)==1,window.status.get_text()
    root=(after-before).pop()
    assert 'locally authorized' in window.catalog_progress.get_text() and not window.state['sharing']
    window.stack.set_visible_child_name('inference');window.model_choice.set_active_id(root)
    window.prompt.get_buffer().set_text('What is the capital of France?');window.tokens.set_value(32)
    assert window.generate_button.get_sensitive();window.generate_button.clicked();wait(lambda:not window.generating,80)
    buffer=window.answer.get_buffer();text=buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)
    assert text.strip()=='The capital of France is Paris.',(text,window.status.get_text())
    print('TRAINED_INSTALLED_GTK_VERIFY_CANCEL_ACTIVATE_POLKIT_INFERENCE_GATE_PASS',flush=True)
    # Cancel a real runtime job using Activity, independently of the streaming
    # client's Cancel button. No mocked job or journal modification is used.
    from operations import TERMINAL_JOBS
    known={job['id'] for job in client.call('snapshot')['jobs']}
    window.prompt.get_buffer().set_text('Count from one to thirty.');window.generate_button.clicked()
    activity=window.operation_pages['activity']
    def active_job():
        if not window.busy:
            for identity,job in activity.records.items():
                if identity not in known and job['state'] not in TERMINAL_JOBS:
                    activity.choice.set_active_id(identity);return True
            window.refresh()
        return False
    wait(active_job,30)
    job_id=activity.choice.get_active_id();window.stack.set_visible_child_name('activity')
    assert activity.actions['cancel'].get_sensitive()
    GLib.timeout_add(25,response,Gtk.ResponseType.CANCEL)
    activity.actions['cancel'].clicked()
    assert client.call('job-status',{'job':job_id})['state']!='CANCELLED'
    GLib.timeout_add(25,response,Gtk.ResponseType.OK)
    activity.actions['cancel'].clicked()
    wait(lambda:not window.busy and not window.generating,30)
    result=client.call('job-status',{'job':job_id})
    assert result['state']=='CANCELLED' and result['provisional_units']==0,result
    assert not activity.actions['cancel'].get_sensitive()
    # A new request succeeds after cancellation released the actual worker.
    window.stack.set_visible_child_name('inference')
    window.prompt.get_buffer().set_text('What is the capital of France?');window.generate_button.clicked()
    wait(lambda:not window.generating,80)
    buffer=window.answer.get_buffer();text=buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)
    assert text.strip()=='The capital of France is Paris.',(text,window.status.get_text())
    print('TRAINED_INSTALLED_ACTIVITY_CANCEL_ZERO_CHARGE_RECOVERY_GATE_PASS',flush=True)
finally:
    window.destroy();client.close()
