#!/usr/bin/python3
"""M5 runtime and systemd isolation gate in a clean supported Linux VM."""
import hashlib,importlib.util,json,os,re,shutil,socket,struct,subprocess,sys,tarfile,time,tomllib,urllib.request,urllib.error
from pathlib import Path
ROOT=Path('/tmp/dainet-test');VERSION=sys.argv[1]
def run(*args,**kwargs):return subprocess.run(args,check=True,**kwargs)
def output(*args):return subprocess.check_output(args,text=True).strip()
def wait(test,reason,seconds=60):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        try:
            if test():return
        except (OSError,subprocess.CalledProcessError,urllib.error.URLError):pass
        time.sleep(.1)
    raise AssertionError(reason)
run('python3',str(ROOT/'install.py'),str(ROOT/f'dainet_{VERSION}_amd64.deb'),'--version',VERSION,'--keyring',str(ROOT/'test-release.gpg'))
for path in ['/usr/lib/dainet','/usr/lib/dainet/runtime']:
    meta=Path(path).lstat()
    assert Path(path).is_dir() and not Path(path).is_symlink() and meta.st_uid==0 and meta.st_mode&0o022==0, path
run('tar','-xf',str(ROOT/'runtime-fixtures.tar'),'-C',str(ROOT))
run('apt-get','update',stdout=subprocess.DEVNULL)
run('apt-get','-y','--no-install-recommends','install','python3-venv',stdout=subprocess.DEVNULL)
if Path('/usr/lib/dainet/desktop/runtime_setup.py').exists():
    # Administrator-owned, hash-checked wheel fixtures exercise the same actual
    # setup service without depending on a live package index in this VM gate.
    catalog=Path('/usr/lib/dainet/runtime/downloads.json')
    if catalog.exists():
        spec=importlib.util.spec_from_file_location('runtime_download',catalog.with_name('runtime_download.py'))
        downloads=importlib.util.module_from_spec(spec);spec.loader.exec_module(downloads)
        lock=catalog.with_name('requirements.lock')
        plan=downloads.selected(catalog,lock,'cpu',f'{sys.version_info.major}.{sys.version_info.minor}')
        version=hashlib.sha256(lock.read_bytes()+str(sys.version_info[:2]).encode()).hexdigest()[:24]
        cache=Path('/opt/dainet/runtime/versions')/version/'wheels'
        cache.mkdir(parents=True,mode=0o700);cache.chmod(0o700)
        for wheel in plan['wheels']:
            target=cache/wheel['filename'];shutil.copyfile(ROOT/'ml-wheels'/wheel['filename'],target);target.chmod(0o600)
            downloads.verify(target,wheel)
        run('python3',str(ROOT/'desktop-setup-guest.py'))
    else:
        pip_config=Path('/etc/pip.conf');assert not pip_config.exists()
        pip_config.write_text('[global]\nno-index = true\nfind-links = '+str(ROOT/'ml-wheels')+'\n')
        try:run('python3',str(ROOT/'desktop-setup-guest.py'))
        finally:pip_config.unlink()
else:run('dainet-install-runtime','--offline','--wheelhouse',str(ROOT/'ml-wheels'))
assert output('systemctl','show','dainet.service','--property=PrivateTmp','--value').strip() == 'yes'
root=json.loads(output('dainet','model','import',str(ROOT/'tiny-gpt2/import.json'),str(ROOT/'tiny-gpt2')))['root']
assert not list(Path('/var/lib/dainet').glob('.chunk-import-*'))
print('INSTALLED_PRIVATE_TMP_IMPORT_GATE_PASS',flush=True)
# The candidate already ships a loopback gateway. Replace these fixture-owned
# sections instead of appending a duplicate TOML table. All other defaults stay.
config=Path('/etc/dainet/config.toml');lines=[];skip=False
for line in config.read_text().splitlines(keepends=True):
    section=re.fullmatch(r'\[([A-Za-z0-9_.-]+)\]',line.strip())
    if section:skip=section.group(1).split('.')[0] in {'resources','gateway'}
    if not skip:lines.append(line)
text=''.join(lines)+'\n[resources]\nenabled=true\nmax_seconds=60\n\n[gateway]\nlisten="127.0.0.1:8123"\nlocal_models='+json.dumps([root])+'\n'
assert tomllib.loads(text)['gateway']['local_models']==[root]
config.write_text(text)
run('systemctl','restart','dainet-runtime.service','dainet.service')
wait(lambda:Path('/var/lib/dainet/api.token').exists(),'API token creation')
token=Path('/var/lib/dainet/api.token').read_text()
def request(path,data=None,auth=True):
    raw=None if data is None else json.dumps(data).encode()
    headers={'Content-Type':'application/json'}
    if auth:headers['Authorization']='Bearer '+token
    return urllib.request.urlopen(urllib.request.Request('http://127.0.0.1:8123'+path,data=raw,headers=headers),timeout=70)
wait(lambda:request('/v1/models').status==200,'gateway healthy')
with request('/',auth=False) as response:
    html=response.read().decode()
    assert '<title>DAInet AI</title>' in html and 'https://' not in html and 'http://' not in html
    assert "default-src 'none'" in response.headers['Content-Security-Policy']
