#!/usr/bin/env python3
"""Run required installer tests in clean QEMU/KVM systemd guests."""
import argparse
import re
import shlex
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import time

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('distribution',choices=['jammy','noble','bookworm'])
parser.add_argument('--package-version',default='0.1.0~m1')
parser.add_argument('--runtime',action='store_true')
parser.add_argument('--verified-updates',action='store_true',help='Exercise the separately authorized signed desktop update service in place of the offline upgrade subcheck')
parser.add_argument('--trained',action='store_true',help='Include pinned trained model onboarding and actual CPU inference')
parser.add_argument('--signed-reference',action='store_true',help='Exercise installed provider signing with verified account and durable sequence')
parser.add_argument('--ordered-reference',action='store_true',help='Require durable local nonce and v4 start grant in the installed runtime test')
parser.add_argument('--reference-execution',action='store_true',help='Exercise actual funded reference execution against installed CPU broker')
parser.add_argument('--test-keyring',type=Path,help='Disposable development public keyring used only to verify the supplied package fixtures')
parser.add_argument('--package-dir',type=Path,help='Isolated package fixtures with disposable signatures; defaults to dist')
args=parser.parse_args()
if args.verified_updates and args.runtime:parser.error('--verified-updates is a separate installer lifecycle scenario')
if args.signed_reference and not args.ordered_reference:parser.error('--signed-reference requires --ordered-reference')
if args.ordered_reference and not args.reference_execution:parser.error('--ordered-reference requires --reference-execution')
if args.reference_execution and not args.trained:parser.error('--reference-execution requires --trained')
if args.trained and (not args.runtime or args.distribution!='noble'):parser.error('--trained requires --runtime on noble')
if not re.fullmatch(r'[A-Za-z0-9.+~:-]+',args.package_version): raise ValueError('invalid package version')
root=Path(__file__).resolve().parent.parent; image=root/'.build/vm-images'/f'{args.distribution}.qcow2'
package_dir=(args.package_dir or root/'dist').resolve(strict=True)
test_keyring=(args.test_keyring or root/'.build/test-release.gpg').resolve()
assert test_keyring.is_file() and not test_keyring.is_symlink(), 'Regular test release keyring required'
assert image.is_file() and image.with_suffix('.source').is_file(), 'Verified cloud image required'
required_commands=['cloud-localds','qemu-img','qemu-system-x86_64','ssh','scp','ssh-keygen']
missing_commands=[command for command in required_commands if shutil.which(command) is None]
if missing_commands:parser.error('missing VM tools: '+', '.join(missing_commands))
expected=image.with_suffix('.source').read_text().splitlines()[1]
digest=hashlib.sha512() if len(expected)==128 else hashlib.sha256()
with image.open('rb') as stream:
    for chunk in iter(lambda: stream.read(1024*1024),b''): digest.update(chunk)
