"""Explicit signed-package updates. A download can never supply its own trust key."""
import contextlib
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import stat
import subprocess
import tempfile

KEYRING = Path('/etc/dainet/release-keyring.gpg')
STATE = Path('/var/lib/dainet-updates')
UNIT = 'dainet-update.service'
WORKER = '/usr/lib/dainet/desktop/update-worker.py'
MAX_PACKAGE = 512 * 1024**2
NAME = re.compile(r'dainet_[A-Za-z0-9.+~_-]{1,160}_amd64\.deb')
HEX = re.compile(r'[0-9a-f]{64}')
ENV = {'PATH': '/usr/sbin:/usr/bin:/sbin:/bin', 'LANG': 'C.UTF-8',
       'DEBIAN_FRONTEND': 'noninteractive'}


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(1024**2), b''):
            value.update(block)
    return value.hexdigest()


def plan_digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


@contextlib.contextmanager
def directory(path):
    """Walk an absolute path without following any ancestor or final symlink."""
    path = Path(path)
    if not path.is_absolute() or '..' in path.parts:
        raise ValueError('Absolute update directory required')
    descriptor = os.open('/', os.O_RDONLY | os.O_DIRECTORY)
    try:
        for part in path.parts[1:]:
            next_fd = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=descriptor)
            os.close(descriptor)
            descriptor = next_fd
        yield descriptor
    finally:
        os.close(descriptor)


def copy_regular(source_fd, name, target, owner, limit, private=False):
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=source_fd)
    with os.fdopen(fd, 'rb') as source:
        info = os.fstat(source.fileno())
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != owner or info.st_nlink != 1
                or not 0 < info.st_size <= limit or (private and info.st_mode & 0o022)):
            raise ValueError('Unsafe update file')
        remaining = info.st_size
        with target.open('xb') as output:
            os.chmod(target, 0o600)
            while remaining:
                chunk = source.read(min(1024**2, remaining))
                if not chunk:
                    raise ValueError('Truncated update file')
                output.write(chunk)
                remaining -= len(chunk)
            if source.read(1):
                raise ValueError('Update file changed size')
            output.flush()
            os.fsync(output.fileno())


def cache(uid):
    return Path(pwd.getpwuid(uid).pw_dir) / '.cache/dainet/updates'


def import_download(path):
    """Run as the desktop user; no privileged process reads caller-selected paths."""
    path = Path(path).absolute()
    if not NAME.fullmatch(path.name):
        raise ValueError('Select a dainet_VERSION_amd64.deb package with its signed checksum files')
    parent = cache(os.getuid())
    parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    with directory(parent) as fd:
        info = os.fstat(fd)
        if info.st_uid != os.getuid() or info.st_mode & 0o077:
            raise ValueError('Update cache must be private to your user')
    with tempfile.TemporaryDirectory(prefix='.import-', dir=parent) as temporary:
        stage = Path(temporary)
        with directory(path.parent) as source:
            for suffix, limit in [('', MAX_PACKAGE), ('.sha256', 4096), ('.sha256.asc', 16384)]:
                copy_regular(source, path.name + suffix, stage / (path.name + suffix), os.getuid(), limit)
        token = digest(stage / path.name)
        destination = parent / token
        # Existing cache entries are never overwritten; the helper reverifies
        # every byte. A new directory is published only after complete copying.
        try:
            os.rename(stage, destination)
        except OSError as error:
            if error.errno not in (errno.EEXIST, errno.ENOTEMPTY):
                raise
    return {'package': path.name, 'sha256': token}


def validate_arguments(operation, arguments):
    expected = {'package', 'sha256'}
    if operation == 'update-install':
        expected |= {'plan_sha256', 'accept_install'}
    if operation == 'update-status':
        if arguments:
            raise ValueError('Update status takes no arguments')
        return
    if operation not in {'update-plan', 'update-install'} or set(arguments) != expected:
        raise ValueError('Invalid update request')
    if (type(arguments['package']) is not str or not NAME.fullmatch(arguments['package'])
            or type(arguments['sha256']) is not str or not HEX.fullmatch(arguments['sha256'])):
        raise ValueError('Invalid update package identity')
    if operation == 'update-install' and (arguments['accept_install'] is not True
            or type(arguments['plan_sha256']) is not str or not HEX.fullmatch(arguments['plan_sha256'])):
        raise ValueError('Confirmed update plan required')


def checked(argv, timeout=20):
    from bridge import bounded_run
    result = bounded_run(argv, '', timeout, 16384)
    if result.returncode:
        raise ValueError('Update verification command failed: ' + Path(argv[0]).name)
    return result.stdout.strip()


