"""Stage a NoCloud seed with the verified Public40 client for genisoimage."""
import hashlib
import json
import shutil
import subprocess
import sys
import tarfile
from pathlib import Path

here = Path(__file__).resolve().parent
archive = Path(sys.argv[1]).resolve(strict=True)
stage = Path(sys.argv[2])
stage.mkdir(parents=True, exist_ok=False)
expected = 'ac8f4a02fbbdaa0718ff492860d4e15ca7ada4557f045245902b851428b1203e'
with archive.open('rb') as source:
    if hashlib.file_digest(source, 'sha256').hexdigest() != expected:
        raise SystemExit('Public40 archive digest mismatch')

package = 'dainet_0.2.0~public40_amd64.deb'
with tarfile.open(archive) as bundle:
    for name in (package, package+'.sha256', package+'.sha256.asc', 'install.py', 'development-release.gpg'):
        matches = [m for m in bundle if m.isfile() and Path(m.name).name == name]
        if len(matches) != 1:
            raise SystemExit('Unexpected release contents for '+name)
        with (stage/name).open('xb') as target:
            shutil.copyfileobj(bundle.extractfile(matches[0]), target)
subprocess.run(['gpgv', '--keyring', str((stage/'development-release.gpg').resolve()),
                package+'.sha256.asc', package+'.sha256'], cwd=stage, check=True)
subprocess.run(['sha256sum', '-c', package+'.sha256'], cwd=stage, check=True)
files = [('guest-setup.sh', '/usr/local/sbin/dainet-guest-setup', '0700'),
         ('guest-setup.service', '/etc/systemd/system/dainet-guest-setup.service', '0644')]
config = {
    'users': [{'name':'dainet-owner', 'gecos':'DAInet operator', 'groups':['sudo'], 'shell':'/bin/bash', 'lock_passwd':True}],
    'disable_root':True, 'ssh_pwauth':False,
    'write_files':[{'path':dest, 'permissions':mode, 'content':(here/name).read_text()} for name,dest,mode in files],
    'runcmd':[['systemctl','daemon-reload'], ['systemctl','enable','dainet-guest-setup.service'],
              ['systemctl','start','--no-block','dainet-guest-setup.service']],
}
(stage/'user-data').write_text('#cloud-config\n'+json.dumps(config)+'\n')
(stage/'meta-data').write_text('instance-id: dainet-desktop-public40\nlocal-hostname: dainet-desktop\n')
