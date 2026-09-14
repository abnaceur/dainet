#!/usr/bin/python3 -I
"""One confirmed installation request under a distinct Polkit authorization."""
import json
import os
from pathlib import Path
import select
import sys
import time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from bridge import execute, MAX_FRAME

if os.geteuid()!=0 or len(sys.argv)!=1:raise SystemExit('Use the app runtime installation authorization flow.')
data=bytearray();deadline=time.monotonic()+5
while b'\n' not in data:
    if not select.select([sys.stdin],[],[],max(0,deadline-time.monotonic()))[0]:raise SystemExit('Setup request timed out')
    part=os.read(sys.stdin.fileno(),4096)
    if not part:raise SystemExit('Setup request disconnected')
    data.extend(part)
    if len(data)>MAX_FRAME:raise SystemExit('Setup request too large')
line,_,rest=data.partition(b'\n')
if rest:raise SystemExit('Only one setup request is accepted')
request=json.loads(line)
if type(request) is not dict or request.get('operation')!='runtime-install':raise SystemExit('Only runtime installation is permitted')
sys.stdout.write(json.dumps(execute(request))+'\n');sys.stdout.flush()
