#!/usr/bin/python3
"""Actual installed trained-model onboarding, isolation and inference in a clean VM."""
import json
import os
from pathlib import Path
import pwd
import subprocess
import time
import urllib.request

assert os.geteuid()==0
ROOT=Path('/tmp/dainet-test');USER=pwd.getpwnam('tester')
directory=Path(USER.pw_dir)/'.cache/dainet/catalog/12fd25f77366fa6b3b4b768ec3050bf629380bac'
directory.mkdir(parents=True,mode=0o700)
subprocess.run(['tar','-xf',str(ROOT/'trained-model.tar'),'-C',str(directory)],check=True)
subprocess.run(['chown','-R','tester:tester',str(Path(USER.pw_dir)/'.cache')],check=True)
subprocess.run(['runuser','-u','tester','--','python3','-I','/usr/lib/dainet/runtime/fetch_model.py',str(directory),'--offline'],check=True)
helper='/usr/lib/dainet/desktop/catalog-install-helper.py'
assert subprocess.run(['runuser','-u','tester','--','pkexec','--disable-internal-agent',helper],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=15).returncode!=0
def cli(*args):return subprocess.check_output(['dainet',*args],text=True).strip()
def snapshot():return json.loads(cli('management','snapshot'))['result']
def install(arguments,ok):
    request={'version':1,'id':1,'operation':'catalog-install','arguments':arguments}
    result=subprocess.run([helper],input=json.dumps(request)+'\n',capture_output=True,text=True,env={**os.environ,'PKEXEC_UID':str(USER.pw_uid)},timeout=180)
    value=json.loads(result.stdout);assert value['ok']==ok,(value,result.stderr)
    return value
identity=Path('/var/lib/dainet/identity.key').read_bytes()
state=snapshot();before=Path('/etc/dainet/config.toml').read_bytes();models=state['models']
arguments={'expected_revision':state['saved_revision'],'accept_install':True}
install(arguments,False) # insufficient owner RAM allowance
assert Path('/etc/dainet/config.toml').read_bytes()==before and snapshot()['models']==models
edit={'version':1,'expected_revision':state['saved_revision'],'resources':state['saved_resources'],'storage_quota':state['saved_storage_quota'],'accept_restart':True}
edit['resources']['ram_bytes']=2*1024**3;edit['resources']['cores']=2
changed=subprocess.run(['dainet','management','resource-apply'],input=json.dumps(edit),capture_output=True,text=True,check=True)
assert json.loads(changed.stdout)['result']['restart_pending'] is False
state=snapshot();arguments['expected_revision']=state['saved_revision']
for bad in [{**arguments,'accept_install':False},{**arguments,'expected_revision':'0'*64},{**arguments,'path':'/etc/shadow'}]:
    install(bad,False)
assert snapshot()['models']==models
# A tampered user download cannot be signed or activated by the privileged helper.
config=directory/'config.json';valid=config.read_bytes();config.write_bytes(b'x'*len(valid))
install(arguments,False);config.write_bytes(valid)
assert snapshot()['models']==models
subprocess.run(['apt-get','install','-y','--no-install-recommends','xvfb','xauth'],check=True,stdout=subprocess.DEVNULL)
rule=Path('/etc/polkit-1/rules.d/49-dainet-catalog-vm-test.rules');assert not rule.exists()
# Real policy authorization for this disposable VM user only. The installed
# package does not contain this rule, and no password dialog is simulated.
rule.write_text('polkit.addRule(function(action, subject) { if (subject.user === "tester" && (action.id === "org.dainet.desktop.manage" || action.id === "org.dainet.desktop.catalog-install")) { return polkit.Result.YES; } });\n')
try:
    subprocess.run(['systemctl','restart','polkit'],check=True)
    subprocess.run(['runuser','-u','tester','--','dbus-run-session','--','xvfb-run','-a','python3',str(ROOT/'trained-desktop-guest.py')],check=True,timeout=260)
finally:
    rule.unlink();subprocess.run(['systemctl','restart','polkit'],check=True)
root=(set(snapshot()['models'])-set(models)).pop()
assert not snapshot()['sharing'] and Path('/var/lib/dainet/identity.key').read_bytes()==identity
token=Path('/var/lib/dainet/api.token').read_text()
def request(stream=False):
    data={'model':root,'prompt':'What is the capital of France?','max_tokens':32,'stream':stream}
    return urllib.request.urlopen(urllib.request.Request('http://127.0.0.1:8123/v1/completions',data=json.dumps(data).encode(),headers={'Content-Type':'application/json','Authorization':'Bearer '+token}),timeout=70)
with request() as response:
    value=json.load(response)
    assert value['choices'][0]['text']=='The capital of France is Paris.',value
    assert value['choices'][0]['finish_reason']=='stop' and value['usage']['completion_tokens']==8,value
with request(True) as response:
    records=[json.loads(line[6:]) for line in response.read().decode().splitlines() if line.startswith('data: ') and line!='data: [DONE]']
    assert ''.join(record['choices'][0]['text'] for record in records)=='The capital of France is Paris.',records
    assert records[-1]['choices'][0]['finish_reason']=='stop'
assert json.loads(cli('management','credits'))['result']['report'] is None
assert subprocess.run(['dainet','model','validate',root],stdout=subprocess.PIPE,stderr=subprocess.PIPE).returncode!=0
print('TRAINED_INSTALLED_PINNED_IMPORT_LOCAL_STREAM_EOS_NO_ADMISSION_OR_CREDITS_GATE_PASS',flush=True)
# Crash the broker during an actual trained job; startup must stop its old
# worker and clean only the broker-owned scratch cache before accepting work.
job=subprocess.Popen(['dainet','job','submit',root,'Explain how a computer works.','--max-tokens','32'],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
deadline=time.monotonic()+15;unit=None
while time.monotonic()<deadline:
    units=subprocess.check_output(['systemctl','list-units','--state=running','--no-legend','--plain','dainet-job-*.service'],text=True).strip()
    if units:unit=units.split()[0];break
    time.sleep(.1)
assert unit,'trained worker did not start'
props=dict(line.split('=',1) for line in subprocess.check_output(['systemctl','show',unit,'-p','User','-p','MemoryMax','-p','NoNewPrivileges'],text=True).splitlines())
assert props['User']=='dainet-worker' and props['MemoryMax']==str(2*1024**3) and props['NoNewPrivileges']=='yes',props
subprocess.run(['systemctl','kill','--kill-who=main','--signal=KILL','dainet-runtime.service'],check=True)
job.communicate(timeout=15);assert job.returncode!=0
deadline=time.monotonic()+20
while time.monotonic()<deadline:
    if not list(Path('/var/cache/dainet-runtime/jobs').iterdir()) and subprocess.run(['systemctl','is-active','--quiet','dainet-runtime.service']).returncode==0:break
    time.sleep(.2)
else:raise AssertionError('Broker crash left scratch files or failed restart')
assert json.loads(cli('node','status','--json'))['healthy']
subprocess.run(['systemctl','restart','dainet-runtime.service','dainet.service'],check=True)
assert cli('job','submit',root,'What is the capital of France?','--max-tokens','32')=='The capital of France is Paris.'
assert Path('/var/lib/dainet/identity.key').read_bytes()==identity
print('TRAINED_INSTALLED_LIMITS_FAILURE_RESTART_GATE_PASS',flush=True)
