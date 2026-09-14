#!/usr/bin/python3
"""Actual HTTPS catalog download interrupted mid-weight-file, then resumed."""
import json
import os
from pathlib import Path
import subprocess
import sys

assert os.geteuid()!=0
root=Path(__file__).resolve().parent.parent
directory=Path(sys.argv[1]).absolute()
assert not directory.exists(),'Use a new disposable download directory'
command=[sys.executable,str(root/'runtime/python/fetch_model.py'),str(directory)]
process=subprocess.Popen(command,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
try:
    while line:=process.stdout.readline():
        value=json.loads(line)
        if value.get('phase')=='failed':raise AssertionError(value)
        if value.get('file')=='model.safetensors' and value.get('completed_bytes',0)>5*1024**2:
            process.terminate();break
    else:raise AssertionError('Weight download did not reach interruption point')
    process.wait(timeout=5)
finally:
    if process.poll() is None:process.terminate();process.wait(timeout=5)
    process.stdout.close();process.stderr.close()
partial=directory/'model.safetensors.partial'
assert 0<partial.stat().st_size<269060552
assert not (directory/'model.safetensors').exists() and not (directory/'import.json').exists()
print('CATALOG_PARTIAL_RETAINED_BEFORE_PUBLICATION',partial.stat().st_size,flush=True)
result=subprocess.run(command,capture_output=True,text=True,timeout=900)
assert result.returncode==0,result.stdout[-4096:]
events=[json.loads(line) for line in result.stdout.splitlines()]
assert events[-1]['phase']=='complete' and events[-1]['verified_bytes']==271176505
assert not partial.exists() and (directory/'model.safetensors').stat().st_size==269060552
offline=subprocess.run(command+['--offline'],capture_output=True,text=True,timeout=30)
assert offline.returncode==0,offline.stdout
print('CATALOG_REAL_HTTPS_RESUME_HASHES_OFFLINE_GATE_PASS',flush=True)
