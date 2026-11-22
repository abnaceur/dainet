#!/usr/bin/python3
"""Actual installed setup service: rejection, failure/retry, deduplication and disconnect."""
import fcntl
import json
import os
from pathlib import Path
import select
import subprocess
import time

assert os.geteuid()==0
helper='/usr/lib/dainet/desktop/privileged-helper.py'
process=None;sequence=0
def connect():
    return subprocess.Popen([helper],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0)
def call(operation,arguments=None,ok=True):
    global sequence
    sequence+=1
    raw=memoryview((json.dumps({'version':1,'id':sequence,'operation':operation,'arguments':arguments or {}})+'\n').encode())
    target=process
    if operation=='runtime-install':target=subprocess.Popen(['/usr/lib/dainet/desktop/runtime-setup-helper.py'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,bufsize=0)
    try:
        while raw:raw=raw[target.stdin.write(raw):]
        assert select.select([target.stdout],[],[],30)[0],'setup helper timeout'
        value=json.loads(target.stdout.readline(65537));assert value.get('ok')==ok,value
    finally:
        if target is not process:target.stdin.close();target.wait(timeout=10)
    return value.get('result',value.get('error'))
def wait(predicate,reason,seconds=300):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        if predicate():return
        time.sleep(.25)
    raise AssertionError(reason)

configuration=Path('/etc/dainet/config.toml').read_bytes()
identity=Path('/var/lib/dainet/identity.key').read_bytes()
process=connect()
try:
    plan=call('runtime-plan');assert not plan['installed'] and plan['can_install']
    request={'expected_lock_sha256':plan['lock_sha256'],'accept_install':True}
    if 'catalog_sha256' in plan:
        assert 0<plan['download_bytes']<1024**3 and plan['profile']=='cpu-reference-v1'
        request['expected_catalog_sha256']=plan['catalog_sha256']
        call('runtime-install',{**request,'expected_catalog_sha256':'0'*64},False)
        call('runtime-install',{**request,'profile':'cuda'},False)
    raw=(json.dumps({'version':1,'id':999,'operation':'runtime-install','arguments':request})+'\n').encode()
    result=subprocess.run([helper],input=raw,capture_output=True,timeout=15)
    assert json.loads(result.stdout)['error']['code']=='separate_authorization_required'
    assert subprocess.run(['runuser','-u','nobody','--','pkexec','--disable-internal-agent','/usr/lib/dainet/desktop/runtime-setup-helper.py'],input=raw,capture_output=True,timeout=15).returncode!=0
    call('runtime-plan',{'path':'/etc/shadow'},False)
    call('runtime-install',{**request,'wheelhouse':'/tmp'},False)
    call('runtime-install',{**request,'accept_install':False},False)
    call('runtime-install',{**request,'expected_lock_sha256':'0'*64},False)
    gpu=Path('/etc/systemd/system/dainet-runtime.service.d/dainet-gpu.conf')
    assert not gpu.exists();gpu.parent.mkdir(parents=True,exist_ok=True);gpu.write_text('# Test-only configured GPU override\n')
    try:
        assert call('runtime-plan')['gpu_configured']
        call('runtime-install',request,False)
    finally:gpu.unlink()
    # A real competing installer lock forces failure. The app must expose it and
    # permit retry after the owner releases the other operation.
    directory=Path('/opt/dainet/runtime');directory.mkdir(parents=True,exist_ok=True)
    fd=os.open(directory/'.install.lock',os.O_CREAT|os.O_WRONLY,0o600)
    try:
        fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        assert call('runtime-install',request)['started']
        wait(lambda:call('runtime-plan')['setup_result']=='exit-code','competing setup did not fail',30)
    finally:os.close(fd)
    assert not call('runtime-plan')['installed']
    assert call('runtime-install',request)['started']
    assert call('runtime-install',request)['already_running']
    guard=subprocess.run(['/var/lib/dpkg/info/dainet.prerm','upgrade'],capture_output=True,text=True,timeout=10)
    assert guard.returncode!=0 and 'runtime setup is active' in guard.stderr,guard
    process.stdin.close();process.wait(timeout=10)
    # Closing the management connection must leave the systemd installer alive.
    process=connect()
    wait(lambda:not call('runtime-plan')['setup_active'],'runtime installation deadline')
    final=call('runtime-plan')
    assert final['installed'] and final['broker_active'],final
    assert final['progress']['phase']=='completed',final
    marker=Path('/opt/dainet/runtime/versions')/final['runtime_version']/'complete'
    marker.write_text('')
    assert not call('runtime-plan')['installed']
    assert call('runtime-install',request)['started']
    wait(lambda:not call('runtime-plan')['setup_active'],'incomplete marker repair deadline')
    repaired=call('runtime-plan')
    assert repaired['installed'] and marker.read_text().strip()==repaired['runtime_version']
    assert Path('/etc/dainet/config.toml').read_bytes()==configuration
    assert Path('/var/lib/dainet/identity.key').read_bytes()==identity
    print('DESKTOP_RUNTIME_SETUP_REJECTION_RETRY_DEDUP_DISCONNECT_GATE_PASS',flush=True)
    print('DESKTOP_RUNTIME_INCOMPLETE_MARKER_REPAIR_GATE_PASS',flush=True)
finally:
    if process and process.poll() is None:
        if not process.stdin.closed:process.stdin.close()
        process.wait(timeout=10)
