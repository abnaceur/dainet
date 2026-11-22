#!/usr/bin/env python3
"""Actual Python cache invalidation across same-size, same-time updates."""
import importlib.util
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('refresh', ROOT / 'packaging/refresh-bytecode.py')
refresh = importlib.util.module_from_spec(spec)
spec.loader.exec_module(refresh)
os.umask(0o077)

with tempfile.TemporaryDirectory() as temp:
    folder = Path(temp)
    source = folder / 'sample.py'
    source.write_text('VALUE = "old"\n')
    stamp = source.stat().st_mtime_ns
    def value():
        return subprocess.check_output([sys.executable, '-I', '-c',
            'import sys;sys.path.insert(0,sys.argv[1]);import sample;print(sample.VALUE)',
            str(folder)], text=True).strip()
    assert value() == 'old'
    source.write_text('VALUE = "new"\n')
    os.utime(source, ns=(stamp, stamp))
    assert value() == 'old', 'Fixture must reproduce stale timestamp cache'
    refresh.refresh(folder)
    assert value() == 'new'
    source.write_text('VALUE = "end"\n')
    os.utime(source, ns=(stamp, stamp))
    assert value() == 'end', 'Checked-hash cache must detect same-size/time change'
    link = folder / '__pycache__/unsafe.pyc'
    link.symlink_to(source)
    try:
        refresh.refresh(folder)
    except ValueError:
        pass
    else:
        raise AssertionError('Symlink cache accepted')
    assert source.read_text() == 'VALUE = "end"\n'
print('PACKAGE_BYTECODE_SAME_SIZE_TIME_HASH_AND_SYMLINK_PASS')