assert request('/ui/style.css',auth=False).status==200
assert request('/ui/completion.js',auth=False).status==200
assert request('/ui/response.js',auth=False).status==200
assert request('/ui/app.js',auth=False).status==200
try:request('/v1/models',auth=False);raise AssertionError('unauthenticated API accepted')
except urllib.error.HTTPError as error:assert error.code==401
try:request('/v1/status',auth=False);raise AssertionError('unauthenticated status accepted')
except urllib.error.HTTPError as error:assert error.code==401
with request('/v1/status') as response:
    node=json.loads(response.read());assert node['version']==1 and node['paused'] is False
launch=json.loads(output('dainet','management','web-ui-url'))
assert launch['ok'] is True and launch['result']=={'version':1,'url':'http://127.0.0.1:8123/#token='+token}
try:request('/v1/completions',{'model':root,'prompt':'x'*20000});raise AssertionError('oversized API accepted')
except urllib.error.HTTPError as error:assert error.code==413
text=output('dainet','job','submit',root,'hello world','--max-tokens','4')
expected=json.loads((ROOT/'tiny-gpt2/expected.json').read_text())['text']
assert text==expected,(text,expected)
with request('/v1/completions',{'model':root,'prompt':'hello world','max_tokens':4,'stream':True}) as response:
    stream=response.read().decode();assert 'data: [DONE]' in stream and 'text_completion' in stream
try:request('/v1/completions',{'model':root,'prompt':'hello','max_tokens':33});raise AssertionError('over-limit request accepted')
except urllib.error.HTTPError as error:assert error.code==400
# Request too much memory through the real control protocol.
spec=importlib.util.spec_from_file_location('wire','/usr/lib/dainet/runtime/wire.py');wire=importlib.util.module_from_spec(spec);spec.loader.exec_module(wire)
runtime=wire.encode({1:1,3:root,4:'hello world',5:4,6:2**40,9:'cpu'},wire.REQUEST)
control_version=json.loads(output('dainet','node','status','--json'))['version']
control=b'\x08'+wire.varint(control_version)+b'\x12\x05infer'+b'\x22'+wire.varint(len(runtime))+runtime
with socket.socket(socket.AF_UNIX) as connection:
    connection.settimeout(65);connection.connect('/run/dainet/control.sock');connection.sendall(struct.pack('!I',len(control))+control)
    event=wire.read(connection.makefile('rb'),wire.EVENT);assert event.get(3)==3,event
# Kill a cold worker; it must be separate, limited, and unable to see node state.
process=subprocess.Popen(['dainet','job','submit',root,'hello world','--max-tokens','32'],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
def units():return output('systemctl','list-units','--all','--plain','--no-legend','dainet-job-*.service').splitlines()
wait(lambda:bool(units()),'worker unit appears')
unit=units()[0].split()[0]
props=dict(line.split('=',1) for line in output('systemctl','show',unit,'-p','User','-p','MemoryMax','-p','NoNewPrivileges','-p','MainPID').splitlines())
assert props['User']=='dainet-worker' and props['NoNewPrivileges']=='yes'
assert int(props['MemoryMax'])<=1073741824
wait(lambda:int(output('systemctl','show',unit,'--value','-p','MainPID'))>0,'worker PID')
pid=output('systemctl','show',unit,'--value','-p','MainPID')
# MainPID is published before systemd finishes setting up the child namespace.
wait(lambda: Path('/proc/'+pid+'/comm').read_text().strip().startswith('python'), 'worker exec after sandbox setup')
assert not Path('/proc/'+pid+'/root/var/lib/dainet/identity.key').exists()
run('systemctl','kill','--kill-who=main','--signal=KILL',unit)
process.communicate(timeout=10);assert process.returncode!=0
assert json.loads(output('dainet','node','status','--json'))['healthy']
run('dainet','node','pause',stdout=subprocess.DEVNULL)
assert subprocess.run(['dainet','job','submit',root,'hello'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode!=0
run('dainet','node','resume',stdout=subprocess.DEVNULL)
wait(lambda:not units(),'worker cleanup')
assert request('/metrics').status==200
print('LOCAL_RUNTIME_LIMITS_STREAMING_ISOLATION_GATE_PASS',flush=True)
old_broker=output('systemctl','show','dainet-runtime.service','--value','-p','MainPID')
identity=Path('/var/lib/dainet/identity.key').read_bytes()
configuration=Path('/etc/dainet/config.toml').read_bytes()
run('python3',str(ROOT/'install.py'),str(ROOT/f'dainet_{VERSION}+upgrade_amd64.deb'),'--version',VERSION+'+upgrade','--keyring',str(ROOT/'test-release.gpg'))
assert output('systemctl','show','dainet-runtime.service','--value','-p','MainPID') not in ('0',old_broker)
assert Path('/var/lib/dainet/identity.key').read_bytes()==identity and Path('/etc/dainet/config.toml').read_bytes()==configuration
assert output('dainet','job','submit',root,'hello world','--max-tokens','4')==expected
print('ACTIVE_RUNTIME_UPGRADE_RESTART_INFERENCE_GATE_PASS',flush=True)

if Path('/usr/lib/dainet/desktop/privileged-helper.py').exists():
    run('python3',str(ROOT/'desktop-runtime-guest.py'),root)
