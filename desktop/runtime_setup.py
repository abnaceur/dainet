"""Fixed CPU runtime setup operations behind the desktop authorization boundary."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys

LOCK = Path('/usr/lib/dainet/runtime/requirements.lock')
ROOT = Path('/opt/dainet/runtime')
UNIT = 'dainet-runtime-setup.service'
ENV = {'PATH': '/usr/sbin:/usr/bin:/sbin:/bin', 'LANG': 'C.UTF-8'}

def run(args):
    from bridge import bounded_run
    result = bounded_run(args, '', 15)
    if result.returncode: raise ValueError(result.stderr[-1024:] or 'Runtime setup operation failed')
    return result.stdout

def properties(unit):
    result = subprocess.run(['/usr/bin/systemctl','show',unit,'--property=LoadState,ActiveState,SubState,Result,ExecMainStatus'],capture_output=True,text=True,timeout=5,env=ENV)
    if len(result.stdout)>4096: raise ValueError('Invalid service response')
    if result.returncode and not result.stdout: raise ValueError('System service manager is unavailable')
    return dict(line.split('=',1) for line in result.stdout.splitlines() if '=' in line)

def plan():
    if sys.version_info[:2] not in [(3,10),(3,11),(3,12)]: raise ValueError('Unsupported Python version')
    contents=LOCK.read_bytes()
    if len(contents)>1024*1024: raise ValueError('Runtime lockfile is too large')
    digest=hashlib.sha256(contents).hexdigest()
    version=hashlib.sha256(contents+str(sys.version_info[:2]).encode()).hexdigest()[:24]
    complete=ROOT/'versions'/version/'complete'
    installed=False
    if complete.exists():
        info=complete.lstat()
        if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o022 or info.st_size>128: raise ValueError('Unsafe runtime completion marker')
        installed=complete.read_text().strip()==version and (ROOT/'venv').is_symlink() and (ROOT/'venv').resolve()==complete.parent/'venv'
    resources=json.loads(run(['/usr/bin/dainet','resource','show']))
    gpu_configured=bool(resources['gpu_devices']) or Path('/etc/systemd/system/dainet-runtime.service.d/dainet-gpu.conf').exists()
    setup=properties(UNIT);broker=properties('dainet-runtime.service')
    active=setup.get('ActiveState') in ('activating','active','deactivating','reloading')
    progress=None
    progress_path=Path('/run/dainet-runtime-setup-progress.json')
    try:
        fd=os.open(progress_path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
        with os.fdopen(fd,'rb') as source:
            info=os.fstat(source.fileno())
            if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o077 or info.st_size>4096: raise ValueError('Unsafe runtime progress file')
            value=json.loads(source.read(4097))
        if not isinstance(value,dict) or value.get('version')!=1 or value.get('phase') not in ('preparing','distribution_dependencies','creating_environment','installing_dependencies','verifying_runtime','activating_runtime','completed'):raise ValueError('Invalid runtime progress record')
        if value.get('lock_sha256')==digest: progress=value
    except FileNotFoundError: pass
    free=shutil.disk_usage('/opt').free
    return {'version':1,'profile':'cpu-reference-v1','lock_sha256':digest,'runtime_version':version,'installed':installed,'broker_active':broker.get('ActiveState')=='active','setup_active':active,'setup_result':setup.get('Result','unknown'),'setup_exit_status':setup.get('ExecMainStatus'),'progress':progress,'required_free_bytes':3*1024**3,'free_bytes':free,'download_bytes':None,'download_size_note':'Exact download size is not yet cataloged; installation requires at least 3 GiB of free disk.','gpu_configured':gpu_configured,'can_install':not gpu_configured and free>=3*1024**3,'dependencies':re.findall(r'^([A-Za-z0-9_.-]+==[^\s\\]+)',contents.decode(),re.MULTILINE)}

def start(arguments):
    if set(arguments)!={'expected_lock_sha256','accept_install'} or type(arguments['expected_lock_sha256']) is not str or not re.fullmatch('[0-9a-f]{64}',arguments['expected_lock_sha256']) or arguments['accept_install'] is not True:
        raise ValueError('Confirmed runtime plan is required')
    fd=os.open('/run/dainet-runtime-setup.lock',os.O_WRONLY|os.O_CREAT|os.O_NOFOLLOW,0o600)
    try:
        info=os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o077 or info.st_nlink!=1: raise ValueError('Unsafe setup lock')
        fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        current=plan()
        if current['lock_sha256']!=arguments['expected_lock_sha256']: raise ValueError('Runtime package changed; review a new plan')
        if current['setup_active']: return {'version':1,'started':False,'already_running':True}
        if not current['can_install']: raise ValueError('CPU setup requires free disk and no configured GPU runtime')
        # Failed transient units must be reset before retrying their fixed name.
        subprocess.run(['/usr/bin/systemctl','reset-failed',UNIT],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=5,env=ENV)
        run(['/usr/bin/systemd-run','--unit='+UNIT,'--property=Type=exec','--property=RuntimeMaxSec=1800','--property=TimeoutStopSec=30','--property=KillMode=control-group','--property=UMask=0077','--setenv=DEBIAN_FRONTEND=noninteractive','/usr/bin/python3','-I','/usr/sbin/dainet-install-runtime','--desktop-cpu','--expected-lock-sha256',current['lock_sha256']])
        return {'version':1,'started':True,'already_running':False}
    finally: os.close(fd)

def execute(operation, arguments):
    if os.geteuid()!=0: raise ValueError('Installed system-node authorization is required for runtime setup')
    if operation=='runtime-plan':
        if arguments: raise ValueError('Runtime plan takes no arguments')
        return plan()
    if operation=='runtime-install': return start(arguments)
    raise ValueError('Unsupported runtime operation')
