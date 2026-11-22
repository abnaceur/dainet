#!/usr/bin/python3
"""Install a locally downloaded, independently verified DAInet package."""
import argparse
from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import platform
import shutil
import stat
import subprocess
import sys
import tempfile

def stream_digest(stream):
    digest=hashlib.sha256()
    for chunk in iter(lambda:stream.read(1024*1024),b''):digest.update(chunk)
    return digest.digest()

def read_keyring(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, 'rb') as source:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise ValueError('A regular release keyring is required')
        keys = source.read(1024 * 1024 + 1)
        if not 0 < len(keys) <= 1024 * 1024:
            raise ValueError('Release keyring must be between 1 byte and 1 MiB')
        return keys

def check_update_key(keys, directory):
    info = directory.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != 0 or info.st_mode & 0o022:
        raise ValueError('A root-owned release directory without group or other write access is required')
    target = directory / 'release-keyring.gpg'
    try:
        existing = target.lstat()
    except FileNotFoundError:
        return False
    if (existing.st_uid != 0 or existing.st_mode & 0o022 or existing.st_nlink != 1
            or read_keyring(target) != keys):
        raise ValueError('Existing release authority differs or is unsafe')
    return True

def install_update_key(keys, directory=Path('/etc/dainet')):
    if check_update_key(keys, directory):
        return
    target = directory / 'release-keyring.gpg'
    with tempfile.NamedTemporaryFile(dir=directory, prefix='.release-key-') as stage:
        stage.write(keys)
        stage.flush()
        os.fsync(stage.fileno())
        try:
            os.link(stage.name, target)
        except FileExistsError:
            if not check_update_key(keys, directory):
                raise ValueError('Release keyring changed concurrently')
    fd = os.open(directory, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)