def installed_version():
    value = checked(['/usr/bin/dpkg-query', '-W', '-f=${Status}\n${Version}', 'dainet']).splitlines()
    if len(value) != 2 or value[0] != 'install ok installed':
        raise ValueError('A fully installed DAInet package is required before updating')
    return value[1]


def snapshot_key(stage):
    with directory(KEYRING.parent) as parent:
        info = os.fstat(parent)
        if info.st_uid != 0 or info.st_mode & 0o022:
            raise ValueError('Unsafe release trust directory')
        copy_regular(parent, KEYRING.name, stage / 'release.gpg', 0, 1024**2, private=True)


def verify(stage, package, expected_hash, current):
    """Verify signature before asking dpkg to parse downloaded archive bytes."""
    checksum = stage / (package + '.sha256')
    home = stage / 'gpg'
    home.mkdir(mode=0o700, exist_ok=True)
    status = checked(['/usr/bin/gpgv', '--homedir', str(home), '--status-fd', '1',
                      '--keyring', str(stage / 'release.gpg'), str(checksum) + '.asc', str(checksum)])
    records = [line.split() for line in status.splitlines() if line.startswith('[GNUPG:] ')]
    rejected = {'BADSIG', 'ERRSIG', 'EXPSIG', 'EXPKEYSIG', 'REVKEYSIG', 'KEYEXPIRED', 'SIGEXPIRED'}
    signatures = [row for row in records if len(row) >= 3 and row[1] == 'VALIDSIG']
    if any(row[1] in rejected for row in records) or len(signatures) != 1:
        raise ValueError('Exactly one valid, unexpired release signature is required')
    fields = checksum.read_text().split()
    if fields != [expected_hash, package] or digest(stage / package) != expected_hash:
        raise ValueError('Signed package checksum mismatch')
    metadata = checked(['/usr/bin/dpkg-deb', '-f', str(stage / package), 'Package', 'Version', 'Architecture'])
    values = dict(line.split(': ', 1) for line in metadata.splitlines())
    version = values.get('Version', '')
    if values.get('Package') != 'dainet' or values.get('Architecture') != 'amd64' or not version:
        raise ValueError('Wrong update package or architecture')
    comparison = subprocess.run(['/usr/bin/dpkg', '--compare-versions', version, 'gt', current], env=ENV,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
    if comparison.returncode:
        raise ValueError('Update must be newer than the installed version; downgrades are not accepted')
    value = {'version': 1, 'package': package, 'sha256': expected_hash,
             'installed_version': current, 'target_version': version,
             'signing_fingerprint': signatures[0][2], 'keyring_sha256': digest(stage / 'release.gpg'),
             'download_dependencies': True}
    return dict(value, plan_sha256=plan_digest(value))


def snapshot_download(arguments, uid, stage):
    with directory(cache(uid) / arguments['sha256']) as source:
        info = os.fstat(source)
        if info.st_uid != uid or info.st_mode & 0o077:
            raise ValueError('Unsafe update cache directory')
        for suffix, limit in [('', MAX_PACKAGE), ('.sha256', 4096), ('.sha256.asc', 16384)]:
            name = arguments['package'] + suffix
            copy_regular(source, name, stage / name, uid, limit)
    snapshot_key(stage)


def private_state():
    STATE.mkdir(mode=0o700, exist_ok=True)
    with directory(STATE) as fd:
        info = os.fstat(fd)
        if info.st_uid != 0 or info.st_mode & 0o077:
            raise ValueError('Unsafe system update directory')


def write_status(value):
    with tempfile.NamedTemporaryFile(mode='w', dir=STATE, prefix='.status-', delete=False) as output:
        temporary = Path(output.name)
        json.dump(value, output)
        output.flush()
        os.fsync(output.fileno())
    os.replace(temporary, STATE / 'status.json')
    with directory(STATE) as parent:
        os.fsync(parent)


def status():
    from runtime_setup import properties
    service = properties(UNIT)
    value = {'version': 1, 'active': service.get('ActiveState') in ('active', 'activating', 'deactivating'),
             'service_result': service.get('Result', 'unknown'), 'phase': 'not_started'}
    if STATE.exists():
        private_state()
        try:
            with directory(STATE) as parent:
                fd = os.open('status.json', os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent)
                with os.fdopen(fd, 'rb') as source:
                    info = os.fstat(source.fileno())
                    if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o077 or info.st_size > 4096:
                        raise ValueError('Unsafe update status')
                    record = json.loads(source.read(4097))
            for key in ('phase', 'target_version', 'sha256'):
                if key in record:
                    value[key] = record[key]
        except FileNotFoundError:
            pass
    value['release_key_configured'] = KEYRING.exists()
    return value


def execute(operation, arguments):
    validate_arguments(operation, arguments)
    if os.geteuid() != 0:
        raise ValueError('Installed system-node authorization required')
    if operation == 'update-status':
        return status()
    uid = int(os.environ.get('PKEXEC_UID', '0'))
    if uid <= 0:
        raise ValueError('Original desktop user identity required')
    if not KEYRING.exists():
        raise ValueError('No trusted release key is configured. Ask your network release administrator for the independently verified keyring.')
    if shutil.disk_usage('/var').free < MAX_PACKAGE * 4:
        raise ValueError('Updating requires at least 2 GiB of free space in /var')
    private_state()
    with directory(STATE) as parent:
        fd = os.open('lock', os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600, dir_fd=parent)
    with os.fdopen(fd, 'rb') as lock:
        info = os.fstat(lock.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o077 or info.st_nlink != 1:
            raise ValueError('Unsafe update lock')
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if status()['active']:
            raise ValueError('An update is already running')
        with tempfile.TemporaryDirectory(prefix='.review-', dir=STATE) as temporary:
            stage = Path(temporary)
            snapshot_download(arguments, uid, stage)
            plan = verify(stage, arguments['package'], arguments['sha256'], installed_version())
            if operation == 'update-plan':
                return plan
            if plan['plan_sha256'] != arguments['plan_sha256']:
                raise ValueError('Update plan changed; review it again')
            # A fixed service owns a root-private immutable copy after launch.
            # Failed runs remain available until an administrator removes them.
            token = os.urandom(16).hex()
            destination = STATE / token
            (stage / 'plan.json').write_text(json.dumps(plan))
            (stage / 'plan.json').chmod(0o600)
            with (stage / 'plan.json').open('rb') as manifest:
                os.fsync(manifest.fileno())
            with directory(stage) as staged_directory:
                os.fsync(staged_directory)
            os.rename(stage, destination)
            write_status({'phase': 'starting', 'target_version': plan['target_version'], 'sha256': plan['sha256']})
            subprocess.run(['/usr/bin/systemctl', 'reset-failed', UNIT], env=ENV,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
            checked(['/usr/bin/systemd-run', '--unit=' + UNIT, '--property=Type=exec',
                     '--property=RuntimeMaxSec=1800', '--property=TimeoutStopSec=120',
                     '--property=UMask=0077', '--property=KillMode=control-group',
                     '/usr/bin/python3', '-I', WORKER, token])
            return {'version': 1, 'started': True, 'target_version': plan['target_version']}


def apply(token):
    """Fixed systemd entry point. No caller-selected package manager arguments."""
    if os.geteuid() != 0 or not re.fullmatch('[0-9a-f]{32}', token):
        raise ValueError('Invalid system update invocation')
    private_state()
    stage = STATE / token
    with directory(stage) as fd:
        info = os.fstat(fd)
        if info.st_uid != 0 or info.st_mode & 0o077:
            raise ValueError('Unsafe staged update')
    plan = json.loads((stage / 'plan.json').read_text())
    try:
        with tempfile.TemporaryDirectory(prefix='.trust-', dir=STATE) as name:
            fresh = Path(name)
            snapshot_key(fresh)
            if digest(fresh / 'release.gpg') != plan['keyring_sha256']:
                raise ValueError('Release trust changed since confirmation')
        if verify(stage, plan['package'], plan['sha256'], installed_version()) != plan:
            raise ValueError('Confirmed update changed')
        from runtime_setup import properties
        if properties('dainet-runtime-setup.service').get('ActiveState') in ('active', 'activating'):
            raise ValueError('Runtime setup must finish before updating')
        services = {name: properties(name).get('ActiveState') for name in ('dainet.service', 'dainet-runtime.service')}
        write_status({'phase': 'installing', 'target_version': plan['target_version'], 'sha256': plan['sha256']})
        try:
            subprocess.run(['/usr/bin/apt-get', '-y', '--no-install-recommends',
                            '-o', 'Dpkg::Options::=--force-confold', 'install', str(stage / plan['package'])],
                           env=ENV, stdin=subprocess.DEVNULL, check=True, timeout=1500)
        finally:
            for name, previous in services.items():
                if previous not in ('active', 'activating', 'reloading'):
                    subprocess.run(['/usr/bin/systemctl', 'stop', name], env=ENV, check=True, timeout=120)
        if installed_version() != plan['target_version']:
            raise ValueError('Installed package version differs from the confirmed update')
        checked(['/usr/bin/dainet', 'config', 'validate'])
        for name, previous in services.items():
            if previous == 'active':
                checked(['/usr/bin/systemctl', 'is-active', name])
        write_status({'phase': 'completed', 'target_version': plan['target_version'], 'sha256': plan['sha256']})
    except Exception:
        write_status({'phase': 'failed', 'target_version': plan.get('target_version', ''), 'sha256': plan.get('sha256', '')})
        raise
