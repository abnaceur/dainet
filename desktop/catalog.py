"""One fixed local model onboarding path; catalog inclusion is not admission."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import pwd
import stat
import tempfile

RUNTIME = Path('/usr/lib/dainet/runtime')

def load_catalog():
    spec = importlib.util.spec_from_file_location('dainet_fetch_model', RUNTIME/'fetch_model.py')
    module = importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
    return module

def download_directory(uid=None):
    uid = os.getuid() if uid is None else uid
    return Path(pwd.getpwuid(uid).pw_dir)/'.cache/dainet/catalog/12fd25f77366fa6b3b4b768ec3050bf629380bac'

def install(arguments):
    from bridge import bounded_run
    def node_phase(label, args, body, timeout):
        try:
            return bounded_run(args, body, timeout)
        except ValueError as error:
            raise ValueError(label + ': ' + str(error)) from error
    if os.geteuid() != 0 or not {'expected_revision','accept_install'}<=set(arguments) or set(arguments)-{'expected_revision','accept_install','profile'} or arguments['accept_install'] is not True:
        raise ValueError('Separate confirmed model installation authorization is required')
    profile=arguments.get('profile','cpu')
    if profile not in ('cpu','cuda'):raise ValueError('Unsupported starter-model runtime profile')
    revision = arguments['expected_revision']
    if type(revision) is not str or len(revision) != 64 or any(c not in '0123456789abcdef' for c in revision):
        raise ValueError('Invalid configuration revision')
    uid = int(os.environ.get('PKEXEC_UID','0'))
    if uid <= 0:
        raise ValueError('Original desktop user identity is required')
    fetch = load_catalog()
    source = download_directory(uid)
    for ancestor in [source, *source.parents]:
        if ancestor.is_symlink(): raise ValueError('Catalog source symlinks are not permitted')
    info = source.stat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != uid or info.st_mode & 0o077:
        raise ValueError('Unsafe catalog directory')
    snapshot = node_phase('Node status check', ['/usr/bin/dainet','management','snapshot'],'',15)
    if snapshot.returncode: raise ValueError('Connect to the system node first')
    state = json.loads(snapshot.stdout)['result']
    if state['saved_revision'] != revision or state['restart_pending']:
        raise ValueError('Node settings changed; reconnect and review the model plan')
    if not state.get('local_onboarding_available') or state['sharing'] or not state['saved_resources']['enabled'] or state['saved_resources']['ram_bytes'] < fetch.catalog.MINIMUM_RAM:
        raise ValueError('Enable local CPU execution with 2 GiB RAM and sharing disabled first')
    executable='/opt/dainet/runtime/'+('cuda-venv' if profile=='cuda' else 'venv')+'/bin/python3'
    if not Path(executable).is_file():raise ValueError('Install the selected runtime from Setup first')
    if profile=='cuda' and (not state['saved_resources']['gpu_devices'] or set(state['saved_resources'].get('gpu_uuids',{}))!=set(state['saved_resources']['gpu_devices'])):raise ValueError('Allocate a GPU with its verified identity before CUDA model activation')
    # Snapshot exactly the verified files into root-private staging. The helper
    # never signs user-supplied manifests or follows caller-selected paths.
    total = sum(size for size, _ in fetch.catalog.ARTIFACTS.values())
    disk = os.statvfs('/var/cache')
    if disk.f_bavail * disk.f_frsize < 2 * total + state['saved_resources']['minimum_disk_bytes']:
        raise ValueError('Insufficient cache space for staging and import')
    with tempfile.TemporaryDirectory(prefix='dainet-catalog-',dir='/var/cache') as temporary:
        directory = Path(temporary)
        for name, expected in fetch.catalog.ARTIFACTS.items():
            fd = os.open(source/name,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
            with os.fdopen(fd,'rb') as input:
                info = os.fstat(input.fileno())
                if not stat.S_ISREG(info.st_mode) or info.st_uid != uid or info.st_size != expected[0]:
                    raise ValueError('Invalid catalog source artifact')
                digest = hashlib.sha256(); remaining = expected[0]
                with (directory/name).open('xb') as output:
                    while remaining:
                        block = input.read(min(1024*1024,remaining))
                        if not block: raise ValueError('Truncated catalog artifact')
                        digest.update(block);output.write(block);remaining -= len(block)
                    if input.read(1): raise ValueError('Changed catalog artifact size')
                if digest.hexdigest() != expected[1]: raise ValueError('Catalog artifact changed or is corrupt')
        (directory/'import.json').write_text(json.dumps(fetch.import_spec(profile)))
        # The CLI deliberately drops to the node identity owner for signing.
        # Grant its group read/traverse only after the entire snapshot verifies;
        # root retains ownership and the node cannot modify these source bytes.
        node = pwd.getpwnam('dainet')
        for file in directory.iterdir():
            os.chown(file,0,node.pw_gid);file.chmod(0o440)
        os.chown(directory,0,node.pw_gid);directory.chmod(0o750)
        imported = node_phase('Verified model import', ['/usr/bin/dainet','model','import',str(directory/'import.json'),str(directory)],'',180)
        if imported.returncode: raise ValueError('Verified model import failed: '+imported.stderr[-512:])
        root = json.loads(imported.stdout)['root']
    edit = {'version':1,'expected_revision':revision,'root':root,'accept_restart':True}
    applied = node_phase('Local model activation', ['/usr/bin/dainet','management','local-model-apply'],json.dumps(edit),45)
    value = json.loads(applied.stdout)
    if not value.get('ok'): raise ValueError(value.get('error',{}).get('message','Local model activation failed'))
    return value['result']
