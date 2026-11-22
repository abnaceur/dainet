#!/usr/bin/env python3
"""Focused helper boundary; does not claim installed GPU execution."""
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'desktop'))
from bridge import command

def call(op,args):return command({'version':1,'id':7,'operation':op,'arguments':args})
edit={'version':1,'expected_revision':'11'*32,'selected':{'index':0,'uuid':'GPU-00000000-1111-2222-3333-444444444444','total_vram_bytes':4*1024**3}}
call('gpu-preview',{'edit':edit});call('gpu-apply',{'edit':dict(edit,accept_restart=True)})
call('gpu-apply',{'edit':dict(edit,selected=None,accept_restart=True)})
setup={'profile':'cuda','expected_lock_sha256':'22'*32,'expected_catalog_sha256':'33'*32,'expected_revision':'11'*32,'accept_install':True}
call('runtime-install',setup);call('runtime-plan',{'profile':'cuda'})
bad=[('gpu-apply',{'edit':edit}),('gpu-preview',{'edit':dict(edit,path='/tmp/other')}),('runtime-install',{k:v for k,v in setup.items() if k!='expected_revision'}),('runtime-install',dict(setup,accept_install=False)),('runtime-plan',{'profile':'arbitrary'}),('runtime-install',dict(setup,driver=True))]
for key,value in [('index',True),('uuid','/dev/nvidia0'),('total_vram_bytes',True),('total_vram_bytes',1)]:bad.append(('gpu-preview',{'edit':dict(edit,selected=dict(edit['selected'],**{key:value}))}))
for op,args in bad:
    try:call(op,args)
    except ValueError:pass
    else:raise AssertionError((op,args))
print('DESKTOP_GPU_UUID_FULL_DEVICE_AND_SEPARATE_RUNTIME_CONFIRMATION_BOUNDARY_PASS')
