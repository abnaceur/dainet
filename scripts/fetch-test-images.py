#!/usr/bin/env python3
"""Download immutable test VM images and verify checked-in hashes before use."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import urllib.request
root=Path(__file__).resolve().parent.parent
folder=root/'.build/vm-images'; folder.mkdir(parents=True,exist_ok=True)
def checksum(path,expected):
    digest=hashlib.sha512() if len(expected)==128 else hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda:stream.read(1024*1024),b''): digest.update(chunk)
    return digest.hexdigest()==expected

def fetch(item):
    name,spec=item; target=folder/(name+'.qcow2')
    if not target.exists() or not checksum(target,spec['checksum']):
        partial=target.with_suffix('.partial')
        with urllib.request.urlopen(spec['url'],timeout=180) as source, partial.open('wb') as out:
            while chunk:=source.read(1024*1024): out.write(chunk)
        if not checksum(partial,spec['checksum']): raise RuntimeError('Image checksum mismatch: '+name)
        partial.replace(target)
    target.with_suffix('.source').write_text(spec['url']+'\n'+spec['checksum']+'\n')
    print(name+': verified',flush=True)
with ThreadPoolExecutor(max_workers=3) as pool:
    list(pool.map(fetch,json.loads((root/'tests/cloud-images.json').read_text()).items()))
