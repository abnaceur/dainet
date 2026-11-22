#!/usr/bin/python3
"""Required installer lifecycle tests, executed as root in a disposable VM."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys

ROOT=Path('/tmp/dainet-test')
VERSION=sys.argv[1] if len(sys.argv)>1 else '0.1.0~m1'
BASE=ROOT/f'dainet_{VERSION}_amd64.deb'
UPGRADE=ROOT/f'dainet_{VERSION}+upgrade_amd64.deb'
def run(*args,**kwargs):
    return subprocess.run(args,check=True,text=True,**kwargs)
def install(package,version,offline=False):
    run('python3',str(ROOT/'install.py'),str(package),'--version',version,'--keyring',str(ROOT/'test-release.gpg'),*(['--offline'] if offline else []))
def health():
    reply=json.loads(subprocess.check_output(['runuser','-u','dainet','--','dainet','node','status','--json'],text=True))
    assert reply['healthy'] and not reply['sharing']
def bytecode():
    if not Path('/usr/lib/dainet/refresh-bytecode.py').exists():
        return  # Older frozen candidates predate checked-hash installation.
    for directory in ('runtime','desktop'):
        folder=Path('/usr/lib/dainet')/directory
        if not folder.exists(): continue
        for source in folder.glob('*.py'):
            cache=Path(importlib.util.cache_from_source(str(source)))
            raw=cache.read_bytes()
            assert int.from_bytes(raw[4:8],'little')==3, cache
            assert raw[8:16]==importlib.util.source_hash(source.read_bytes()), cache
def event(text): print('PASS: '+text,flush=True)

assert os.geteuid()==0 and Path('/run/systemd/system').exists()
print(Path('/etc/os-release').read_text(),flush=True)
# Reject unsupported platform facts before doing anything privileged.
spec=importlib.util.spec_from_file_location('installer',ROOT/'install.py')
module=importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
for facts in [('fedora','42','x86_64'),('ubuntu','20.04','x86_64'),('debian','12','aarch64')]:
    try: module.check_platform(*facts)
    except ValueError: pass
    else: raise AssertionError('unsupported platform accepted')
event('unsupported OS/architecture rejected')
# Corrupt package cannot execute maintainer scripts.
original=BASE.read_bytes(); BASE.write_bytes(original+b'corrupt')
assert subprocess.run(['python3',str(ROOT/'install.py'),str(BASE),'--version',VERSION,'--keyring',str(ROOT/'test-release.gpg')]).returncode!=0
BASE.write_bytes(original)
assert subprocess.run(['dpkg-query','-W','-f=${Status}','dainet'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode!=0
event('corrupt signed package rejected before installation')
install(BASE,VERSION); health(); bytecode()
for path in ['/usr/lib/dainet','/usr/lib/dainet/runtime']:
    meta=Path(path).lstat()
    assert Path(path).is_dir() and not Path(path).is_symlink() and meta.st_uid==0 and meta.st_mode&0o022==0, path

run('systemctl','is-enabled','--quiet','dainet')
uid=int(subprocess.check_output(['id','-u','dainet'],text=True)); assert uid!=0
pid=int(subprocess.check_output(['systemctl','show','--value','-p','MainPID','dainet'],text=True))
assert Path('/proc/'+str(pid)).stat().st_uid==uid
for path in ['/var/lib/dainet','/var/cache/dainet/models','/run/dainet']:
    stat=Path(path).stat(); assert stat.st_uid==uid and stat.st_mode&0o777==0o700
assert Path('/run/dainet/control.sock').stat().st_mode&0o777==0o600
event('fresh install; real unprivileged systemd service healthy with correct permissions')
if Path('/usr/bin/dainet-desktop').exists():
    # Install display fixtures only inside this disposable systemd VM. Test the
    # packaged app as an ordinary user against its own actual isolated daemon.
    run('apt-get','install','-y','--no-install-recommends','xvfb','xauth')
    run('useradd','--create-home','dainet-desktop-test')
    run('runuser','-u','dainet-desktop-test','--','dbus-run-session','--','xvfb-run','-a','python3',str(ROOT/'desktop-installed-guest.py'))
# Cross-user socket access is denied by the kernel; oversized frames close boundedly.
assert subprocess.run(['runuser','-u','nobody','--','dainet','node','status'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode!=0
with socket.socket(socket.AF_UNIX) as stream:
    stream.settimeout(4); stream.connect('/run/dainet/control.sock'); stream.sendall(struct.pack('!I',65537))
    assert stream.recv(1)==b''
health(); event('unauthenticated and oversized local control requests rejected')
config=Path('/etc/dainet/config.toml')
identity_path=Path('/var/lib/dainet/identity.key')
identity_before=None
if VERSION.split('~')[-1].split('+')[0]!='m1':
    assert identity_path.exists()
    identity_before=subprocess.check_output(['runuser','-u','dainet','--','dainet','identity','show','--json'])
    node=json.loads(identity_before)['node_id']
    config.write_text(config.read_text()+'\n[network]\nlisten=["/ip4/127.0.0.1/tcp/0","/ip4/127.0.0.1/udp/0/quic-v1"]\nbootstrap=[]\nallowlist='+json.dumps([node])+'\n')
    run('systemctl','restart','dainet')
    import time
    for attempt in range(30):
        network=json.loads(subprocess.check_output(['runuser','-u','dainet','--','dainet','network','status','--json']))
        if len(network['listeners'])>=2: break
        time.sleep(.2)
    else: raise AssertionError('packaged TCP/QUIC listeners did not start under systemd hardening')
    event('packaged private TCP/QUIC listeners start under systemd hardening')
config.write_text(config.read_text()+'\n# operator setting preserved\n')
# Preserve both opaque operator data and the actual identity when present.
state=Path('/var/lib/dainet/operator-state'); state.write_bytes(os.urandom(64)); os.chown(state,uid,uid)
cache=Path('/var/cache/dainet/models/operator-cache'); cache.write_bytes(b'keep'); os.chown(cache,uid,uid)
preserved=[config,state,cache]+([identity_path] if identity_before else [])
saved=[hashlib.sha256(p.read_bytes()).hexdigest() for p in preserved]
if sys.argv[2:] == ['--verified-updates']:
    assert Path('/usr/lib/dainet/desktop/update-helper.py').exists()
    run('python3',str(ROOT/'desktop-update-guest.py'),VERSION)
else:
    install(UPGRADE,VERSION+'+upgrade',offline=True)
health()
bytecode()
assert saved==[hashlib.sha256(p.read_bytes()).hexdigest() for p in preserved]
if identity_before:
    assert subprocess.check_output(['runuser','-u','dainet','--','dainet','identity','show','--json'])==identity_before
event('upgrade preserves operator configuration, identity when present, and state/cache')
run('systemctl','kill','--kill-who=main','--signal=SIGKILL','dainet')
run('systemctl','restart','dainet'); health()
assert saved==[hashlib.sha256(p.read_bytes()).hexdigest() for p in preserved]
event('abrupt daemon restart recovers stale socket and preserves state')
run('dainet-uninstall')
assert saved==[hashlib.sha256(p.read_bytes()).hexdigest() for p in preserved]
event('uninstall preserves data and config')
install(UPGRADE,VERSION+'+upgrade')
keep=Path('/var/lib/dainet-unrelated-test'); keep.write_text('must survive')
result=subprocess.run(['dainet-uninstall','--purge'],input='NO\n',text=True)
assert result.returncode!=0 and state.exists(); health()
run('dainet-uninstall','--purge',input='PURGE DAINET DEFAULT DATA\n')
assert all(not Path(p).exists() for p in ['/etc/dainet','/var/lib/dainet','/var/cache/dainet','/var/cache/dainet-runtime'])
assert keep.read_text()=='must survive'; keep.unlink()
event('purge requires confirmation and removes only documented defaults')
print('INSTALLER_GATE_PASS',flush=True)
