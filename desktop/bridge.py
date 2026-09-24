"""Bounded desktop command contract; no shell, network, keys or journal access."""
import json
import os
import re
import subprocess

MAX_FRAME = 65536
MANAGEMENT = {'snapshot', 'hardware', 'pause', 'resume', 'resource-preview', 'resource-apply', 'credits', 'web-ui-url'}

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
    if op in {'runtime-plan','runtime-install'}:
        if op=='runtime-plan':
            if args:raise ValueError('runtime plan takes no arguments')
        elif set(args)!={'expected_lock_sha256','accept_install'} or type(args['expected_lock_sha256']) is not str or not re.fullmatch('[0-9a-f]{64}',args['expected_lock_sha256']) or args['accept_install'] is not True:
            raise ValueError('confirmed runtime plan required')
        return [],'',True,15
    if op in MANAGEMENT:
        if op.startswith('resource-'):
            if set(args) != {'edit'} or type(args['edit']) is not dict:raise ValueError('resource edit required')
            body = json.dumps(args['edit'])
            if len(body.encode()) > 16384:raise ValueError('edit too large')
        else:
            if args:raise ValueError('unexpected arguments')
            body = ''
        return ['management', op], body, True, 30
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

def bounded_run(args, body, timeout, output_limit=MAX_FRAME-1024):
    """Drain both pipes with memory/deadline bounds, including while sending stdin."""
    import selectors
    import time
    process=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env={'PATH':'/usr/sbin:/usr/bin:/sbin:/bin','LANG':'C.UTF-8'})
    output=bytearray();errors=bytearray();pending=memoryview(body.encode());deadline=time.monotonic()+timeout
    try:
        with selectors.DefaultSelector() as selector:
            for pipe in [process.stdin,process.stdout,process.stderr]:os.set_blocking(pipe.fileno(),False)
            selector.register(process.stdout,selectors.EVENT_READ,'output');selector.register(process.stderr,selectors.EVENT_READ,'error')
            if pending:selector.register(process.stdin,selectors.EVENT_WRITE,'input')
            else:process.stdin.close()
            while selector.get_map():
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

def execute(request, cli='/usr/bin/dainet', config='/etc/dainet/config.toml'):
    """CLI/config overrides are for the unprivileged development client only."""
    try:
        args, body, structured, timeout = command(request)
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
