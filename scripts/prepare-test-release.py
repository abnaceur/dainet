#!/usr/bin/env python3
"""Sign disposable VM fixtures; never a public release signing authority."""
import json
from pathlib import Path
import subprocess
root=Path(__file__).resolve().parent.parent
home=root/'.build/test-signing'; home.mkdir(parents=True,exist_ok=True,mode=0o700)
gpg=['gpg','--homedir',str(home),'--batch','--yes']
if not (home/'pubring.kbx').exists():
    subprocess.run(gpg+['--pinentry-mode','loopback','--passphrase','','--quick-generate-key','DAInet disposable installer test <test@example.invalid>','ed25519','sign','1d'],check=True)
with (root/'.build/test-release.gpg').open('wb') as out: subprocess.run(gpg+['--export'],stdout=out,check=True)
for checksum in (root/'dist').glob('*.deb.sha256'):
    subprocess.run(gpg+['--armor','--detach-sign',str(checksum)],check=True)
print('Disposable installer test signatures generated; key is not a public release trust root.')
