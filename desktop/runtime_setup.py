"""Pinned CPU/CUDA setup behind separate installation authorization."""
import fcntl
import hashlib
import importlib.util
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

def download_module():
    spec=importlib.util.spec_from_file_location('dainet_runtime_download','/usr/lib/dainet/runtime/runtime_download.py')
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);return module

def plan(profile='cpu'):
    if profile not in ('cpu','cuda'):raise ValueError('Unsupported runtime profile')
    lock=LOCK if profile=='cpu' else LOCK.with_name('requirements-cuda.lock')
    if sys.version_info[:2] not in [(3,10),(3,11),(3,12)]: raise ValueError('Unsupported Python version')
    contents=lock.read_bytes()
    download=download_module().selected(LOCK.with_name('downloads.json'),lock,profile,f'{sys.version_info.major}.{sys.version_info.minor}')
    if len(contents)>1024*1024: raise ValueError('Runtime lockfile is too large')
    digest=hashlib.sha256(contents).hexdigest()
    version=hashlib.sha256(contents+str(sys.version_info[:2]).encode()).hexdigest()[:24]
    complete=ROOT/'versions'/version/'complete'
    installed=False
    if complete.exists():
        info=complete.lstat()
        if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o022 or info.st_size>128: raise ValueError('Unsafe runtime completion marker')
        installed=complete.read_text().strip()==version and (ROOT/('venv' if profile=='cpu' else 'cuda-venv')).is_symlink() and (ROOT/('venv' if profile=='cpu' else 'cuda-venv')).resolve()==complete.parent/'venv'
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
        if not isinstance(value,dict) or value.get('version')!=1 or value.get('phase') not in ('preparing','distribution_dependencies','creating_environment','downloading_dependencies','installing_dependencies','verifying_runtime','activating_runtime','completed'):raise ValueError('Invalid runtime progress record')
        if value.get('lock_sha256')==digest: progress=value
    except FileNotFoundError: pass
    free=shutil.disk_usage('/opt').free
    required=(12 if profile=='cuda' else 3)*1024**3
    revision=None;reason=None
    if profile=='cuda':
        snapshot=json.loads(run(['/usr/bin/dainet','management','snapshot']))
        if not snapshot.get('ok'):raise ValueError('Connect to the node before CUDA setup')
        state=snapshot['result'];revision=state['saved_revision']
        if state['restart_pending']:reason='Wait for the saved resource settings to take effect.'
        elif not resources['enabled'] or resources['ram_bytes']<2*1024**3:reason='Enable local execution with 2 GiB system RAM first.'
        elif not resources['gpu_devices'] or set(resources.get('gpu_uuids',{}))!=set(resources['gpu_devices']):reason='Allocate a whole NVIDIA GPU with its verified identity in Resources first.'
        else:
            for device in resources['gpu_devices']:
                if not re.fullmatch(r'cuda:(?:[0-9]|[12][0-9]|3[01])',device):raise ValueError('Invalid configured CUDA device')
                actual=run(['/usr/bin/nvidia-smi','--query-gpu=uuid,driver_version,compute_cap','--format=csv,noheader','--id',device.split(':')[1]]).strip().split(',')
                if len(actual)!=3:raise ValueError('Invalid GPU compatibility telemetry')
                identity,driver,capability=[v.strip() for v in actual]
                if identity!=resources['gpu_uuids'][device]:reason='The selected GPU identity changed; review its allocation.'
                if not re.fullmatch(r'[0-9]+(?:\.[0-9]+){1,2}',driver) or not re.fullmatch(r'[0-9]{1,2}\.[0-9]{1,2}',capability):raise ValueError('Invalid GPU compatibility telemetry')
                if tuple(map(int,driver.split('.')))<(570,124,6) or tuple(map(int,capability.split('.')))<(7,5):reason='CUDA setup requires NVIDIA compute capability 7.5+ and Linux driver 570.124.06+.'
                for path in ['/dev/nvidiactl','/dev/nvidia-uvm','/dev/nvidia'+device.split(':')[1]]:
                    if not Path(path).exists():reason='Required NVIDIA driver devices are missing. Install the driver separately.'
    elif resources['gpu_devices'] and not resources.get('gpu_uuids'):
        reason='Review the legacy GPU allocation before changing runtime setup.'
    override=Path('/etc/systemd/system/dainet-runtime.service.d/dainet-gpu.conf')
    if override.exists() or override.is_symlink():
        override_contents=download_module().source_file(override,4096)
        if not override_contents.startswith(b'# Managed by dainet-install-runtime\n'):reason='An unmanaged GPU service override requires administrator review.'
    if free<required:reason='Insufficient disk space for this runtime profile.'
    return {'version':1,'profile':profile+'-reference-v1','lock_sha256':digest,'catalog_sha256':download['catalog_sha256'],'expected_revision':revision,'runtime_version':version,'installed':installed,'broker_active':broker.get('ActiveState')=='active','setup_active':active,'setup_result':setup.get('Result','unknown'),'setup_exit_status':setup.get('ExecMainStatus'),'progress':progress,'required_free_bytes':required,'free_bytes':free,'download_bytes':download['download_bytes'],'download_size_note':f"Pinned Python downloads: {download['download_bytes']:,} bytes before cached files. Linux distribution dependencies may add downloads.",'gpu_configured':gpu_configured,'gpu_uuids':resources.get('gpu_uuids',{}),'can_install':reason is None,'unavailable_reason':reason,'dependencies':re.findall(r'^([A-Za-z0-9_.-]+==[^\s\\]+)',contents.decode(),re.MULTILINE)}

