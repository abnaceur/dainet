#!/usr/bin/env python3
"""Real package/signature checks only; never installs a package or changes host trust."""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'desktop'))
import updates
from bridge import command, execute


def run(*args):
    return subprocess.check_output(list(map(str, args)), stderr=subprocess.STDOUT, timeout=30)


def rejects(fn):
    try:
        fn()
    except (ValueError, OSError):
        return
    raise AssertionError('Unsafe update accepted')


with tempfile.TemporaryDirectory(prefix='dainet-update-verification-') as temporary:
    root = Path(temporary)
    signing = root / 'signing'
    signing.mkdir(mode=0o700)
    gpg = ['gpg', '--homedir', signing, '--batch', '--pinentry-mode', 'loopback', '--passphrase', '']
    run(*gpg, '--quick-generate-key', 'Disposable update test <test@example.invalid>', 'ed25519', 'sign', '1d')
    stage = root / 'stage'
    stage.mkdir(mode=0o700)
    (stage / 'release.gpg').write_bytes(run(*gpg, '--export'))
    payload = root / 'payload'
    (payload / 'DEBIAN').mkdir(parents=True)
    (payload / 'DEBIAN/control').write_text('Package: dainet\nVersion: 0.2.0~update2\nArchitecture: amd64\nMaintainer: Test <test@example.invalid>\nDescription: Non-installed update verification fixture\n')
    name = 'dainet_0.2.0~update2_amd64.deb'
    package = stage / name
    run('dpkg-deb', '--build', '--root-owner-group', payload, package)
    checksum = stage / (name + '.sha256')
    sha = hashlib.sha256(package.read_bytes()).hexdigest()
    checksum.write_text(sha + '  ' + name + '\n')
    run(*gpg, '--armor', '--detach-sign', checksum)
    plan = updates.verify(stage, name, sha, '0.2.0~update1')
    assert plan['target_version'] == '0.2.0~update2' and plan['sha256'] == sha
    assert len(plan['signing_fingerprint']) == 40
    assert updates.verify(stage, name, sha, '0.2.0~update1') == plan
    rejects(lambda: updates.verify(stage, name, sha, '0.2.0~update2'))
    rejects(lambda: updates.verify(stage, name, sha, '0.2.0~update3'))
    rejects(lambda: updates.verify(stage, name, '0' * 64, '0.2.0~update1'))
    old = package.read_bytes()
    package.write_bytes(old + b'changed')
    rejects(lambda: updates.verify(stage, name, sha, '0.2.0~update1'))
    package.write_bytes(old)
    signed = checksum.read_bytes()
    checksum.write_bytes(signed.replace(b'  ', b' other '))
    rejects(lambda: updates.verify(stage, name, sha, '0.2.0~update1'))
    checksum.write_bytes(signed)
    key = (stage / 'release.gpg').read_bytes()
    (stage / 'release.gpg').write_bytes(b'not a trusted key')
    rejects(lambda: updates.verify(stage, name, sha, '0.2.0~update1'))
    (stage / 'release.gpg').write_bytes(key)
    # A legitimate signature on another package is still not update authority.
    (payload / 'DEBIAN/control').write_text((payload / 'DEBIAN/control').read_text().replace('Package: dainet', 'Package: other'))
    other = root / 'other.deb'
    run('dpkg-deb', '--build', '--root-owner-group', payload, other)
    package.write_bytes(other.read_bytes())
    other_hash = updates.digest(package)
    checksum.write_text(other_hash + '  ' + name + '\n')
    (stage / (name + '.sha256.asc')).unlink()
    run(*gpg, '--armor', '--detach-sign', checksum)
    rejects(lambda: updates.verify(stage, name, other_hash, '0.2.0~update1'))

    # User-cache import is isolated here. The production helper still derives
    # the path from PKEXEC_UID and never accepts a caller-supplied directory.
    updates.cache = lambda uid: root / 'cache'
    imported = updates.import_download(package)
    assert imported == updates.import_download(package)
    with tempfile.TemporaryDirectory(dir=root) as copy:
        with updates.directory(stage) as descriptor:
            os.symlink(package, stage / 'link')
            rejects(lambda: updates.copy_regular(descriptor, 'link', Path(copy) / 'link', os.getuid(), 1024**2))
            os.mkfifo(stage / 'fifo')
            rejects(lambda: updates.copy_regular(descriptor, 'fifo', Path(copy) / 'fifo', os.getuid(), 1024**2))
            rejects(lambda: updates.copy_regular(descriptor, name, Path(copy) / 'small', os.getuid(), 1))
            os.link(package, stage / 'hardlink')
            rejects(lambda: updates.copy_regular(descriptor, name, Path(copy) / 'hard', os.getuid(), 1024**2))
            (stage / 'hardlink').unlink()
        os.symlink(stage, root / 'alias')
        rejects(lambda: updates.import_download(root / 'alias' / name))

    request = {'version': 1, 'id': 1, 'operation': 'update-install',
               'arguments': {**imported, 'plan_sha256': plan['plan_sha256'], 'accept_install': True}}
    command(request)
    for extra in ({'keyring': str(stage / 'release.gpg')}, {'accept_install': False}, {'package': '../package.deb'}, {'sha256': 'x'}, {'path': '/etc/shadow'}):
        rejects(lambda: command({**request, 'arguments': {**request['arguments'], **extra}}))
    assert not execute(request, config=str(root / 'node.toml'))['ok']
    print('DESKTOP_UPDATE_REAL_SIGNATURE_HASH_PACKAGE_VERSION_REJECTION_PASS')
    print('DESKTOP_UPDATE_CACHE_SYMLINK_FIFO_HARDLINK_SIZE_AUTHORIZATION_PASS')
    print('Scope: local verification; no installed upgrade, production key or public acceptance')
