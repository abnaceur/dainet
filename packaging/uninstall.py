#!/usr/bin/python3
"""Remove DAInet; preserve data unless exact purge targets are confirmed."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys

TARGETS=('/etc/dainet','/var/lib/dainet','/var/lib/dainet-runtime','/var/lib/dainet-updates','/var/cache/dainet','/var/cache/dainet-runtime','/opt/dainet/runtime','/etc/systemd/system/dainet-runtime.service.d/dainet-gpu.conf')
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--purge',action='store_true')
    args=parser.parse_args()
    if os.geteuid()!=0: raise ValueError('Run as root')
    if Path('/run/systemd/system').is_dir() and subprocess.run(['systemctl','is-active','--quiet','dainet-update.service']).returncode==0:
        raise ValueError('A DAInet update is running. Wait for it to finish before uninstalling.')
    if args.purge:
        print('Permanently remove ONLY these default paths:\n'+'\n'.join(TARGETS))
        print('Custom paths and the service account will be preserved.')
        answer=input('Type PURGE DAINET DEFAULT DATA to confirm: ')
        if answer!='PURGE DAINET DEFAULT DATA': raise ValueError('Purge cancelled; nothing removed')
        for target in TARGETS:
            path=Path(target)
            if path.is_symlink() or path.resolve()!=path: raise ValueError('Refusing symlink in purge path: '+target)
    # The interpreter holds this helper in memory when dpkg removes its file.
    subprocess.run(['dpkg','--purge' if args.purge else '--remove','dainet'],check=True)
    if args.purge:
        if not shutil.rmtree.avoids_symlink_attacks: raise ValueError('Safe directory removal unavailable')
        for target in TARGETS:
            path=Path(target)
            if path.is_symlink() or path.resolve()!=path: raise ValueError('Purge path changed: '+target)
            if path.is_file(): path.unlink()
            elif path.exists(): shutil.rmtree(path)
    print('Removed.' if args.purge else 'Removed software; configuration, state and cache preserved.')
if __name__=='__main__':
    try: main()
    except (ValueError,OSError,EOFError,subprocess.CalledProcessError) as error:
        print('Uninstall failed:',error,file=sys.stderr); sys.exit(1)