def start(arguments):
    profile=arguments.get('profile','cpu')
    if profile not in ('cpu','cuda') or not {'expected_lock_sha256','accept_install'}<=set(arguments) or set(arguments)-{'profile','expected_lock_sha256','expected_catalog_sha256','expected_revision','accept_install'} or type(arguments['expected_lock_sha256']) is not str or not re.fullmatch('[0-9a-f]{64}',arguments['expected_lock_sha256']) or arguments['accept_install'] is not True:
        raise ValueError('Confirmed runtime plan is required')
    for key in ('expected_catalog_sha256','expected_revision'):
        if key in arguments and (type(arguments[key]) is not str or not re.fullmatch('[0-9a-f]{64}',arguments[key])):raise ValueError('Invalid runtime plan identity')
    if profile=='cuda' and not {'expected_catalog_sha256','expected_revision'}<=set(arguments):raise ValueError('Confirmed CUDA plan and resource revision required')
    fd=os.open('/run/dainet-runtime-setup.lock',os.O_WRONLY|os.O_CREAT|os.O_NOFOLLOW,0o600)
    try:
        info=os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o077 or info.st_nlink!=1: raise ValueError('Unsafe setup lock')
        fcntl.flock(fd,fcntl.LOCK_EX|fcntl.LOCK_NB)
        current=plan(profile)
        if current['lock_sha256']!=arguments['expected_lock_sha256']: raise ValueError('Runtime package changed; review a new plan')
        if 'expected_catalog_sha256' in arguments and arguments['expected_catalog_sha256']!=current['catalog_sha256']:raise ValueError('Download catalog changed; review setup again')
        if profile=='cuda' and arguments['expected_revision']!=current['expected_revision']:raise ValueError('GPU resource settings changed')
        if current['setup_active']: return {'version':1,'started':False,'already_running':True}
        if not current['can_install']: raise ValueError(current['unavailable_reason'] or 'Runtime setup unavailable')
        # Failed transient units must be reset before retrying their fixed name.
        subprocess.run(['/usr/bin/systemctl','reset-failed',UNIT],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=5,env=ENV)
        command=['/usr/bin/systemd-run','--unit='+UNIT,'--property=Type=exec','--property=RuntimeMaxSec=7200','--property=TimeoutStopSec=30','--property=KillMode=control-group','--property=UMask=0077','--setenv=DEBIAN_FRONTEND=noninteractive','/usr/bin/python3','-I','/usr/sbin/dainet-install-runtime','--desktop-'+profile,'--expected-lock-sha256',current['lock_sha256'],'--expected-catalog-sha256',current['catalog_sha256']]
        if profile=='cuda':command+=['--expected-revision',current['expected_revision']]
        run(command)
        return {'version':1,'started':True,'already_running':False}
    finally: os.close(fd)

def execute(operation, arguments):
    if os.geteuid()!=0: raise ValueError('Installed system-node authorization is required for runtime setup')
    if operation=='runtime-plan':
        if set(arguments)-{'profile'}:raise ValueError('Runtime plan accepts only a profile')
        return plan(arguments.get('profile','cpu'))
    if operation=='runtime-install': return start(arguments)
    raise ValueError('Unsupported runtime operation')
