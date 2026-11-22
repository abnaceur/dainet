#!/usr/bin/env python3
"""Actual pinned HTTPS interruption/resume plus local installer boundary checks."""
import hashlib,importlib.util,json,os,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('downloads',ROOT/'packaging/runtime-download.py');d=importlib.util.module_from_spec(spec);spec.loader.exec_module(d)
for profile,lock in [('cpu','requirements.lock'),('cuda','requirements-cuda.lock')]:
    for version in ['3.10','3.11','3.12']:
        plan=d.selected(ROOT/'runtime/python/downloads.json',ROOT/'runtime/python'/lock,profile,version)
        assert plan['download_bytes']==sum(w['size'] for w in plan['wheels'])
plan=d.selected(ROOT/'runtime/python/downloads.json',ROOT/'runtime/python/requirements.lock','cpu','3.12')
wheel=next(w for w in plan['wheels'] if w['name']=='networkx')
one={'wheels':[wheel],'download_bytes':wheel['size']}
with tempfile.TemporaryDirectory(prefix='dainet-runtime-download-') as name:
    root=Path(name);cache=root/'wheels'
    def interrupt(done,total,file):
        if 0<done<total:raise InterruptedError('controlled local interruption')
    try:d.download(one,cache,interrupt)
    except InterruptedError:pass
    else:raise AssertionError('expected real partial transfer')
    partial=cache/(wheel['filename']+'.partial');assert 0<partial.stat().st_size<wheel['size']
    assert not (cache/wheel['filename']).exists()
    values=[];d.download(one,cache,lambda done,total,file:values.append(done))
    assert values[-1]==wheel['size'];d.verify(cache/wheel['filename'],wheel);assert not partial.exists()
    raw=(cache/wheel['filename']).read_bytes();assert hashlib.sha256(raw).hexdigest()==wheel['sha256']
    (cache/wheel['filename']).write_bytes(b'x'*len(raw))
    try:d.download(one,cache,lambda *args:None)
    except ValueError:pass
    else:raise AssertionError('corrupt completed cache accepted')
    link=root/'linked';link.symlink_to(cache,target_is_directory=True)
    try:d.download(one,link,lambda *args:None)
    except ValueError:pass
    else:raise AssertionError('symlink cache accepted')
    catalog=json.loads((ROOT/'runtime/python/downloads.json').read_bytes())
    catalog['profiles']['cpu']['python']['3.12']['wheels'][0]['url']='http://127.0.0.1/private'
    changed=root/'changed.json';changed.write_text(json.dumps(catalog))
    try:d.selected(changed,ROOT/'runtime/python/requirements.lock','cpu','3.12')
    except ValueError:pass
    else:raise AssertionError('untrusted runtime source accepted')
print('RUNTIME_PINNED_HTTPS_INTERRUPTION_RESUME_CORRUPTION_AND_PATH_REJECTION_PASS')