@contextmanager
def offline_archive(package):
    """APT --no-download needs the verified local file in its archive cache."""
    archive=Path('/var/cache/apt/archives')/package.name
    created=None
    try:
        try:
            fd=os.open(archive,os.O_WRONLY|os.O_CREAT|os.O_EXCL|os.O_NOFOLLOW,0o644)
        except FileExistsError:
            # Never replace an existing cache entry or follow a cache symlink.
            fd=os.open(archive,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
            with os.fdopen(fd,'rb') as cached,package.open('rb') as source:
                if not stat.S_ISREG(os.fstat(cached.fileno()).st_mode):
                    raise ValueError('Offline archive cache entry is not a regular file')
                if stream_digest(cached)!=stream_digest(source):
                    raise ValueError('Conflicting offline archive cache entry; existing file preserved')
        else:
            with os.fdopen(fd,'wb') as cached,package.open('rb') as source:
                meta=os.fstat(cached.fileno());created=(meta.st_dev,meta.st_ino)
                shutil.copyfileobj(source,cached,1024*1024)
        yield
    finally:
        if created is not None:
            try:
                meta=archive.lstat()
                if (meta.st_dev,meta.st_ino)==created:archive.unlink()
            except FileNotFoundError:pass

def supported():
    values={}
    for line in Path('/etc/os-release').read_text().splitlines():
        if '=' in line:
            k,v=line.split('=',1); values[k]=v.strip('"')
    check_platform(values.get('ID'), values.get('VERSION_ID'), platform.machine())

def check_platform(os_id, version, architecture):
    if (os_id, version) not in {('ubuntu','22.04'),('ubuntu','24.04'),('debian','12')}:
        raise ValueError('Supported systems: Ubuntu 22.04/24.04 and Debian 12 only')
    if architecture != 'x86_64':
        raise ValueError('This package supports x86_64 only')

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package', type=Path)
    parser.add_argument('--version', required=True, help='exact Debian package version')
    parser.add_argument('--keyring', required=True, type=Path, help='independently trusted binary OpenPGP keyring')
    parser.add_argument('--trust-for-updates', action='store_true',
                        help='Also enroll this independently trusted keyring for future desktop updates')
    parser.add_argument('--offline',action='store_true',help='Use installed/cached dependencies only; do not refresh package indexes or download packages')
    args=parser.parse_args()
    supported()
    if os.geteuid()!=0: raise ValueError('Run the installer as root')
    if not Path('/run/systemd/system').is_dir(): raise ValueError('A running systemd host is required')
    for command in ['gpgv','dpkg-deb','apt-get','systemctl','runuser']:
        if not shutil.which(command): raise ValueError('Missing dependency: '+command)
    package=args.package.resolve(strict=True)
    if not package.is_file() or package.suffix!='.deb': raise ValueError('Expected a .deb file')
    if shutil.disk_usage('/var').free < max(128*1024**2,package.stat().st_size*4): raise ValueError('Insufficient free space in /var')
    with tempfile.TemporaryDirectory(prefix='dainet-install-') as temp:
        original=package
        package=Path(temp)/original.name
        shutil.copyfile(original, package)
        for suffix, limit in [('.sha256', 4096), ('.sha256.asc', 16384)]:
            fd = os.open(str(original)+suffix, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            with os.fdopen(fd, 'rb') as source:
                if not stat.S_ISREG(os.fstat(fd).st_mode):
                    raise ValueError('Release verification input must be a regular file')
                data = source.read(limit + 1)
            if not 0 < len(data) <= limit:
                raise ValueError('Release verification input exceeds size limits or is empty')
            Path(str(package)+suffix).write_bytes(data)
        # Verify signature over the exact checksum file, then hash only the chosen package.
        checksum=package.with_suffix('.deb.sha256')
        keys = read_keyring(args.keyring.resolve(strict=True))
        trusted = Path(temp) / 'installer.gpg'
        trusted.write_bytes(keys)
        verification = subprocess.check_output(['gpgv','--homedir',temp,'--status-fd','1','--keyring',
            str(trusted),str(checksum)+'.asc',str(checksum)], text=True)
        statuses = [line.split()[1] for line in verification.splitlines() if line.startswith('[GNUPG:] ')]
        if statuses.count('VALIDSIG') != 1 or set(statuses) & {
                'BADSIG','ERRSIG','EXPSIG','EXPKEYSIG','REVKEYSIG','KEYEXPIRED','SIGEXPIRED'}:
            raise ValueError('Expected one valid, unexpired release signature')
        fields=checksum.read_text().strip().split()
        if len(fields)!=2 or fields[1]!=package.name: raise ValueError('Unexpected checksum document')
        digest=hashlib.sha256()
        with package.open('rb') as stream:
            for chunk in iter(lambda: stream.read(1024*1024),b''): digest.update(chunk)
        if digest.hexdigest()!=fields[0]: raise ValueError('Package checksum mismatch')
        for field,expected in [('Package','dainet'),('Version',args.version),('Architecture','amd64')]:
            actual=subprocess.check_output(['dpkg-deb','-f',str(package),field],text=True).strip()
            if actual!=expected: raise ValueError('Unexpected package '+field)
        if args.trust_for_updates and os.path.lexists('/etc/dainet'):
            check_update_key(keys, Path('/etc/dainet'))
        print('Installing verified version',args.version,flush=True)
        if not args.offline:subprocess.run(['apt-get','update'],check=True)
        command=['apt-get','-y','--no-install-recommends','-o','Dpkg::Options::=--force-confold','install',str(package)]
        if args.offline:
            with offline_archive(package):
                subprocess.run(command[:1]+['--no-download','-o','Dir::Cache::archives=/var/cache/apt/archives']+command[1:],check=True)
        else:subprocess.run(command,check=True)
        subprocess.run(['systemctl','is-active','--quiet','dainet.service'],check=True)
        subprocess.run(['runuser','-u','dainet','--','dainet','node','status','--json'],check=True)
        if args.trust_for_updates:
            install_update_key(keys)
    print('DAInet installed; the validated existing network configuration was preserved. GPU access is disabled; kernel drivers were not changed.')
    print('NVIDIA device observed:',any(Path('/dev').glob('nvidia[0-9]*')),'DRM device observed:',Path('/dev/dri').exists())

if __name__=='__main__':
    try: main()
    except (ValueError,OSError,subprocess.CalledProcessError) as error:
        print('Installation failed:',error,file=sys.stderr); sys.exit(1)
