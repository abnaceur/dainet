#!/usr/bin/python3 -I
"""A single catalog installation under its own Polkit authorization."""
import json
import os
from pathlib import Path
import select
import sys
import time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from catalog import install

if os.geteuid()!=0 or len(sys.argv)!=1:raise SystemExit('Use the app model installation authorization flow.')
data=bytearray();deadline=time.monotonic()+5
while b'\n' not in data:
    if not select.select([sys.stdin],[],[],max(0,deadline-time.monotonic()))[0]:raise SystemExit('Model request timed out')
    block=os.read(sys.stdin.fileno(),4096)
    if not block:raise SystemExit('Model request disconnected')
    data.extend(block)
    if len(data)>4096:raise SystemExit('Model request too large')
line,_,rest=data.partition(b'\n')
if rest:raise SystemExit('Only one model request is permitted')
request=json.loads(line)
if type(request) is not dict or set(request)!={'version','id','operation','arguments'} or type(request['version']) is not int or request['version']!=1 or type(request['id']) is not int or not 0<=request['id']<2**31 or request['operation']!='catalog-install' or type(request['arguments']) is not dict:
    raise SystemExit('Invalid catalog operation')
try:
    reply={'version':1,'id':request['id'],'ok':True,'result':install(request['arguments'])}
except (ValueError,OSError,KeyError) as error:
    reply={'version':1,'id':request['id'],'ok':False,'error':{'code':'catalog_install_failed','message':str(error)[:1024]}}
sys.stdout.write(json.dumps(reply)+'\n');sys.stdout.flush()
