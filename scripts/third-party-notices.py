#!/usr/bin/env python3
"""Collect declared licenses and shipped license text from locked build dependencies."""
import hashlib
import json
from pathlib import Path
root=Path(__file__).resolve().parent.parent
metadata=json.loads((root/'.build/cargo-metadata.json').read_text())
text=['DAInet third-party notices\nGenerated from the locked Linux build dependency graph.\nCargo.lock SHA-256: '+hashlib.sha256((root/'Cargo.lock').read_bytes()).hexdigest()+'\n']
for package in sorted(metadata['packages'],key=lambda p:p['name']):
    if package['source'] is None: continue
    directory=Path(package['manifest_path'].replace('/workspace',str(root),1)).parent
    text.append('\n=== '+package['name']+' '+package['version']+' ===\nDeclared license: '+str(package['license'])+'\n')
    files=[p for p in directory.iterdir() if p.is_file() and p.name.upper().startswith(('LICENSE','COPYING','NOTICE'))]
    for file in files: text.append('\n'+file.name+'\n'+file.read_text(errors='replace'))
    if not files: text.append('License text not packaged upstream; see declared SPDX license and crate source.\n')
(root/'dist').mkdir(exist_ok=True)
(root/'dist/THIRD_PARTY_NOTICES.txt').write_text('\n'.join(text))
