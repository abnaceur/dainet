#!/usr/bin/env python3
"""Installed helper: actual auth rejection, config application, streamed inference and cancellation."""
import json,os,select,subprocess,sys,time
from pathlib import Path
assert os.geteuid()==0
root=sys.argv[1];helper='/usr/lib/dainet/desktop/privileged-helper.py'
assert Path(helper).stat().st_uid==0 and Path(helper).stat().st_mode&0o022==0
assert Path('/usr/share/applications/org.dainet.NodeManager.desktop').is_file()
assert Path('/usr/share/polkit-1/actions/org.dainet.desktop.policy').is_file()
assert subprocess.run(['runuser','-u','tester','--','pkexec','--disable-internal-agent',helper],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=15).returncode!=0
process=subprocess.Popen([helper],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0)
def send(value):
    raw=memoryview((json.dumps(value)+'\n').encode())
    while raw:raw=raw[process.stdin.write(raw):]
def receive(seconds=30):
    assert select.select([process.stdout],[],[],seconds)[0],'helper response timeout'
    line=process.stdout.readline(65537);assert line and len(line)<=65536,line
    return json.loads(line)
def call(index,operation,arguments=None):
    send({'version':1,'id':index,'operation':operation,'arguments':arguments or {}})
    value=receive();assert value.get('ok'),value
    return value['result']
try:
    snapshot=call(1,'snapshot')
    assert snapshot['public_network_ready'] is False
    assert call(2,'pause')['paused'] and not call(3,'resume')['paused']
    edit={'version':1,'expected_revision':snapshot['saved_revision'],'resources':snapshot['saved_resources'],'storage_quota':snapshot['saved_storage_quota'],'accept_restart':True}
    edit['resources']['cores']=2
    assert call(4,'resource-preview',{'edit':edit})['restart_required']
    applied=call(5,'resource-apply',{'edit':edit});assert applied['saved'] and not applied['restart_pending'],applied
    send({'version':1,'id':6,'operation':'infer','arguments':{'root':root,'prompt':'hello world','mode':'local','max_tokens':4,'budget':0}})
    text='';end=time.monotonic()+90
    while time.monotonic()<end:
        value=receive(90);assert value['id']==6
        if value['event']=='text':text+=value['text']
        elif value['event']=='failed':raise AssertionError(value)
        elif value['event']=='completed':break
    else:raise AssertionError('inference did not complete')
    assert text.strip()=='world world world world',text
    print('DESKTOP_INSTALLED_AUTH_RESOURCE_AND_REAL_STREAM_GATE_PASS',flush=True)
    send({'version':1,'id':7,'operation':'infer','arguments':{'root':root,'prompt':'hello world','mode':'local','max_tokens':32,'budget':0}})
    assert receive()['event']=='started'
    def running_units():return subprocess.check_output(['systemctl','list-units','--state=running','--plain','--no-legend','dainet-job-*.service'],text=True).strip()
    end=time.monotonic()+15
    while time.monotonic()<end:
        if running_units():break
        time.sleep(.1)
    else:raise AssertionError('actual desktop inference worker did not start')
    process.stdin.close();process.wait(timeout=10)
    end=time.monotonic()+10
    while time.monotonic()<end:
        if not running_units():break
        time.sleep(.1)
    else:raise AssertionError('desktop disconnect left active worker')
    print('DESKTOP_DISCONNECT_CANCELS_ACTUAL_WORKER_GATE_PASS',flush=True)
finally:
    if not process.stdin.closed:process.stdin.close()
    process.wait(timeout=10)
# A stopped service remains stopped, and saving its configuration reports pending activation.
snapshot=json.loads(subprocess.check_output(['dainet','management','snapshot']))['result']
subprocess.run(['systemctl','stop','dainet'],check=True)
edit={'version':1,'expected_revision':snapshot['saved_revision'],'resources':snapshot['saved_resources'],'storage_quota':snapshot['saved_storage_quota'],'accept_restart':True}
edit['resources']['cores']=1
value=json.loads(subprocess.check_output(['dainet','management','resource-apply'],input=json.dumps(edit).encode()))['result']
assert value['saved'] and value['restart_pending']
assert subprocess.run(['systemctl','is-active','--quiet','dainet']).returncode!=0
subprocess.run(['systemctl','start','dainet'],check=True)
print('DESKTOP_STOPPED_SERVICE_STAYS_STOPPED_GATE_PASS',flush=True)
