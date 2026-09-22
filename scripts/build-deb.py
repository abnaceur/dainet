#!/usr/bin/env python3
"""Build an architecture-specific local development package from musl binaries."""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

root=Path(__file__).resolve().parent.parent
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--version',default='0.1.0~m10')
parser.add_argument('--desktop',action='store_true',help='Include the experimental GTK management app; does not enable public networking')
parser.add_argument('--public-operator-tools',action='store_true',help='Include internal public-testnet settlement/finality operator tools under /usr/lib/dainet/operator; does not configure or enable a public network')
args=parser.parse_args()
subprocess.run(['dpkg','--validate-version',args.version],check=True)
if not all(c.isalnum() or c in '.+~-' for c in args.version): raise SystemExit('Invalid version')
versions=[subprocess.check_output([str(root/'target/x86_64-unknown-linux-musl/release'/name),'--version'],text=True).strip().split(' ',1)[1] for name in ['dainet','dainetd']]
if len(set(versions))!=1:raise SystemExit('CLI and daemon build versions differ; finish the build before packaging.')
milestone=re.search(r'~m(\d+)',args.version)
if milestone and '(experimental M'+milestone.group(1)+')' not in versions[0]:raise SystemExit('Package milestone does not match the built binaries.')
dist=root/'dist'; dist.mkdir(exist_ok=True)
with tempfile.TemporaryDirectory(prefix='dainet-deb-') as temp:
    stage=Path(temp)
    def copy(source,target,mode=0o644):
        dest=stage/target; dest.parent.mkdir(parents=True,exist_ok=True); shutil.copyfile(root/source,dest); dest.chmod(mode)
    for binary in ['dainet','dainetd']:
        copy('target/x86_64-unknown-linux-musl/release/'+binary,'usr/bin/'+binary,0o755)
    if args.public_operator_tools:
        operator_binaries=[
            'dainet-reference-review',
            'dainet-reference-evidence',
            'dainet-reference-aggregate',
            'dainet-reference-review-transaction',
            'dainet-reference-challenge',
            'dainet-reference-adjudicate',
            'dainet-reference-adjudicate-aggregate',
            'dainet-reference-adjudicate-transaction',
            'dainet-reference-submit',
            'dainet-reference-finalized-state',
            'dainet-finality-source',
            'dainet-profile-generate',
            'dainet-public-bootstrap',
        ]
        for binary in operator_binaries:
            source=root/'target/x86_64-unknown-linux-musl/release'/binary
            if not source.is_file():
                raise SystemExit(f'Missing public operator binary {binary}; build workspace release binaries before packaging.')
            copy('target/x86_64-unknown-linux-musl/release/'+binary,'usr/lib/dainet/operator/'+binary,0o755)
    copy('config/system.toml','etc/dainet/config.toml')
    copy('packaging/dainet.service','lib/systemd/system/dainet.service')
    copy('packaging/dainet-runtime.service','lib/systemd/system/dainet-runtime.service')
    for name in ['wire.py','worker.py','smollm.py','fetch_model.py','make_fixture.py']:
        copy('runtime/python/'+name,'usr/lib/dainet/runtime/'+name)
    copy('packaging/install-runtime.py','usr/sbin/dainet-install-runtime',0o755)
    copy('runtime/python/requirements.lock','usr/lib/dainet/runtime/requirements.lock')
    copy('runtime/python/requirements-cuda.lock','usr/lib/dainet/runtime/requirements-cuda.lock')
    notices=(root/'runtime/python/CPU_NOTICES.txt').read_text()
    if 'Lock SHA-256: '+hashlib.sha256((root/'runtime/python/requirements.lock').read_bytes()).hexdigest() not in notices:raise SystemExit('Regenerate CPU notices after changing the runtime lock.')
    copy('runtime/python/CPU_NOTICES.txt','usr/share/doc/dainet/CPU_RUNTIME_NOTICES.txt')
    copy('packaging/wait-health','usr/lib/dainet/wait-health',0o755)
    copy('packaging/uninstall.py','usr/sbin/dainet-uninstall',0o755)
    copy('packaging/completions/dainet','usr/share/bash-completion/completions/dainet')
    copy('LICENSE','usr/share/doc/dainet/copyright')
    if 'Cargo.lock SHA-256: '+hashlib.sha256((root/'Cargo.lock').read_bytes()).hexdigest() not in (root/'dist/THIRD_PARTY_NOTICES.txt').read_text():raise SystemExit('Regenerate locked dependency metadata and third-party notices before packaging.')
    copy('dist/THIRD_PARTY_NOTICES.txt','usr/share/doc/dainet/THIRD_PARTY_NOTICES.txt')
    copy('docs/INSTALL.md','usr/share/doc/dainet/INSTALL.md')
    if args.desktop:
        for name in ['app.py','bridge.py','client.py','launcher.py','preferences.py','runtime_setup.py','catalog.py','operations.py','tray.py']:
            copy('desktop/'+name,'usr/lib/dainet/desktop/'+name)
        copy('desktop/privileged-helper.py','usr/lib/dainet/desktop/privileged-helper.py',0o755)
        copy('desktop/runtime-setup-helper.py','usr/lib/dainet/desktop/runtime-setup-helper.py',0o755)
        copy('desktop/catalog-install-helper.py','usr/lib/dainet/desktop/catalog-install-helper.py',0o755)
        copy('desktop/dainet-desktop','usr/bin/dainet-desktop',0o755)
        copy('desktop/org.dainet.NodeManager.desktop','usr/share/applications/org.dainet.NodeManager.desktop')
        copy('desktop/org.dainet.desktop.policy','usr/share/polkit-1/actions/org.dainet.desktop.policy')
        copy('docs/public/DESKTOP.md','usr/share/doc/dainet/DESKTOP.md')
    for script in ['postinst','prerm','postrm']: copy('packaging/debian/'+script,'DEBIAN/'+script,0o755)
    desktop_deps=', python3-gi, gir1.2-gtk-3.0, gir1.2-ayatanaappindicator3-0.1 | gir1.2-appindicator3-0.1, librsvg2-common, policykit-1, at-spi2-core' if args.desktop else ''
    description='Experimental DAInet public-testnet candidate node' if args.public_operator_tools else 'Experimental private DAInet node'
    detail=' Includes internal operator tools but no public profile or production authority.' if args.public_operator_tools else ' Private protocol foundation; see the packaged installation guide.'
    (stage/'DEBIAN/control').write_text(f'Package: dainet\nVersion: {args.version}\nSection: net\nPriority: optional\nArchitecture: amd64\nMaintainer: DAInet contributors <maintainers@example.invalid>\nDepends: adduser, systemd, python3, gpgv{desktop_deps}\nDescription: {description}\n{detail}\n')
    (stage/'DEBIAN/conffiles').write_text('/etc/dainet/config.toml\n')
    # Package ownership alone is insufficient: a developer umask of 0002 must
    # not ship group-writable code directories, including privileged helpers.
    stage.chmod(0o755)
    for directory in stage.rglob('*'):
        if directory.is_dir(): directory.chmod(0o755)
    for name in ['control','conffiles']: (stage/'DEBIAN'/name).chmod(0o644)
    output=dist/f'dainet_{args.version}_amd64.deb'
    env=dict(os.environ,SOURCE_DATE_EPOCH=os.environ.get('SOURCE_DATE_EPOCH','1789171200'))
    subprocess.run(['dpkg-deb','--root-owner-group','--build',str(stage),str(output)],check=True,env=env)
checksum=output.with_suffix('.deb.sha256')
checksum.write_text(hashlib.sha256(output.read_bytes()).hexdigest()+'  '+output.name+'\n')
lock=tomllib.loads((root/'Cargo.lock').read_text())
components=[{'type':'library','name':p['name'],'version':p['version'],'purl':f"pkg:cargo/{p['name']}@{p['version']}"} for p in lock['package']]
output.with_suffix('.deb.cdx.json').write_text(json.dumps({'bomFormat':'CycloneDX','specVersion':'1.5','version':1,'components':components},indent=2)+'\n')
output.with_suffix('.deb.build.json').write_text(json.dumps({'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'dirty':bool(subprocess.check_output(['git','status','--porcelain'],cwd=root)),'rust':'1.85.1','target':'x86_64-unknown-linux-musl','package_version':args.version,'desktop_candidate':args.desktop,'public_operator_tools':args.public_operator_tools,'signing':'unsigned until sign-release.sh is invoked'},indent=2)+'\n')
shutil.copyfile(root/'packaging/install.py',dist/'install.py')
print(output)
