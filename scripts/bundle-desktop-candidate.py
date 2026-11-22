#!/usr/bin/env python3
"""Bundle an already built development desktop/public package without changing the host."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--version',required=True)
parser.add_argument('--keyring',type=Path,required=True,help='Public development verification keyring; never a private key directory')
parser.add_argument('--open-testnet', action='store_true', help='Bundle the permissionless-testnet client and its joining instructions')
args=parser.parse_args()
if not re.fullmatch(r'[0-9][0-9.]*~(?:desktop|public)[0-9]+',args.version):parser.error('Expected a desktop or public candidate package version')
root=Path(__file__).resolve().parent.parent;dist=root/'dist'
package=dist/f'dainet_{args.version}_amd64.deb'
metadata=json.loads(Path(str(package)+'.build.json').read_text())
if not metadata.get('desktop_candidate') or metadata.get('dirty'):raise SystemExit('Require a clean-source desktop candidate package')
public_candidate='~public' in args.version
if public_candidate and not metadata.get('public_operator_tools'):raise SystemExit('Require public operator tools in a public candidate')
if args.open_testnet and not public_candidate:
    parser.error('--open-testnet requires a public candidate')
payload=subprocess.check_output(['dpkg-deb','--contents',str(package)],text=True)
has_setup='runtime-setup-helper.py' in payload
has_catalog='catalog-install-helper.py' in payload
has_tray='desktop/tray.py' in payload
has_web_ai=public_candidate
tray_instructions=('With a connected desktop tray, Keep running hides the manager. The tray\ncan reopen it or request pause/resume. Without a tray, reopen from the app menu.\nStale tray state requires refresh; public onboarding and GPU controls remain open.\n' if has_tray else 'Tray controls are not included in this older package.\n')
setup_instructions=('Use Setup to inspect the pinned CPU runtime, read dependency licenses, and\nreview installation. Installation has a separate administrator authorization\nand continues as a system service when the app closes. Then configure local\nexecution limits in Resources. Exact runtime dependency download size is not yet cataloged.\n' if has_setup else 'The pinned reference runtime is installed separately; see docs/RUNTIME.md.\n')
catalog_instructions=('In Resources, enable local CPU execution and assign at least 2 GiB RAM.\nIn Models, download/verify the SmolLM2 starter model (259 MiB), then review\nUse starter model locally. Activation has its own administrator authorization.\nOpen Use AI and select the new root to run local inference. GPU and network\nadmission for this model are not enabled. See docs/public/MODEL_CATALOG_PLAN.md.\n' if has_catalog else '')
web_instructions=('Use AI also offers Open Web AI. It opens the node-owned loopback page in\nyour default browser; it has no hosted service or cloud account. Community and\nautomatic execution show the maximum provisional charge and prompt disclosure\nbefore submission. Never proxy or expose port 8123.\n' if has_web_ai else '')
keyring=args.keyring.resolve()
if not keyring.is_file():raise SystemExit('Public keyring file is required')
subprocess.run(['gpgv','--keyring',str(keyring),str(package)+'.sha256.asc',str(package)+'.sha256'],check=True)
digest=hashlib.sha256(package.read_bytes()).hexdigest()
if Path(str(package)+'.sha256').read_text().split()!=[digest,package.name]:raise SystemExit('Package checksum mismatch')
name='dainet-linux-amd64-'+args.version.replace('~','-')+'-candidate'
output=dist/name;archive=dist/(name+'.tar.gz')
if output.exists() or archive.exists():raise SystemExit('Candidate bundle already exists; use a new version rather than overwriting it')
with tempfile.TemporaryDirectory(prefix='.desktop-bundle-',dir=dist) as directory:
    stage=Path(directory)/name;stage.mkdir()
    suffixes = ['', '.sha256', '.sha256.asc', '.cdx.json']
    if not args.open_testnet:
        suffixes.append('.build.json')
    for suffix in suffixes:
        shutil.copyfile(str(package)+suffix,stage/(package.name+suffix))
    shutil.copyfile(dist/'install.py',stage/'install.py')
    shutil.copyfile(keyring,stage/'development-release.gpg')
    shutil.copyfile(root/'LICENSE',stage/'LICENSE')
    # Preserve relative documentation/evidence links, including runtime setup.
    if args.open_testnet:
        shutil.copyfile(root/'docs/public/OPERATOR_GENESIS.md', stage/'OPERATOR_GENESIS.md')
    else:
        shutil.copytree(root/'docs',stage/'docs')
    shutil.copyfile(dist/'THIRD_PARTY_NOTICES.txt',stage/'THIRD_PARTY_NOTICES.txt')
    if args.open_testnet:
        guide = (root/'docs/public/OPEN_TESTNET_CLIENT.md').read_text()
        (stage/'INSTALL.txt').write_text(guide.replace('{package}', package.name).replace('{version}', args.version))
    else:
        (stage/'INSTALL.txt').write_text(f'''DAInet Linux {'public-testing' if public_candidate else 'desktop'} candidate {args.version}

This is an installable development candidate, not accepted production.
Supported hosts: Ubuntu 22.04/24.04 or Debian 12, amd64, systemd.

From this extracted directory:
  sudo python3 install.py './{package.name}' --version '{args.version}' --keyring ./development-release.gpg

Then launch DAInet from the application menu, or run:
  dainet-desktop

Run the app as your normal user. Connect to node opens Linux administrator
authorization for system-node management. Configure limits in Resources.
{setup_instructions}
{catalog_instructions}
{web_instructions}
Settings controls whether closing asks, leaves the node running or pauses it.
Pause is live and clears if the daemon service restarts. In-window requests
are cancelled when closing. Model inspection/pinning is not model admission.
{tray_instructions}

The installer verifies the package and refreshes APT metadata for GTK/Polkit
dependencies. --offline requires dependencies already installed or cached.
Upgrades preserve node identity, configuration and data. The operator's current
network configuration remains in effect. Fresh installs start private with
sharing disabled; this archive intentionally contains no automatically trusted
public profile. Join only with a separately authenticated signed profile and
onboarding inventory from the intended network operator set.

The included key is a same-host development verification key, not production
release custody. This bundle does not establish production release trust,
independent operators, Internet reachability, security review or an observation
period. Local model activation does not grant
network admission; installing the runtime does not authorize any model. Existing
reference-runtime installation instructions are in docs/INSTALL.md.

Package source: {metadata['source_commit']}
Read docs/PUBLIC_IMPLEMENTATION_STATUS.md for evidence and remaining gates.
Uninstall preserving node data: sudo dainet-uninstall
Per-user app preferences are preserved under ~/.config/dainet-desktop.
''')
    def public_member(entry):
        entry.uid = entry.gid = 0
        entry.uname = entry.gname = 'root'
        entry.mode = 0o755 if entry.isdir() else 0o644
        entry.mtime = 0
        return entry
    with tarfile.open(archive,'w:gz') as bundle:
        bundle.add(stage, arcname=name, filter=public_member if args.open_testnet else None)
    shutil.move(str(stage),output)
Path(str(archive)+'.sha256').write_text(hashlib.sha256(archive.read_bytes()).hexdigest()+'  '+archive.name+'\n')
print(output)
print(archive)
