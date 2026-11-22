#!/usr/bin/env python3
"""Extract notices from locally cached CPU wheels verified against the runtime lock."""
from pathlib import Path
import argparse,email,hashlib,re,zipfile
root=Path(__file__).resolve().parent.parent
parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--profile',choices=['cpu','cuda'],default='cpu');parser.add_argument('--wheelhouse',type=Path);args=parser.parse_args()
lock=(root/'runtime/python'/('requirements.lock' if args.profile=='cpu' else 'requirements-cuda.lock')).read_text()
wheelhouse=args.wheelhouse or root/'.build/ml-wheels'
normalize=lambda s:re.sub(r'[-_.]+','-',s).lower()
required={}
for line in lock.replace('\\\n','').splitlines():
    match=re.match(r'([\w.-]+)==([^\s]+)',line)
    if match:required[normalize(match[1])]=(match[2],set(re.findall(r'sha256:([0-9a-f]{64})',line)))
found={}
for path in sorted(wheelhouse.glob('*.whl')):
    with zipfile.ZipFile(path) as wheel:
        metadata=email.message_from_bytes(wheel.read(next(n for n in wheel.namelist() if n.endswith('.dist-info/METADATA'))))
        name=normalize(metadata['Name']);version=metadata['Version']
        if name not in required or version!=required[name][0] or name in found:continue
        with path.open('rb') as stream:digest=hashlib.file_digest(stream,'sha256').hexdigest()
        if digest not in required[name][1]:continue
        parts=[f'{metadata["Name"]} {version}',f'Source wheel: {path.name}',f'SHA-256: {digest}',f'License declaration: {metadata.get("License-Expression") or metadata.get("License") or "See included upstream license files"}']
        for entry in wheel.namelist():
            if '.dist-info/' in entry and not entry.endswith('/') and ('.dist-info/licenses/' in entry or Path(entry).name.upper().startswith(('LICENSE','LICENCE','COPYING','NOTICE'))):
                parts.extend([f'Upstream file: {entry}',wheel.read(entry).decode('utf-8',errors='replace')])
        found[name]='\n\n'.join(parts)
assert set(found)==set(required),set(required)-set(found)
text=args.profile.upper()+' reference runtime dependency notices\n\nLock SHA-256: '+hashlib.sha256(lock.encode()).hexdigest()+'\n\nExtracted from hash-verified pinned Linux CPython 3.12 wheels. Other Python/GPU profiles need their own binary-license review. This records upstream declarations and included license texts.\n\n'+'\n\n'+'\n\n' .join(found[n] for n in sorted(found))+'\n'
(root/'runtime/python'/(args.profile.upper()+'_NOTICES.txt')).write_text(text)
print(len(found),'dependencies;',len(text.encode()),'notice bytes')
