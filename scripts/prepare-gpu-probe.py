#!/usr/bin/env python3
"""Prepare the isolated CUDA probe with cached, resumable, hash-checked wheels."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import platform
import re
import shutil
import subprocess
import sys

if os.geteuid() == 0:
    raise SystemExit('Run as the ordinary development user; no host installation is needed.')
if platform.system() != 'Linux' or sys.version_info[:2] != (3, 12) or platform.machine() != 'x86_64':
    raise SystemExit('This controlled GPU probe requires Linux x86_64 with Python 3.12.')
root = Path(__file__).resolve().parents[1]
build = root / '.build'
build.mkdir(exist_ok=True)
if shutil.disk_usage(build).free < 20 * 1024**3:
    raise SystemExit('Require 20 GiB free for cached wheels, extraction and the isolated environment.')
environment = build / 'gpu-probe'
python = environment / 'bin/python'
if not python.exists():
    subprocess.run([sys.executable, '-m', 'venv', str(environment)], check=True)
cache = build / 'gpu-probe-cache'
wheels = build / 'gpu-probe-wheels'
wheels.mkdir(exist_ok=True)
base = [str(python), '-m', 'pip', '--disable-pip-version-check', '--cache-dir', str(cache)]
subprocess.run(base + ['install', '--require-hashes', '-r', str(root / 'scripts/gpu-probe-bootstrap.lock')], check=True)
lock = (root / 'runtime/python/requirements-cuda.lock').read_text()
# Preserve every complete pinned requirement/hash block. Each project belongs
# to one worker; the final offline resolver still checks the complete lock.
blocks = re.findall(r'(?m)^[A-Za-z0-9][A-Za-z0-9_.-]*==[^\n]+(?:\n[ \t]+--hash=[^\n]+)*', lock)
if not blocks or len(blocks) != len(re.findall(r'(?m)^[A-Za-z0-9][A-Za-z0-9_.-]*==', lock)):
    raise SystemExit('Unsupported pinned lock layout')
for block in blocks:
    if '--hash=sha256:' not in block:
        raise SystemExit('Every requirement must retain SHA-256 hashes')

def download(index):
    selection = build / f'gpu-probe-download-{index}.lock'
    selection.write_text('--only-binary=:all:\n\n' + '\n\n'.join(blocks[index::4]) + '\n')
    log = build / f'gpu-probe-download-{index}.log'
    with log.open('w') as output:
        completed = subprocess.run(base + ['download', '--no-deps', '--require-hashes',
            '--timeout', '60', '--resume-retries', '8', '--dest', str(wheels), '-r', str(selection)],
            stdout=output, stderr=subprocess.STDOUT)
    return index, completed.returncode

with ThreadPoolExecutor(max_workers=4) as workers:
    outcomes = list(workers.map(download, range(4)))
for index, code in outcomes:
    print(f'wheel group {index}: exit {code}; log .build/gpu-probe-download-{index}.log', flush=True)
if any(code for _, code in outcomes):
    raise SystemExit('Wheel preparation failed; retain the cache and retry. No GPU pass is implied.')
subprocess.run(base + ['install', '--no-index', '--find-links', str(wheels), '--require-hashes',
    '-r', str(root / 'runtime/python/requirements-cuda.lock')], check=True)
print('GPU_PROBE_HASH_PINNED_OFFLINE_INSTALL_PASS', flush=True)