assert digest.hexdigest()==expected, 'Cloud image checksum mismatch'
with tempfile.TemporaryDirectory(prefix='dainet-vm-',dir=root/'.build') as folder:
    work=Path(folder); os.chmod(work,0o700)
    subprocess.run(['ssh-keygen','-q','-t','ed25519','-N','','-f',str(work/'ssh')],check=True)
    user='tester'
    userdata={'users':[{'name':user,'shell':'/bin/bash','sudo':'ALL=(ALL) NOPASSWD:ALL','ssh_authorized_keys':[(work/'ssh.pub').read_text().strip()]}], 'ssh_pwauth':False,'disable_root':True,'package_update':False,'package_upgrade':False}
    (work/'user-data').write_text('#cloud-config\n'+json.dumps(userdata))
    (work/'meta-data').write_text('instance-id: '+work.name+'\nlocal-hostname: dainet-test\n')
    subprocess.run(['cloud-localds',str(work/'seed.img'),str(work/'user-data'),str(work/'meta-data')],check=True)
    subprocess.run(['qemu-img','create','-f','qcow2','-F','qcow2','-b',str(image),str(work/'disk.qcow2'),'8G'],check=True)
    with socket.socket() as probe: probe.bind(('127.0.0.1',0)); port=probe.getsockname()[1]
    log=(work/'serial.log').open('w')
    process=subprocess.Popen(['qemu-system-x86_64','-enable-kvm','-cpu','host','-m','4096' if args.trained else '2048' if args.runtime else '1024','-smp','2','-nographic','-monitor','none','-drive',f'file={work}/disk.qcow2,if=virtio','-drive',f'file={work}/seed.img,if=virtio,format=raw','-netdev',f'user,id=n0,hostfwd=tcp:127.0.0.1:{port}-:22','-device','virtio-net-pci,netdev=n0'],stdout=log,stderr=subprocess.STDOUT)
    ssh=['ssh','-i',str(work/'ssh'),'-p',str(port),'-o','StrictHostKeyChecking=accept-new','-o',f'UserKnownHostsFile={work}/known_hosts','-o','ConnectTimeout=3','-o','BatchMode=yes',user+'@127.0.0.1']
    try:
        deadline=time.monotonic()+240
        while time.monotonic()<deadline:
            if process.poll() is not None: raise RuntimeError('QEMU exited')
            if subprocess.run(ssh+['true'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0: break
            time.sleep(2)
        else: raise RuntimeError('guest SSH startup timeout')
        # cloud-init can restart sshd after the initial SSH readiness probe.
        cloud_deadline=time.monotonic()+120
        for attempt in range(6):
            ready=subprocess.run(ssh+['sudo cloud-init status --wait'],timeout=max(1,cloud_deadline-time.monotonic()))
            if ready.returncode==0:break
            if ready.returncode!=255 or attempt==5 or time.monotonic()+2>=cloud_deadline:
                ready.check_returncode()
            time.sleep(2)
        subprocess.run(ssh+['mkdir -p /tmp/dainet-test'],check=True)
        scp=['scp','-q','-i',str(work/'ssh'),'-P',str(port),'-o',f'UserKnownHostsFile={work}/known_hosts','-o','BatchMode=yes']
        packages=[package_dir/f'dainet_{args.package_version}_amd64.deb',package_dir/f'dainet_{args.package_version}+upgrade_amd64.deb']
        files=[Path(str(p)+suffix) for p in packages for suffix in ['', '.sha256','.sha256.asc']]+[root/'dist/install.py',root/'tests/installer-guest.py',root/'tests/desktop-update-guest.py',root/'tests/desktop-installed-guest.py',root/'tests/desktop-operations.py',root/'tests/desktop-resources.py']
        if args.runtime:files += [root/'tests/runtime-guest.py',root/'tests/desktop-runtime-guest.py',root/'tests/desktop-setup-guest.py',root/'.build/runtime-fixtures.tar']
        if args.trained:files += [root/'tests/trained-runtime-guest.py',root/'tests/trained-desktop-guest.py',root/'.build/trained-model.tar']
        if args.reference_execution:
            files += [root/'tests/reference-execution-guest.py',root/'tests/consensus-engine.py',root/'tests/consensus_links.py',root/'.build/tools/cometbft-v0.38.25',root/'target/debug/dainet-consensus-adapter']
            files += [root/'target/debug/examples'/name for name in ['governance-driver','verify-engine-fixture','verify-work-fixture','execute-funded-fixture','prepare-start-client']]
        subprocess.run(scp+[str(f) for f in files]+[user+'@127.0.0.1:/tmp/dainet-test/'],check=True)
        subprocess.run(scp+[str(test_keyring),user+'@127.0.0.1:/tmp/dainet-test/test-release.gpg'],check=True)
        subprocess.run(ssh+[shlex.join(['sudo','python3','/tmp/dainet-test/runtime-guest.py' if args.runtime else '/tmp/dainet-test/installer-guest.py',args.package_version,*(['--verified-updates'] if args.verified_updates else [])])],check=True,timeout=1200)
        if args.trained:subprocess.run(ssh+['sudo python3 /tmp/dainet-test/trained-runtime-guest.py'],check=True,timeout=1200)
        if args.reference_execution:
            subprocess.run(ssh+['sudo python3 /tmp/dainet-test/reference-execution-guest.py'+(' --signed-start' if args.signed_reference else ' --ordered-start' if args.ordered_reference else '')],check=True,timeout=600)
            evidence=root/'.build'/('reference-execution-vm-evidence-'+str(time.time_ns()))
            evidence.mkdir(mode=0o700)
            subprocess.run(scp+['-r',user+'@127.0.0.1:/tmp/dainet-test/reference-execution-evidence/.',str(evidence)],check=True)
            print('REFERENCE_EXECUTION_PUBLIC_EVIDENCE '+str(evidence),flush=True)
    except Exception:
        subprocess.run(ssh+["sudo journalctl --no-pager -n 60 -u dainet.service -u dainet-runtime.service -u dainet-runtime-setup.service -u 'dainet-job-*'"],timeout=15,check=False)
        log.flush(); print((work/'serial.log').read_text()[-16000:],flush=True); raise
    finally:
        process.terminate()
        try: process.wait(timeout=10)
        except subprocess.TimeoutExpired: process.kill(); process.wait()
        log.close()
