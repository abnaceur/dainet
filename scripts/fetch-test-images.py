#!/usr/bin/env python3
"""Download immutable test VM images and verify checked-in hashes before use."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import re
import time
import urllib.error
import urllib.request
root=Path(__file__).resolve().parent.parent
folder=root/'.build/vm-images'; folder.mkdir(parents=True,exist_ok=True)
def checksum(path,expected):
    digest=hashlib.sha512() if len(expected)==128 else hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda:stream.read(1024*1024),b''): digest.update(chunk)
    return digest.hexdigest()==expected

def download(url, partial):
    """Resume bounded ranges; only the pinned whole-image hash permits use."""
    maximum = 8 * 1024**3
    chunk_size = 8 * 1024**2
    failures = 0
    while True:
        offset = partial.stat().st_size if partial.exists() else 0
        if partial.is_symlink() or offset > maximum:
            raise ValueError('Unsafe or oversized partial image')
        request = urllib.request.Request(url, headers={'Range': f'bytes={offset}-{offset+chunk_size-1}', 'Accept-Encoding': 'identity'})
        try:
            with urllib.request.urlopen(request, timeout=30) as source:
                if source.headers.get('Content-Encoding', 'identity') != 'identity':
                    raise ValueError('Unexpected image content encoding')
                if source.status == 206:
                    match = re.fullmatch(r'bytes (\d+)-(\d+)/(\d+)', source.headers.get('Content-Range', ''))
                    if not match:
                        raise ValueError('Invalid image range response')
                    start, end, total = map(int, match.groups())
                    if start != offset or not start <= end < total <= maximum or end - start + 1 > chunk_size:
                        raise ValueError('Image range bounds mismatch')
                    expected = end - start + 1
                    mode = 'ab'
                elif source.status == 200:
                    # A server may ignore Range. Restart rather than append a
                    # full image to the retained prefix.
                    total = int(source.headers.get('Content-Length', '0'))
                    if not 0 < total <= maximum:
                        raise ValueError('Missing or excessive image length')
                    offset, expected, mode = 0, total, 'wb'
                else:
                    raise ValueError('Unexpected image download response')
                received = 0
                with partial.open(mode) as out:
                    while received < expected:
                        block = source.read(min(1024**2, expected - received))
                        if not block:
                            raise OSError('Truncated image response')
                        out.write(block)
                        received += len(block)
                    if source.read(1):
                        raise ValueError('Image response exceeded declared range')
                failures = 0
                if offset + received == total:
                    return
        except urllib.error.HTTPError as error:
            if error.code == 416 and offset:
                # Already complete is accepted only by the final pinned hash.
                return
            if error.code not in (408, 429, 500, 502, 503, 504):
                raise
            failures += 1
            if failures >= 4:
                raise
            time.sleep(failures)
        except (OSError, urllib.error.URLError):
            failures += 1
            if failures >= 4:
                raise
            time.sleep(failures)

def fetch(item):
    name,spec=item; target=folder/(name+'.qcow2')
    if not target.exists() or not checksum(target,spec['checksum']):
        partial=target.with_suffix('.partial')
        download(spec['url'], partial)
        if not checksum(partial,spec['checksum']): raise RuntimeError('Image checksum mismatch: '+name)
        partial.replace(target)
    target.with_suffix('.source').write_text(spec['url']+'\n'+spec['checksum']+'\n')
    print(name+': verified',flush=True)
if __name__ == '__main__':
    with ThreadPoolExecutor(max_workers=3) as pool:
        list(pool.map(fetch,json.loads((root/'tests/cloud-images.json').read_text()).items()))
