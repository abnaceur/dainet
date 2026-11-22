"""Bounded desktop command contract; no shell, network, keys or journal access."""
import json
import os
import re
import subprocess

MAX_FRAME = 65536
MANAGEMENT = {'snapshot', 'hardware', 'pause', 'resume', 'resource-preview', 'resource-apply', 'credits', 'web-ui-url', 'public-requests', 'public-model-preview', 'public-model-catalog'}

def command(request):
    if type(request) is not dict or set(request) != {'version', 'id', 'operation', 'arguments'}:
        raise ValueError('invalid request fields')
    if type(request['version']) is not int or request['version'] != 1:
        raise ValueError('unsupported version')
    if type(request['id']) is not int or not 0 <= request['id'] < 2**31:
        raise ValueError('invalid request ID')
    op, args = request['operation'], request['arguments']
    if type(op) is not str or type(args) is not dict:
        raise ValueError('invalid operation')
    if op in {'update-plan','update-install','update-status'}:
        from updates import validate_arguments
        validate_arguments(op,args)
        return [],'',True,90
    if op in {'runtime-plan','runtime-install'}:
        profile=args.get('profile','cpu')
        if profile not in ('cpu','cuda'):raise ValueError('unsupported runtime profile')
        if op=='runtime-plan':
            if set(args)-{'profile'}:raise ValueError('runtime plan accepts only a profile')
        else:
            if not {'expected_lock_sha256','accept_install'}<=set(args) or set(args)-{'profile','expected_lock_sha256','expected_catalog_sha256','expected_revision','accept_install'} or args['accept_install'] is not True:raise ValueError('confirmed runtime plan required')
            for key in ('expected_lock_sha256','expected_catalog_sha256','expected_revision'):
                if key in args and (type(args[key]) is not str or not re.fullmatch('[0-9a-f]{64}',args[key])):raise ValueError('invalid runtime plan identity')
            if profile=='cuda' and not {'expected_catalog_sha256','expected_revision'}<=set(args):raise ValueError('confirmed CUDA catalog and resource revision required')
        return [],'',True,15
    if op == 'public-model-select':
        if set(args)!={'assignment'} or type(args['assignment']) is not str or not re.fullmatch('[0-9a-f]{64}',args['assignment']):raise ValueError('Invalid current assignment selection')
        return ['management',op],json.dumps(args),True,30
    if op in MANAGEMENT:
        if op.startswith('resource-'):
            if set(args) != {'edit'} or type(args['edit']) is not dict:raise ValueError('resource edit required')
            body = json.dumps(args['edit'])
            if len(body.encode()) > 16384:raise ValueError('edit too large')
        else:
            if args:raise ValueError('unexpected arguments')
            body = ''
        return ['management', op], body, True, 30
    if op in {'gpu-preview','gpu-apply'}:
        if set(args)!={'edit'} or type(args['edit']) is not dict:raise ValueError('GPU edit required')
        edit=args['edit']
        if not {'version','expected_revision','selected'}<=set(edit) or set(edit)-{'version','expected_revision','selected','accept_restart'}:raise ValueError('invalid GPU fields')
        if type(edit['version']) is not int or edit['version']!=1 or type(edit['expected_revision']) is not str or not re.fullmatch('[0-9a-f]{64}',edit['expected_revision']):raise ValueError('invalid GPU revision')
        selected=edit['selected']
        if selected is not None:
            if type(selected) is not dict or set(selected)!={'index','uuid','total_vram_bytes'} or type(selected['index']) is not int or not 0<=selected['index']<=31 or type(selected['total_vram_bytes']) is not int or not 2*1024**3<=selected['total_vram_bytes']<=2**63-1 or type(selected['uuid']) is not str or not re.fullmatch('GPU-[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}',selected['uuid']):raise ValueError('invalid GPU identity/whole-device capacity')
        if 'accept_restart' in edit and type(edit['accept_restart']) is not bool:raise ValueError('invalid GPU confirmation')
        if op=='gpu-apply' and edit.get('accept_restart') is not True:raise ValueError('GPU allocation confirmation required')
        return ['management',op],json.dumps(edit),True,30
    if op=='recovery-status':
        if args:raise ValueError('recovery status takes no arguments')
        return ['management',op],'',True,60
    if op in {'recovery-preview','recovery-apply'}:
        if set(args)!={'edit'} or type(args['edit']) is not dict:raise ValueError('recovery edit required')
        edit=args['edit'];required={'version','expected_revision','target_height','target_hash'}
        optional={'origin_height','origin_hash','broker_origin_height','broker_origin_hash','accept_checkpoint'}
        if not required<=set(edit) or set(edit)-required-optional:raise ValueError('invalid recovery fields')
        if type(edit['version']) is not int or edit['version']!=1:raise ValueError('recovery version')
        for key in ('target_hash','expected_revision'):
            if type(edit[key]) is not str or not re.fullmatch('[0-9a-f]{64}',edit[key]):raise ValueError('invalid recovery hash/revision')
        if type(edit['target_height']) is not int or not 1<=edit['target_height']<=2**63-1:raise ValueError('invalid recovery height')
        for prefix in ('origin','broker_origin'):
            height=edit.get(prefix+'_height',0);digest=edit.get(prefix+'_hash','')
            if type(height) is not int or not 0<=height<=2**63-1 or type(digest) is not str or ((height==0 and digest!='') or (height>0 and not re.fullmatch('[0-9a-f]{64}',digest))):raise ValueError('invalid recovery origin')
        if 'accept_checkpoint' in edit and type(edit['accept_checkpoint']) is not bool:raise ValueError('invalid recovery confirmation')
        if op=='recovery-apply' and (edit.get('accept_checkpoint') is not True or edit.get('origin_height',0)==0):raise ValueError('explicit checkpoint confirmation required')
        return ['management',op],json.dumps(edit),True,60
    if op=='recovery-discard':
        if set(args)!={'node_id','broker_id','accept'} or args['accept'] is not True:raise ValueError('recovery discard confirmation required')
        for key in ('node_id','broker_id'):
            if type(args[key]) is not str or (args[key] and not re.fullmatch('[0-9a-f]{64}',args[key])):raise ValueError('invalid recovery ID')
        if not args['node_id'] and not args['broker_id']:raise ValueError('no pending recovery selected')
        return ['management',op],json.dumps(args),True,60
    if op in {'network-join-preview','network-join-apply'}:
        if set(args)!={'edit'} or type(args['edit']) is not dict:raise ValueError('network join edit required')
        body=json.dumps(args['edit'])
        if len(body.encode())>32768:raise ValueError('network join edit too large')
        return ['management',op],body,True,30
    if op in {'storage-sharing-preview','storage-sharing-apply','public-cache-preview','public-cache-apply'}:
        if set(args)!={'edit'} or type(args['edit']) is not dict:raise ValueError('storage edit required')
        body=json.dumps(args['edit'])
        if len(body.encode())>4096:raise ValueError('storage edit too large')
        return ['management',op],body,True,30
    if op in {'sharing-preview','sharing-apply','public-pricing-preview','public-pricing-apply','public-transfer-pricing-preview','public-transfer-pricing-apply','public-custody-pricing-preview','public-custody-pricing-apply','public-validation-pricing-preview','public-validation-pricing-apply','public-pipeline-pricing-preview','public-pipeline-pricing-apply','public-validation-consent-preview','public-validation-consent-apply'}:
        if set(args)!={'edit'} or type(args['edit']) is not dict:raise ValueError('contribution edit required')
        body=json.dumps(args['edit'])
        if len(body.encode())>2048:raise ValueError('contribution edit too large')
        return ['management',op],body,True,30
    if op == 'public-transfer-quote':
        if not {'root','budget'}<=set(args) or set(args)-{'root','budget','chunks','provider'}:raise ValueError('invalid transfer quote fields')
        if type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',args['root']):raise ValueError('invalid transfer model')
        if type(args['budget']) is not int or not 1<=args['budget']<=1000000000:raise ValueError('invalid transfer budget')
        if 'chunks' in args and (type(args['chunks']) is not list or not 1<=len(args['chunks'])<=16 or any(type(v) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',v) for v in args['chunks'])):raise ValueError('invalid transfer chunks')
        if 'provider' in args and (type(args['provider']) is not str or not re.fullmatch(r'ed25519:[0-9a-f]{64}',args['provider'])):raise ValueError('invalid transfer provider')
        return ['management',op],json.dumps(args,separators=(',',':')),True,50
    if op.startswith('public-pipeline-'):
        if op=='public-pipeline-list':
            if args:raise ValueError('Pipeline list takes no arguments')
        elif op in {'public-pipeline-status','public-pipeline-stop'}:
            if set(args)!=({'id','accept'} if op.endswith('-stop') else {'id'}) or type(args['id']) is not str or not re.fullmatch('[0-9a-f]{64}',args['id']):raise ValueError('Invalid pipeline identity')
            if op.endswith('-stop') and args['accept'] is not True:raise ValueError('Explicit pipeline stop required')
        elif op=='public-pipeline-approve':
            if set(args)!={'id','parent_hex','maximum_debit','accept'} or args['accept'] is not True:raise ValueError('Exact pipeline approval required')
            if type(args['id']) is not str or not re.fullmatch('[0-9a-f]{64}',args['id']):raise ValueError('Invalid pipeline identity')
            if type(args['parent_hex']) is not str or not re.fullmatch('[0-9a-f]{2,12288}',args['parent_hex']) or len(args['parent_hex'])%2:raise ValueError('Invalid pipeline terms')
            if type(args['maximum_debit']) is not int or not 1<=args['maximum_debit']<=1000000000:raise ValueError('Invalid pipeline budget')
        elif op=='public-pipeline-preview':
            required={'root','prompt','max_tokens','maximum_debit','stage_debit','hybrid'}
            if not required<=set(args) or set(args)-required-{'providers'}:raise ValueError('Invalid pipeline fields')
            if type(args['root']) is not str or not re.fullmatch('blake3:[0-9a-f]{64}',args['root']):raise ValueError('Invalid pipeline model')
            if type(args['prompt']) is not str or not 1<=len(args['prompt'].encode())<=4096 or type(args['hybrid']) is not bool:raise ValueError('Invalid pipeline prompt or mode')
            for key,limit in [('max_tokens',4),('maximum_debit',1000000000),('stage_debit',1000000000)]:
                if type(args[key]) is not int or not 1<=args[key]<=limit:raise ValueError('Invalid pipeline limit')
            if 'providers' in args and (type(args['providers']) is not list or len(args['providers'])>2 or any(type(v) is not str or not re.fullmatch('ed25519:[0-9a-f]{64}',v) for v in args['providers'])):raise ValueError('Invalid pipeline route')
        else:raise ValueError('Unknown pipeline operation')
        body=json.dumps(args,separators=(',',':'))
        if len(body.encode())>16384:raise ValueError('Pipeline request too large')
        return ['management',op],body,True,50
    if op.startswith('public-replica-'):
        if op=='public-replica-list':
            if args:raise ValueError('Replica list takes no arguments')
        elif op in {'public-replica-status','public-replica-stop'}:
            if set(args)!=({'id','accept'} if op.endswith('-stop') else {'id'}) or type(args['id']) is not str or not re.fullmatch('[0-9a-f]{64}',args['id']):raise ValueError('Invalid replica policy identity')
            if op.endswith('-stop') and args['accept'] is not True:raise ValueError('Confirmed stop required')
        elif op=='public-replica-approve':
            if set(args)!={'id','policy','accept'} or args['accept'] is not True or type(args['policy']) is not dict or type(args['id']) is not str or not re.fullmatch('[0-9a-f]{64}',args['id']):raise ValueError('Exact replica approval required')
        elif op=='public-replica-preview':
            required={'root','slots','maximum_attempts','maximum_debit','attempt_debit','lease_seconds','response_seconds','duration_seconds'}
            if not required<=set(args) or set(args)-required-{'chunks','providers'}:raise ValueError('Invalid replica fields')
            if type(args['root']) is not str or not re.fullmatch('blake3:[0-9a-f]{64}',args['root']):raise ValueError('Invalid replica model')
            for key,limit in [('slots',4),('maximum_attempts',32),('maximum_debit',1000000000),('attempt_debit',1000000000),('lease_seconds',300),('response_seconds',60),('duration_seconds',604800)]:
                if type(args[key]) is not int or not 1<=args[key]<=limit:raise ValueError('Invalid replica limit')
            for key,limit,pattern in [('chunks',16,'blake3:[0-9a-f]{64}'),('providers',8,'[0-9a-f]{64}')]:
                if key in args and (type(args[key]) is not list or len(args[key])>limit or any(type(v) is not str or not re.fullmatch(pattern,v) for v in args[key])):raise ValueError('Invalid replica selection')
        else:raise ValueError('Unknown replica operation')
        body=json.dumps(args)
        if len(body.encode())>8192:raise ValueError('Replica request too large')
        return ['management',op],body,True,50
    if op == 'public-validation-quote':
        if not {'root','budget'}<=set(args) or set(args)-{'root','budget','provider','proposal_hex'}:raise ValueError('invalid validation quote fields')
        if type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',args['root']):raise ValueError('invalid validation model')
        if type(args['budget']) is not int or not 1<=args['budget']<=1000000000:raise ValueError('invalid validation budget')
        if 'provider' in args and (type(args['provider']) is not str or not re.fullmatch(r'ed25519:[0-9a-f]{64}',args['provider'])):raise ValueError('invalid validation provider')
        if 'proposal_hex' in args and (type(args['proposal_hex']) is not str or not re.fullmatch(r'[0-9a-f]{2,4096}',args['proposal_hex']) or len(args['proposal_hex'])%2):raise ValueError('invalid validation proposal')
        return ['management',op],json.dumps(args,separators=(',',':')),True,50
    if op == 'public-custody-quote':
        if not {'root','budget','lease_seconds','response_seconds'}<=set(args) or set(args)-{'root','budget','chunks','provider','lease_seconds','response_seconds'}:raise ValueError('invalid custody quote fields')
        if type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',args['root']):raise ValueError('invalid custody model')
        if type(args['budget']) is not int or not 1<=args['budget']<=1000000000:raise ValueError('invalid custody budget')
        if 'chunks' in args and (type(args['chunks']) is not list or not 1<=len(args['chunks'])<=16 or any(type(v) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',v) for v in args['chunks'])):raise ValueError('invalid custody chunks')
        if 'provider' in args and (type(args['provider']) is not str or not re.fullmatch(r'ed25519:[0-9a-f]{64}',args['provider'])):raise ValueError('invalid custody provider')
        if type(args['lease_seconds']) is not int or not 30<=args['lease_seconds']<=300 or type(args['response_seconds']) is not int or not 15<=args['response_seconds']<=60 or args['lease_seconds']<2*args['response_seconds']:raise ValueError('invalid sampled storage duration or response bound')
        return ['management',op],json.dumps(args,separators=(',',':')),True,50
    if op == 'public-transfer-submit':
        if set(args)!={'plan_hex','intent','maximum_debit','accept'} or args['accept'] is not True:raise ValueError('explicit transfer approval required')
        if type(args['intent']) is not str or not re.fullmatch('[0-9a-f]{64}',args['intent']):raise ValueError('invalid transfer intent')
        if type(args['plan_hex']) is not str or not re.fullmatch('[0-9a-f]{2,49152}',args['plan_hex']) or len(args['plan_hex'])%2:raise ValueError('invalid transfer quote bundle')
        if type(args['maximum_debit']) is not int or not 1<=args['maximum_debit']<=1000000000:raise ValueError('invalid transfer maximum debit')
        return ['management',op],json.dumps(args),True,50
    if op == 'public-custody-submit':
        if set(args)!={'plan_hex','intent','maximum_debit','accept'} or args['accept'] is not True:raise ValueError('explicit custody approval required')
        if type(args['intent']) is not str or not re.fullmatch('[0-9a-f]{64}',args['intent']):raise ValueError('invalid custody intent')
        if type(args['plan_hex']) is not str or not re.fullmatch('[0-9a-f]{2,49152}',args['plan_hex']) or len(args['plan_hex'])%2:raise ValueError('invalid custody quote bundle')
        if type(args['maximum_debit']) is not int or not 1<=args['maximum_debit']<=1000000000:raise ValueError('invalid custody maximum debit')
        return ['management',op],json.dumps(args),True,50
    if op == 'public-validation-submit':
        if set(args)!={'plan_hex','intent','maximum_debit','accept'} or args['accept'] is not True:raise ValueError('explicit validation approval required')
        if type(args['intent']) is not str or not re.fullmatch('[0-9a-f]{64}',args['intent']):raise ValueError('invalid validation intent')
        if type(args['plan_hex']) is not str or not re.fullmatch('[0-9a-f]{2,49152}',args['plan_hex']) or len(args['plan_hex'])%2:raise ValueError('invalid validation quote bundle')
        if type(args['maximum_debit']) is not int or not 1<=args['maximum_debit']<=1000000000:raise ValueError('invalid validation maximum debit')
        return ['management',op],json.dumps(args),True,50
    if op == 'public-quote':
        if not {'root','prompt','max_tokens','budget'}<=set(args) or set(args)-{'root','prompt','max_tokens','budget','provider','mode'}:raise ValueError('invalid public quote fields')
        if type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',args['root']):raise ValueError('invalid model root')
        if type(args['prompt']) is not str or not 1<=len(args['prompt'].encode())<=4096:raise ValueError('public prompt must contain 1–4096 bytes')
        if type(args['max_tokens']) is not int or not 1<=args['max_tokens']<=32:raise ValueError('invalid public output limit')
        if type(args['budget']) is not int or not 0<=args['budget']<=1000000000:raise ValueError('invalid public budget')
        if 'mode' in args and args['mode'] not in ('auto','community'):raise ValueError('invalid public execution mode')
        if 'provider' in args and (type(args['provider']) is not str or not re.fullmatch(r'ed25519:[0-9a-f]{64}',args['provider'])):raise ValueError('invalid public provider')
        return ['management',op],json.dumps(args,ensure_ascii=False,separators=(',',':')),True,50
    if op=='public-request-status':
        if set(args)!={'intent'} or type(args['intent']) is not str or not re.fullmatch('[0-9a-f]{64}',args['intent']):raise ValueError('invalid public intent')
        return ['management',op],json.dumps(args),True,30
    if op in {'public-quote-submit','public-cancel'}:
        expected={'plan_hex','intent','maximum_debit','accept','prompt'} if op=='public-quote-submit' else {'intent','accept'}
        if set(args)!=expected or args['accept'] is not True or type(args['intent']) is not str or not re.fullmatch('[0-9a-f]{64}',args['intent']):raise ValueError('explicit public intent confirmation required')
        if op=='public-quote-submit':
            if type(args['prompt']) is not str or not 1<=len(args['prompt'].encode())<=4096:raise ValueError('invalid approved prompt')
            if type(args['plan_hex']) is not str or not re.fullmatch('[0-9a-f]{2,49152}',args['plan_hex']) or len(args['plan_hex'])%2:raise ValueError('invalid signed quote bundle')
            if type(args['maximum_debit']) is not int or not 1<=args['maximum_debit']<=1000000000:raise ValueError('invalid maximum debit')
        body=json.dumps(args)
        if len(body.encode())>55000:raise ValueError('approved public request too large')
        return ['management',op],body,True,50
    if op in {'public-funding-preview','public-funding-submit'}:
        expected={'funding_hex'} if op.endswith('preview') else {'funding_hex','intent','maximum_debit','accept'}
        if set(args)!=expected or type(args.get('funding_hex')) is not str or not re.fullmatch(r'[0-9a-f]{2,32768}',args['funding_hex']):raise ValueError('invalid public funding payload')
        if op.endswith('submit'):
            if type(args['intent']) is not str or not re.fullmatch(r'[0-9a-f]{64}',args['intent']):raise ValueError('invalid confirmed funding intent')
            if type(args['maximum_debit']) is not int or type(args['maximum_debit']) is bool or not 1<=args['maximum_debit']<=2**63-1:raise ValueError('invalid confirmed funding limit')
            if args['accept'] is not True:raise ValueError('funding confirmation required')
        body=json.dumps(args,separators=(',',':'))
        if len(body.encode())>40000:raise ValueError('funding request too large')
        return ['management',op],body,True,30
    if op == 'infer':
        if set(args) != {'root','prompt','mode','max_tokens','budget'}:raise ValueError('invalid inference fields')
        if type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',args['root']):raise ValueError('invalid model root')
        if type(args['prompt']) is not str or not 1<=len(args['prompt'].encode())<=8192:raise ValueError('prompt must contain 1–8192 bytes')
        if args['mode'] not in ['local','community','auto']:raise ValueError('unsupported execution mode')
        if type(args['max_tokens']) is not int or not 1<=args['max_tokens']<=32:raise ValueError('output limit must be 1–32 tokens')
        if type(args['budget']) is not int or not 0<=args['budget']<=1000000000:raise ValueError('invalid budget')
        return ['job','submit',args['root'],args['prompt'],'--mode',args['mode'],'--max-tokens',str(args['max_tokens']),'--budget',str(args['budget'])], '', False, 610
    if op in {'models', 'jobs', 'reputation'}:
        if args:raise ValueError('unexpected arguments')
        return {'models':['model','list'], 'jobs':['job','history'], 'reputation':['reputation','show']}[op], '', True, 15
    if op == 'public-model-download':
        if set(args) != {'root','assignment','profile_fingerprint','maximum_bytes','providers','accept'} or args['accept'] is not True:
            raise ValueError('Confirmed public model download required')
        if type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}',args['root']):raise ValueError('invalid model root')
        for field in ('assignment','profile_fingerprint'):
            if type(args[field]) is not str or not re.fullmatch('[0-9a-f]{64}',args[field]):raise ValueError('invalid model trust binding')
        if type(args['maximum_bytes']) is not int or not 1<=args['maximum_bytes']<=2**63-1:raise ValueError('invalid model size')
        peers=args['providers']
        if type(peers) is not list or not 1<=len(peers)<=8 or any(type(peer) is not str or not re.fullmatch(r'[1-9A-HJ-NP-Za-km-z]{32,100}',peer) for peer in peers) or len(set(peers))!=len(peers):raise ValueError('invalid reviewed model peers')
        return [],'',True,720
    if op in {'model-pin', 'model-unpin', 'model-health', 'model-inspect'}:
        if set(args) != {'root'} or type(args['root']) is not str or not re.fullmatch(r'blake3:[0-9a-f]{64}', args['root']):raise ValueError('invalid model root')
        return ['model', op.split('-')[1], args['root']], '', op in {'model-health','model-inspect'}, 15
    if op in {'peer-ban', 'peer-unban'}:
        if set(args) != {'peer'} or type(args['peer']) is not str or not re.fullmatch(r'[1-9A-HJ-NP-Za-km-z]{32,100}', args['peer']):raise ValueError('invalid peer ID')
        return ['peer', op.split('-')[1], args['peer']], '', False, 15
    if op in {'job-cancel', 'job-status'}:
        if set(args) != {'job'} or type(args['job']) is not str or not re.fullmatch(r'[0-9a-f]{32,64}', args['job']):raise ValueError('invalid job ID')
        return ['job',op.split('-')[1],args['job']], '', True, 15
    raise ValueError('unsupported desktop operation')

def bounded_run(args, body, timeout, output_limit=MAX_FRAME-1024, cancelled=lambda:False):
    """Drain both pipes with memory/deadline bounds, including while sending stdin."""
    import selectors
    import time
    if cancelled():raise ValueError('Operation cancelled; verified and partial files are retained')
    process=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env={'PATH':'/usr/sbin:/usr/bin:/sbin:/bin','LANG':'C.UTF-8'})
    output=bytearray();errors=bytearray();pending=memoryview(body.encode());deadline=time.monotonic()+timeout
    try:
        with selectors.DefaultSelector() as selector:
            for pipe in [process.stdin,process.stdout,process.stderr]:os.set_blocking(pipe.fileno(),False)
            selector.register(process.stdout,selectors.EVENT_READ,'output');selector.register(process.stderr,selectors.EVENT_READ,'error')
            if pending:selector.register(process.stdin,selectors.EVENT_WRITE,'input')
            else:process.stdin.close()
            while selector.get_map():
                if cancelled():raise ValueError('Operation cancelled; verified and partial files are retained')
                if time.monotonic()>=deadline:raise ValueError('Node operation timed out')
                for key,_ in selector.select(min(.1,max(0,deadline-time.monotonic()))):
                    if key.data=='input':
                        try:pending=pending[os.write(key.fileobj.fileno(),pending[:4096]):]
                        except BrokenPipeError:pending=memoryview(b'')
                        if not pending:selector.unregister(key.fileobj);key.fileobj.close()
                    else:
                        chunk=os.read(key.fileobj.fileno(),4096)
                        if not chunk:selector.unregister(key.fileobj);continue
                        buffer,limit=(output,output_limit) if key.data=='output' else (errors,4096)
                        if len(buffer)+len(chunk)>limit:raise ValueError('Node response exceeded its size limit')
                        buffer.extend(chunk)
        return subprocess.CompletedProcess(args,process.wait(timeout=max(.01,deadline-time.monotonic())),output.decode(),errors.decode(errors='replace'))
    finally:
        if process.poll() is None:
            process.terminate()
            try:process.wait(timeout=2)
            except subprocess.TimeoutExpired:process.kill();process.wait()
        for pipe in [process.stdin,process.stdout,process.stderr]:pipe.close()

def execute(request, cli='/usr/bin/dainet', config='/etc/dainet/config.toml', cancelled=lambda:False):
    """CLI/config overrides are for the unprivileged development client only."""
    try:
        args, body, structured, timeout = command(request)
        if request['operation'] in {'update-plan','update-install','update-status'}:
            if cli!='/usr/bin/dainet' or config!='/etc/dainet/config.toml':raise ValueError('Updates are available for the installed system node only')
            from updates import execute as update_execute
            return {'version':1,'id':request['id'],'ok':True,'result':update_execute(request['operation'],request['arguments'])}
        if request['operation']=='public-model-download':
            from public_models import download
            return {'version':1,'id':request['id'],'ok':True,'result':download(request['arguments'],cli,config,cancelled)}
        if request['operation'] in {'runtime-plan','runtime-install'}:
            if cli!='/usr/bin/dainet' or config!='/etc/dainet/config.toml':raise ValueError('Runtime setup is available for the installed system node only')
            from runtime_setup import execute as runtime_execute
            return {'version':1,'id':request['id'],'ok':True,'result':runtime_execute(request['operation'],request['arguments'])}
        result = bounded_run([cli,'--config',config,*args],body,timeout,8*1024*1024 if request['operation']=='model-inspect' else MAX_FRAME-1024)
        if args[0]=='management':
            value=json.loads(result.stdout)
            return dict(value,id=request['id'])
        if result.returncode:raise ValueError((result.stderr or 'Node operation failed')[-1024:])
        value=json.loads(result.stdout) if structured else result.stdout.strip()
        if request['operation']=='model-inspect':
            # The CLI verifies the signed manifest. Keep large chunk tables out
            # of the GUI protocol, which has its own smaller frame bound.
            value={key:value[key] for key in ['name','model_version','license','architecture','total_size','minimum_ram','minimum_vram','runtime','runtime_version','strategies','remote_code','weight_format','tested_compatibility']}
            value['root']=request['arguments']['root']
        reply={'version':1,'id':request['id'],'ok':True,'result':value}
        if len(json.dumps(reply).encode())>MAX_FRAME:raise ValueError('response too large')
        return reply
    except (ValueError,OSError,subprocess.TimeoutExpired) as error:
        return {'version':1,'id':request.get('id') if type(request) is dict and type(request.get('id')) is int else None,'ok':False,'error':{'code':'desktop_request_failed','message':str(error)[:1024]}}

def stream(request, cli='/usr/bin/dainet', config='/etc/dainet/config.toml', cancelled=lambda:False):
    import codecs
    import selectors
    import time
    process=None
    def event(kind,**values):return {'version':1,'id':request['id'],'event':kind,**values}
    try:
        args,_,_,timeout=command(request)
        if request['operation']!='infer':raise ValueError('stream operation required')
        process=subprocess.Popen([cli,'--config',config,*args],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env={'PATH':'/usr/sbin:/usr/bin:/sbin:/bin','LANG':'C.UTF-8'})
        yield event('started')
        start=last=time.monotonic();total=0;errors=bytearray();decoder=codecs.getincrementaldecoder('utf-8')('strict')
        with selectors.DefaultSelector() as selector:
            selector.register(process.stdout,selectors.EVENT_READ,'text');selector.register(process.stderr,selectors.EVENT_READ,'error')
            while selector.get_map():
                if cancelled():raise ValueError('Request cancelled')
                if time.monotonic()-start>timeout:raise ValueError('Inference deadline exceeded')
                for key,_ in selector.select(.2):
                    chunk=os.read(key.fileobj.fileno(),1024)
                    if not chunk:selector.unregister(key.fileobj);continue
                    if key.data=='error':errors.extend(chunk[:max(0,4096-len(errors))])
                    else:
                        total+=len(chunk)
                        if total>65536:raise ValueError('Inference output bound exceeded')
                        text=decoder.decode(chunk)
                        if text:yield event('text',text=text)
                if time.monotonic()-last>=2:
                    last=time.monotonic();yield event('progress',elapsed_seconds=int(last-start))
        remaining=decoder.decode(b'',final=True)
        if remaining:yield event('text',text=remaining)
        if process.wait(timeout=5):raise ValueError(errors.decode(errors='replace')[-1024:] or 'Inference failed')
        yield event('completed')
    except (ValueError,OSError,subprocess.TimeoutExpired) as error:
        yield {'version':1,'id':request.get('id') if type(request) is dict else None,'event':'failed','message':str(error)[:1024]}
    finally:
        if process and process.poll() is None:
            process.terminate()
            try:process.wait(timeout=3)
            except subprocess.TimeoutExpired:process.kill();process.wait()
