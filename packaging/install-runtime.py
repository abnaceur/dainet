#!/usr/bin/python3
"""Install the pinned reference ML runtime without changing system Python packages."""
import argparse,fcntl,hashlib,importlib.util,json,os,re,shutil,stat,subprocess,sys,tempfile,time
from pathlib import Path
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--wheelhouse',type=Path)
parser.add_argument('--cuda',action='store_true',help='Opt into the pinned NVIDIA CUDA runtime; existing drivers and configured devices required.')
parser.add_argument('--offline',action='store_true')
parser.add_argument('--desktop-cpu',action='store_true',help='Confirmed fixed CPU setup started by the desktop service')
parser.add_argument('--desktop-cuda',action='store_true',help='Confirmed separate CUDA setup; never replaces the CPU environment')
parser.add_argument('--expected-revision')
parser.add_argument('--expected-catalog-sha256')
parser.add_argument('--expected-lock-sha256',help='Reject a changed lockfile before installation')
args=parser.parse_args()
if os.geteuid()!=0:raise SystemExit('Run this installer as root on a supported systemd host.')
# Runtime code must be readable/executable by the restricted worker account.
# Private locks/progress/markers use explicit 0600 temporary files below.
os.umask(0o022)
if sys.version_info[:2] not in [(3,10),(3,11),(3,12)]:raise SystemExit('Supported Python: 3.10, 3.11, 3.12.')
if args.desktop_cuda:args.cuda=True
if args.desktop_cuda and args.desktop_cpu:raise SystemExit('Choose one desktop runtime profile.')
if args.offline and not args.wheelhouse:raise SystemExit('--offline requires --wheelhouse.')
lock=Path('/usr/lib/dainet/runtime/'+('requirements-cuda.lock' if args.cuda else 'requirements.lock'))
lock_bytes=lock.read_bytes()
lock_digest=hashlib.sha256(lock_bytes).hexdigest()
if args.expected_lock_sha256 is not None and args.expected_lock_sha256!=lock_digest:raise SystemExit('Runtime lockfile changed; review setup again.')
def check_desktop_profile():
    if args.desktop_cpu:
        if args.cuda or args.offline or args.wheelhouse or args.expected_lock_sha256 is None:raise SystemExit('Desktop CPU setup accepts only the confirmed online CPU profile.')
        policy=json.loads(subprocess.check_output(['/usr/bin/dainet','resource','show'],text=True))
        if policy['gpu_devices'] and not policy.get('gpu_uuids'):raise SystemExit('Review the legacy GPU allocation before changing runtime setup.')
    if args.desktop_cuda:
        if args.offline or args.wheelhouse or args.expected_lock_sha256 is None or args.expected_revision is None or args.expected_catalog_sha256 is None:raise SystemExit('Confirmed CUDA runtime plan required.')
        state=json.loads(subprocess.check_output(['/usr/bin/dainet','management','snapshot'],text=True))
        if not state.get('ok') or state['result']['saved_revision']!=args.expected_revision or state['result']['restart_pending']:raise SystemExit('GPU settings changed or restart pending; review setup again.')
check_desktop_profile()
override_path=Path('/etc/systemd/system/dainet-runtime.service.d/dainet-gpu.conf')
if override_path.exists() or override_path.is_symlink():
    info=override_path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o022 or info.st_size>4096 or not override_path.read_bytes().startswith(b'# Managed by dainet-install-runtime\n'):raise SystemExit('Unsafe or unmanaged GPU override requires administrator review.')
