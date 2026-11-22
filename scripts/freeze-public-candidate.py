#!/usr/bin/env python3
"""Freeze an unsigned review candidate's exact source without changing Git state."""

import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parent.parent


def digest(path):
    with path.open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package', type=Path)
    args = parser.parse_args()
    package = args.package.absolute()
    if package.is_symlink() or not package.is_file() or package.suffix != '.deb':
        parser.error('Expected a regular .deb candidate')
    metadata_path = Path(str(package) + '.build.json')
    metadata = json.loads(metadata_path.read_text())
    if not metadata['desktop_candidate'] or not metadata['public_operator_tools']:
        parser.error('Expected a desktop/public operator candidate')
    if metadata['signing'] != 'unsigned until sign-release.sh is invoked':
        parser.error('This workflow freezes unsigned review candidates only')
    package_hash = digest(package)
    if Path(str(package) + '.sha256').read_text().split() != [package_hash, package.name]:
        parser.error('Package checksum mismatch')
    sources = metadata['source_files']
    source_map_hash = hashlib.sha256(
        json.dumps(sources, sort_keys=True, separators=(',', ':')).encode()
    ).hexdigest()
    if not sources or source_map_hash != metadata['source_tree_sha256']:
        parser.error('Invalid source map')
    version = metadata['package_version']
    if not version or any(c not in '0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.+~-' for c in version):
        parser.error('Invalid candidate version')
    archive = package.parent / f'dainet-source-{version}-candidate.tar.gz'
    manifest = package.parent / f'dainet-{version}-candidate.json'
    if archive.exists() or manifest.exists():
        parser.error('Candidate already frozen; use a new version')
    # Write privately first. A failure leaves previous artifacts untouched, and
    # hard-link publication rejects concurrent attempts to reuse this version.
    with tempfile.TemporaryDirectory(prefix='.freeze-', dir=package.parent) as name:
        staged = Path(name) / archive.name
        with tarfile.open(staged, 'w:gz') as output:
            for relative, expected in sorted(sources.items()):
                path = PurePosixPath(relative)
                if path.is_absolute() or '..' in path.parts or not path.parts or path.parts[0] in {'.git', '.build', 'target', 'dist'}:
                    parser.error(f'Unsafe source path: {relative}')
                source = ROOT / path
                if source.is_symlink() or not source.is_file() or not source.resolve().is_relative_to(ROOT):
                    parser.error(f'Unsafe source file: {relative}')
                raw = source.read_bytes()
                if hashlib.sha256(raw).hexdigest() != expected:
                    parser.error(f'Source changed after packaging: {relative}')
                entry = tarfile.TarInfo(relative)
                entry.size = len(raw)
                entry.mode = 0o755 if source.stat().st_mode & 0o111 else 0o644
                output.addfile(entry, io.BytesIO(raw))
        description = {
            'schema_version': 1,
            'stage': 'unsigned-source-review-candidate',
            'production_accepted': False,
            'package': package.name,
            'package_sha256': package_hash,
            'build_metadata': metadata_path.name,
            'build_metadata_sha256': digest(metadata_path),
            'source_archive': archive.name,
            'source_archive_sha256': digest(staged),
            'source_files': len(sources),
            'source_tree_sha256': source_map_hash,
            'source_commit': metadata['source_commit'],
            'dirty': metadata['dirty'],
            'limitations': 'See docs/public/PUBLIC_LAUNCH_REQUIREMENTS.md in the source archive. No production signing, installation or deployment acceptance is implied.',
        }
        staged_manifest = Path(name) / manifest.name
        staged_manifest.write_text(json.dumps(description, indent=2) + '\n')
        os.link(staged, archive)
        os.link(staged_manifest, manifest)
    print(json.dumps(description, indent=2))


if __name__ == '__main__':
    main()
