#!/usr/bin/python3 -I
"""Polkit-authenticated system-node bridge. Installed root-owned; no argv overrides."""
import json
import os
from pathlib import Path
import select
import sys
import time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from bridge import execute, stream, MAX_FRAME

def main():
    if os.geteuid()!=0 or len(sys.argv)!=1:
        raise SystemExit('Use the desktop authorization flow; helper requires root and no arguments.')
    buffer=bytearray();deadline=None
    while True:
        timeout=600 if deadline is None else max(0,deadline-time.monotonic())
        if not select.select([sys.stdin],[],[],timeout)[0]:return
        block=os.read(sys.stdin.fileno(),4096)
        if not block:return
        if deadline is None:deadline=time.monotonic()+5
        buffer.extend(block)
        if len(buffer)>MAX_FRAME:return
        while b'\n' in buffer:
            raw,_,rest=buffer.partition(b'\n');buffer=bytearray(rest)
            try:value=json.loads(raw)
            except (ValueError,UnicodeError):return
            if type(value) is dict and value.get('operation') in {'runtime-install','update-install'}:
                reply={'version':1,'id':value.get('id'),'ok':False,'error':{'code':'separate_authorization_required','message':'Installation requires its separate administrator authorization.'}}
                sys.stdout.write(json.dumps(reply)+'\n');sys.stdout.flush();continue
            if type(value) is dict and value.get('operation')=='infer':
                def disconnected():return bool(select.select([sys.stdin],[],[],0)[0])
                for reply in stream(value,cancelled=disconnected):
                    sys.stdout.write(json.dumps(reply)+'\n');sys.stdout.flush()
            else:
                reply=execute(value,cancelled=lambda:bool(select.select([sys.stdin],[],[],0)[0]))
                sys.stdout.write(json.dumps(reply)+'\n');sys.stdout.flush()
            deadline=time.monotonic()+5 if buffer else None
if __name__=='__main__':main()
