#!/usr/bin/env python3
"""Destructive-cache-only check inside this runner's disposable installed VM.

Run as root after the paid role workload. It preserves the selected missing
chunk in a temporary backup, restores it on failure, and never edits identity,
trust, accounting or job journals. All downloads use real peers and CLI calls.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bridge


def request(op, arguments=None, cancelled=lambda: False):
    return bridge.execute({'version': 1, 'id': 1, 'operation': op,
                           'arguments': arguments or {}}, cancelled=cancelled)


def main():
    config=tomllib.loads(Path('/etc/dainet/config.toml').read_text())
    assert config['mode']=='public-testnet' and not config['production_enabled']
    assert Path('/tmp/dainet-test').is_dir()
    def credits():
        value=request('credits');assert value['ok'],value
        return value['result']['public_account']
    before=credits()
    assert before['status']=='finalized'
    value=request('public-model-preview');assert value['ok'],value
    preview=value['result']
    args={k:preview[k] for k in ('root','assignment','profile_fingerprint','providers')}
    args.update(maximum_bytes=preview['total_size'],accept=True)
    for field,value in [('assignment','00'*32),('maximum_bytes',preview['total_size']+1),('accept',False)]:
        bad=dict(args);bad[field]=value
        assert not request('public-model-download',bad)['ok']
    store=Path(config['cache_dir'])
    chunk=next(p for p in (store/'chunks').iterdir() if p.is_file() and p.stat().st_size==4*1024*1024)
    digest=hashlib.sha256(chunk.read_bytes()).hexdigest()
    backup=Path('/tmp/dainet-test')/('retained-chunk-'+chunk.name)
    assert not backup.exists()
    chunk.rename(backup)
    started=time.monotonic()
    try:
        partial=store/'partial'/chunk.name
        def cancelled():
            return partial.exists() and partial.stat().st_size>0
        interrupted=request('public-model-download',args,cancelled)
        assert not interrupted['ok'] and 'cancel' in interrupted['error']['message'].lower(),interrupted
        assert partial.exists() and 0<partial.stat().st_size<4*1024*1024
        resumed=request('public-model-download',args)
        assert resumed['ok'],resumed
        assert resumed['result']=={'root':preview['root'],'verified':True,'admission':'admitted','download_charge':0,'execution_authorized':False},resumed
        assert hashlib.sha256(chunk.read_bytes()).hexdigest()==digest and not partial.exists()
        after=credits()
        assert after['status']=='finalized' and after['available']==before['available'] and after['sequence']==before['sequence']
        print(json.dumps({'scope':'controlled installed VM; real peer transfer; one 4 MiB missing chunk',
                          'success':True,'cancel_retained_partial':True,'resume_verified':True,
                          'credits_unchanged':True,'elapsed_seconds':round(time.monotonic()-started,3)}),flush=True)
    finally:
        if not chunk.exists():backup.rename(chunk)
        elif hashlib.sha256(chunk.read_bytes()).hexdigest()==digest:backup.unlink()


if __name__=='__main__':main()
