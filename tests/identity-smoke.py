#!/usr/bin/env python3
"""Actual daemon restart, identity permissions, SQLite and diagnostic redaction."""
import json
import os
from pathlib import Path
import signal
import sqlite3
import subprocess
import tarfile
import tempfile
import time
root=Path(__file__).resolve().parent.parent
cli=root/'target/debug/dainet'; daemon=root/'target/debug/dainetd'
assert os.geteuid()!=0,'Run this integration test unprivileged'
with tempfile.TemporaryDirectory(prefix='dn-id-') as name:
    folder=Path(name); config=folder/'config.toml'; data=folder/'data'; cache=folder/'cache'; sock=folder/'run/control.sock'
    config.write_text(f'schema_version=1\nmode="private"\nsharing=false\ndata_dir="{data}"\ncache_dir="{cache}"\nsocket_path="{sock}"\n')
    command=[str(cli),'--config',str(config)]
    def start():
        process=subprocess.Popen([str(daemon),'--config',str(config)],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        deadline=time.monotonic()+10
        while time.monotonic()<deadline:
            if subprocess.run(command+['node','status','--json'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0: return process
            if process.poll() is not None: raise AssertionError(process.communicate())
            time.sleep(.1)
        process.kill(); process.wait(); raise AssertionError('startup deadline')
    process=start()
    try:
        key=data/'identity.key'; secret=key.read_bytes(); assert len(secret)==32 and key.stat().st_mode&0o777==0o600
        before=subprocess.check_output(command+['identity','show','--json'])
        process.kill(); process.wait()
        process=start()
        assert key.read_bytes()==secret
        assert subprocess.check_output(command+['identity','show','--json'])==before
        with sqlite3.connect(data/'node.sqlite3') as database:
            assert database.execute('PRAGMA user_version').fetchone()[0]==2
            assert database.execute('SELECT COUNT(*) FROM audit').fetchone()[0]>=2
        archive=folder/'diagnostics.tar.gz'
        subprocess.run(command+['node','diagnostics',str(archive)],check=True)
        assert archive.stat().st_mode&0o777==0o600
        with tarfile.open(archive) as tar:
            assert tar.getnames()==['diagnostics.json']
            report=tar.extractfile('diagnostics.json').read()
            assert secret not in report and secret.hex().encode() not in report
            assert b'ed25519:' not in report and b'identity.key' not in report
            assert json.loads(report)['database']['schema_version']==2
        process.terminate(); process.wait(timeout=5)
        key.chmod(0o644)
        assert subprocess.run([str(daemon),'--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=5).returncode!=0
        assert key.read_bytes()==secret
        print('IDENTITY_RESTART_DIAGNOSTICS_GATE_PASS')
    finally:
        if process.poll() is None: process.kill(); process.wait()
