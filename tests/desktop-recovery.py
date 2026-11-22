#!/usr/bin/env python3
"""Focused helper authorization/shape checks; no public or GTK acceptance claim."""
import copy,json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'desktop'))
from bridge import command
edit={'version':1,'expected_revision':'01'*32,'target_height':123,'target_hash':'02'*32}
def call(op,args):return command({'version':1,'id':1,'operation':op,'arguments':args})
assert json.loads(call('recovery-preview',{'edit':edit})[1])==edit
approved=dict(edit,origin_height=100,origin_hash='03'*32,broker_origin_height=99,broker_origin_hash='04'*32,accept_checkpoint=True)
assert json.loads(call('recovery-apply',{'edit':approved})[1])==approved
assert call('recovery-status',{})[0]==['management','recovery-status']
assert call('recovery-discard',{'node_id':'05'*32,'broker_id':'06'*32,'accept':True})[0]==['management','recovery-discard']
bad=[('recovery-apply',{'edit':edit}),('recovery-status',{'path':'/tmp/other'}),('recovery-discard',{'node_id':'05'*32,'broker_id':'','accept':False}),('recovery-discard',{'node_id':'','broker_id':'','accept':True})]
for k,v in [('version',True),('target_height',True),('target_height',0),('target_height',2**63),('target_hash','zz'*32),('expected_revision','wrong'),('origin_hash',''),('broker_origin_hash','wrong'),('accept_checkpoint',1),('path','/tmp/override')]:
    value=copy.deepcopy(approved);value[k]=v;bad.append(('recovery-apply',{'edit':value}))
for op,args in bad:
    try:call(op,args)
    except ValueError:pass
    else:raise AssertionError((op,args))
print('DESKTOP_RECOVERY_CONFIRMED_TARGET_REVISION_ORIGIN_AND_DISCARD_BOUNDARY_PASS')
