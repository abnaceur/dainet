#!/usr/bin/python3 -I
"""One confirmed update under a separate Polkit authorization."""
import json
import os
from pathlib import Path
import select
import sys
import time
sys.path.insert(0, str(Path(__file__).resolve().parent))
from bridge import execute, MAX_FRAME

if os.geteuid() != 0 or len(sys.argv) != 1:
    raise SystemExit('Use the app update authorization flow')
data = bytearray()
deadline = time.monotonic() + 5
while b'\n' not in data:
    if not select.select([sys.stdin], [], [], max(0, deadline - time.monotonic()))[0]:
        raise SystemExit('Update request timed out')
    part = os.read(sys.stdin.fileno(), 4096)
    if not part:
        raise SystemExit('Update request disconnected')
    data.extend(part)
    if len(data) > MAX_FRAME:
        raise SystemExit('Update request too large')
line, _, rest = data.partition(b'\n')
request = json.loads(line)
if rest or type(request) is not dict or request.get('operation') != 'update-install':
    raise SystemExit('Only one update installation request is permitted')
sys.stdout.write(json.dumps(execute(request)) + '\n')
sys.stdout.flush()