def atomic_write(path,data):
    fd,name=tempfile.mkstemp(prefix='.runtime-write-',dir=path.parent)
    try:
        with os.fdopen(fd,'wb') as out:out.write(data);out.flush();os.fsync(out.fileno())
        os.replace(name,path)
        parent=os.open(path.parent,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
        try:os.fsync(parent)
        finally:os.close(parent)
    finally:
        if os.path.exists(name):os.unlink(name)
def progress(phase,completed_bytes=None,total_bytes=None,filename=None):
    if not (args.desktop_cpu or args.desktop_cuda):return
    fd,name=tempfile.mkstemp(prefix='.dainet-runtime-progress-',dir='/run')
    try:
        with os.fdopen(fd,'w') as out:
            json.dump({'version':1,'lock_sha256':lock_digest,'phase':phase,'profile':'cuda' if args.cuda else 'cpu','updated_at':int(time.time()),'completed_bytes':completed_bytes,'total_bytes':total_bytes,'file':filename},out)
            out.flush();os.fsync(out.fileno())
        os.replace(name,'/run/dainet-runtime-setup-progress.json')
    finally:
        if os.path.exists(name):os.unlink(name)
def cuda_devices():
    if not args.cuda:return []
    policy=json.loads(subprocess.check_output(['/usr/bin/dainet','resource','show'],text=True))
    devices=policy['gpu_devices']
    if not devices or any(not re.fullmatch(r'cuda:(?:[0-9]|[12][0-9]|3[01])',d) for d in devices):raise SystemExit('Configure gpu_devices with selected cuda:0–cuda:31 devices first.')
    if set(policy.get('gpu_uuids',{}))!=set(devices):raise SystemExit('Explicit stable GPU identity allocation required.')
    for device in devices:
        actual=subprocess.check_output(['/usr/bin/nvidia-smi','--query-gpu=uuid,driver_version,compute_cap','--format=csv,noheader','--id',device.split(':')[1]],text=True,timeout=5).strip().split(',')
        if len(actual)!=3:raise SystemExit('Invalid GPU compatibility telemetry.')
        identity,driver,capability=[v.strip() for v in actual]
        if identity!=policy['gpu_uuids'][device]:raise SystemExit('Allocated GPU identity changed.')
        if not re.fullmatch(r'[0-9]+(?:\.[0-9]+){1,2}',driver) or not re.fullmatch(r'[0-9]{1,2}\.[0-9]{1,2}',capability):raise SystemExit('Invalid GPU compatibility telemetry.')
        if tuple(map(int,driver.split('.')))<(570,124,6) or tuple(map(int,capability.split('.')))<(7,5):raise SystemExit('CUDA requires compute capability 7.5+ and Linux driver 570.124.06+.')
    for device in ['/dev/nvidiactl','/dev/nvidia-uvm']+['/dev/nvidia'+d.split(':')[1] for d in devices]:
        if not Path(device).exists():raise SystemExit('Required driver device missing: '+device+'; configure the NVIDIA driver before installing this profile.')
    return devices
devices=cuda_devices()
root=Path('/opt/dainet/runtime')
for parent in [Path('/opt'),Path('/opt/dainet'),root]:
    if parent.is_symlink():raise SystemExit('Refusing symlink installation parent.')
    parent.mkdir(exist_ok=True)
    info=parent.stat()
    if info.st_uid!=0 or stat.S_IMODE(info.st_mode)&0o022:raise SystemExit('Installation parent must be root-owned and not writable by others.')
installation_lock=os.open(root/'.install.lock',os.O_WRONLY|os.O_CREAT|os.O_NOFOLLOW,0o600)
info=os.fstat(installation_lock)
if not stat.S_ISREG(info.st_mode) or info.st_uid!=0 or info.st_mode & 0o077 or info.st_nlink!=1:raise SystemExit('Unsafe runtime installation lock.')
try:fcntl.flock(installation_lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
except BlockingIOError:raise SystemExit('Another runtime installation is already running.')
progress('preparing')
if shutil.disk_usage(root).free<(12 if args.cuda else 3)*1024**3:raise SystemExit('Insufficient disk space: CPU requires 3 GiB; CUDA requires 12 GiB.')
if not Path(f'/usr/lib/python{sys.version_info.major}.{sys.version_info.minor}/ensurepip').is_dir():
    if args.offline:raise SystemExit('Offline installation requires the distribution python3-venv package first.')
    progress('distribution_dependencies')
    subprocess.run(['apt-get','update'],check=True)
    subprocess.run(['apt-get','-y','--no-install-recommends','install','python3-venv'],check=True)
spec=importlib.util.spec_from_file_location('dainet_runtime_download','/usr/lib/dainet/runtime/runtime_download.py')
downloads=importlib.util.module_from_spec(spec);spec.loader.exec_module(downloads)
plan=downloads.selected(Path('/usr/lib/dainet/runtime/downloads.json'),lock,'cuda' if args.cuda else 'cpu',f'{sys.version_info.major}.{sys.version_info.minor}')
if args.expected_catalog_sha256 is not None and args.expected_catalog_sha256!=plan['catalog_sha256']:raise SystemExit('Runtime download plan changed; review setup again.')
version=hashlib.sha256(lock_bytes+str(sys.version_info[:2]).encode()).hexdigest()[:24]
release=root/'versions'/version;venv=release/'venv';complete=release/'complete'
release.mkdir(parents=True,exist_ok=True)
if release.is_symlink() or venv.is_symlink():raise SystemExit('Refusing symlink release directory.')
snapshot=release/'requirements.lock'
if snapshot.is_symlink():raise SystemExit('Refusing symlink runtime lock snapshot.')
if snapshot.exists():
    if snapshot.read_bytes()!=lock_bytes:raise SystemExit('Existing runtime lock snapshot differs.')
else:
    atomic_write(snapshot,lock_bytes)
if complete.is_symlink():raise SystemExit('Refusing symlink completion marker.')
ready=complete.is_file() and complete.stat().st_size<128 and complete.read_text().strip()==version
if not ready:
    progress('creating_environment')
    subprocess.run([sys.executable,'-m','venv',str(venv)],check=True)
    command=[str(venv/'bin/python3'),'-m','pip','--disable-pip-version-check','install','--require-hashes','--only-binary=:all:','--no-compile','-r',str(snapshot)]
    if args.wheelhouse:command+=['--find-links',str(args.wheelhouse.resolve())]
    if args.offline:command+=['--no-index']
    if not args.offline and not args.wheelhouse:
        progress('downloading_dependencies',0,plan['download_bytes'])
        cache=release/'wheels'
        downloads.download(plan,cache,lambda done,total,name:progress('downloading_dependencies',done,total,name))
        command+=['--no-index','--find-links',str(cache)]
    progress('installing_dependencies')
    subprocess.run(command,check=True)
    with (release/'packages.json').open('w') as out:subprocess.run([str(venv/'bin/python3'),'-m','pip','list','--format=json'],stdout=out,check=True)
progress('verifying_runtime')
subprocess.run(['/usr/sbin/runuser','-u','dainet-worker','--',str(venv/'bin/python3'),'-I','-c','import torch,transformers,safetensors,tokenizers; assert torch.__version__.split("+")[0]=="2.8.0"; assert '+('torch.version.cuda is not None' if args.cuda else 'torch.version.cuda is None')],check=True)
atomic_write(complete,(version+'\n').encode())
if lock.read_bytes()!=lock_bytes:raise SystemExit('Packaged runtime changed during setup; review and retry before activation.')
check_desktop_profile()
if cuda_devices()!=devices:raise SystemExit('GPU allocation changed during installation.')
progress('activating_runtime')
link=root/('cuda-venv' if args.cuda else 'venv')
if (link.exists() or link.is_symlink()) and (not link.is_symlink() or not link.resolve().is_relative_to(root/'versions')):raise SystemExit('Existing runtime link is not managed by this installer.')
temporary=root/('.current-'+str(os.getpid()));temporary.symlink_to(venv);os.replace(temporary,link)
parent=os.open(root,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
try:os.fsync(parent)
finally:os.close(parent)
override=Path('/etc/systemd/system/dainet-runtime.service.d/dainet-gpu.conf')
if override.exists() and not override.read_text().startswith('# Managed by dainet-install-runtime\n'):raise SystemExit('Existing GPU override is not managed by this installer.')
if args.cuda:
    override.parent.mkdir(parents=True,exist_ok=True)
    if override.parent.is_symlink() or override.is_symlink():raise SystemExit('Refusing symlink GPU override.')
    lines=['# Managed by dainet-install-runtime','[Service]','PrivateDevices=no','DevicePolicy=closed','DeviceAllow=/dev/nvidiactl rw','DeviceAllow=/dev/nvidia-uvm rw']
    lines+=['DeviceAllow=/dev/nvidia'+d.split(':')[1]+' rw' for d in devices]
    atomic_write(override,('\n'.join(lines)+'\n').encode())
    groups=[group for group in ['video','render'] if subprocess.run(['getent','group',group],stdout=subprocess.DEVNULL).returncode==0]
    if groups:subprocess.run(['usermod','-a','-G',','.join(groups),'dainet-worker'],check=True)
# CPU activation preserves an independently installed CUDA device policy.
subprocess.run(['systemctl','daemon-reload'],check=True)
subprocess.run(['systemctl','enable','dainet-runtime.service'],check=True)
subprocess.run(['systemctl','restart','dainet-runtime.service'],check=True)
progress('completed')
print('Pinned '+('CUDA' if args.cuda else 'CPU')+' reference runtime installed. Model execution remains subject to owner configuration and local model authorization.')
