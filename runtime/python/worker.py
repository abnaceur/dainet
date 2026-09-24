#!/usr/bin/env python3
"""Fixed approved adapters. Input and output are runtime-v1 Protobuf frames."""
import importlib.util,json,os,sys,time,struct
from pathlib import Path
# -I intentionally removes the working directory from sys.path.
spec=importlib.util.spec_from_file_location('dainet_wire',Path(__file__).with_name('wire.py'))
wire=importlib.util.module_from_spec(spec);spec.loader.exec_module(wire)
def config_fields(raw):
    import math
    if len(raw)>16384:raise ValueError('config bounds')
    data=json.loads(raw)
    if not isinstance(data,dict) or data.get('model_type')!='gpt2':raise ValueError('GPT2 config required')
    if any(k.startswith('_attn') or k in ('auto_map','custom_pipelines','custom_generate') for k in data):raise ValueError('executable config extension forbidden')
    if data.get('add_cross_attention',False) or data.get('is_encoder_decoder',False):raise ValueError('unsupported model mode')
    fields={}
    for key,minimum,maximum in [('vocab_size',2,65536),('n_positions',1,512),('n_embd',1,256),('n_layer',1,8),('n_head',1,8)]:
        value=data.get(key)
        if type(value) is not int or not minimum<=value<=maximum:raise ValueError('architecture bounds')
        fields[key]=value
    if fields['n_embd']%fields['n_head']:raise ValueError('attention shape')
    inner=data.get('n_inner')
    if inner is not None and (type(inner) is not int or not 1<=inner<=1024):raise ValueError('inner dimension')
    fields['n_inner']=inner
    activation=data.get('activation_function','gelu_new')
    if activation not in ('gelu_new','gelu','relu','silu'):raise ValueError('activation')
    fields['activation_function']=activation
    for key,default,low,high in [('resid_pdrop',0.1,0.,1.),('embd_pdrop',0.1,0.,1.),('attn_pdrop',0.1,0.,1.),('layer_norm_epsilon',1e-5,1e-9,0.01),('initializer_range',0.02,1e-6,1.)]:
        value=data.get(key,default)
        if type(value) not in (int,float) or not math.isfinite(value) or not low<=value<=high:raise ValueError('numeric config bounds')
        fields[key]=value
    for key,default in [('scale_attn_weights',True),('scale_attn_by_inverse_layer_idx',False),('reorder_and_upcast_attn',False),('tie_word_embeddings',True)]:
        value=data.get(key,default)
        if type(value) is not bool:raise ValueError('boolean config')
        fields[key]=value
    for key in ('bos_token_id','eos_token_id','pad_token_id'):
        value=data.get(key)
        if value is not None and (type(value) is not int or not 0<=value<fields['vocab_size']):raise ValueError('special token bounds')
        fields[key]=value
    fields['use_cache']=False
    return fields

def execute():
    import pwd
    if pwd.getpwuid(os.geteuid()).pw_name!="dainet-worker" or os.access("/var/lib/dainet/identity.key",os.R_OK):raise ValueError("runtime isolation required")
    request=wire.read(sys.stdin.buffer,wire.REQUEST)
    if request.get(1)!=1 or not 1<=request.get(5,0)<=32 or not 1<=request.get(7,0)<=256 or len(request.get(4,'').encode())+len(request.get(17,'').encode())>4096:raise ValueError('request bounds')
    job=request.get(2,'');start=time.monotonic();directory=Path('/run/dainet-job/model')
    raw=(directory/'config.json').read_bytes()
    if len(raw)>16384:raise ValueError('config bounds')
    if json.loads(raw).get('model_type')=='llama':
        adapter_spec=importlib.util.spec_from_file_location('dainet_smollm',Path(__file__).with_name('smollm.py'))
        adapter=importlib.util.module_from_spec(adapter_spec);adapter_spec.loader.exec_module(adapter)
        return adapter.execute(request,directory,wire,sys.stdout.buffer)
    import torch
    from transformers import GPT2Config,GPT2LMHeadModel
    from safetensors.torch import load_file
    from tokenizers import Tokenizer
    torch.set_num_threads(request[7]);torch.set_num_interop_threads(1)
    config=GPT2Config(**config_fields(raw))
    config._attn_implementation='eager'
    if config.model_type!='gpt2' or not 1<=config.n_layer<=8 or not 1<=config.n_embd<=256 or not 1<=config.n_head<=8 or config.n_embd%config.n_head or not 2<=config.vocab_size<=65536 or not 1<=config.n_positions<=512 or config.add_cross_attention:raise ValueError('unsupported architecture bounds')
    stage=wire.decode(request[15],{1:'int',2:'bytes',3:'bytes',4:'int'}) if request.get(15) else {}
    if stage:
        if request.get(17):raise ValueError('pipeline continuation unsupported')
        if config.n_layer!=2 or config.n_embd!=32 or config.vocab_size!=16 or config.n_positions!=128 or config.n_head!=2 or stage.get(1) not in (1,2) or request[5]!=1:raise ValueError('fixed pipeline only')
        config._attn_implementation='eager'
        from transformers.models.gpt2.modeling_gpt2 import GPT2Block
        class Part(torch.nn.Module):
            def __init__(self,index):
                super().__init__();self.block=GPT2Block(config,layer_idx=index-1)
                if index==1:
                    self.wte=torch.nn.Embedding(config.vocab_size,config.n_embd);self.wpe=torch.nn.Embedding(config.n_positions,config.n_embd)
                else:
                    self.ln=torch.nn.LayerNorm(config.n_embd,eps=config.layer_norm_epsilon);self.head=torch.nn.Linear(config.n_embd,config.vocab_size,bias=False)
        model=Part(stage[1]);model.load_state_dict(load_file(str(directory/f'stage{stage[1]}.safetensors')),strict=True);model.eval()
    else:
        model=GPT2LMHeadModel(config)
        if (directory/'model.safetensors').exists():state=load_file(str(directory/'model.safetensors'))
        else:
            state={}
            for index in (1,2):
                for key,value in load_file(str(directory/f'stage{index}.safetensors')).items():
                    name=('transformer.h.'+str(index-1)+key[5:]) if key.startswith('block.') else {'wte.weight':'transformer.wte.weight','wpe.weight':'transformer.wpe.weight','ln.weight':'transformer.ln_f.weight','ln.bias':'transformer.ln_f.bias','head.weight':'lm_head.weight'}[key]
                    state[name]=value
        model.load_state_dict(state,strict=True);model.eval()
    tokenizer=Tokenizer.from_file(str(directory/'tokenizer.json'))
    tokens=tokenizer.encode(request.get(4,'')+request.get(17,'')).ids
    if not tokens or len(tokens)+request[5]>config.n_positions or max(tokens)>=config.vocab_size:raise ValueError('context bounds')
    device=request.get(9,'cpu')
    if device not in ('cpu','cuda:0') or device!='cpu' and not torch.cuda.is_available():raise ValueError('unsupported device runtime')
    model.to(device)
    if stage:
        if device!='cpu':raise ValueError('CPU pipeline only')
        previous=stage.get(3,b'')
        if len(previous)>12 or len(previous)%4:raise ValueError('generated token bound')
        generated=list(struct.unpack('<'+'I'*(len(previous)//4),previous))
        if any(t>=config.vocab_size for t in generated):raise ValueError('token range')
        prompt_count=len(tokens) if stage[1]==1 else stage.get(4,0)
        length=prompt_count+len(generated)
        if not 1<=length<=64:raise ValueError('pipeline context bound')
        with torch.inference_mode():
            if stage[1]==1:
                if stage.get(2) or stage.get(4):raise ValueError('unexpected activation')
                ids=torch.tensor([tokens+generated],dtype=torch.long)
                x=model.wte(ids)+model.wpe(torch.arange(length).unsqueeze(0));x=model.block(x,use_cache=False)[0]
                activation=x.contiguous().numpy().astype('<f4',copy=False).tobytes()
                wire.write(sys.stdout.buffer,{1:1,2:job,3:1,7:1,9:prompt_count,11:activation},wire.EVENT)
            else:
                raw=stage.get(2,b'')
                if len(raw)!=length*32*4:raise ValueError('activation shape')
                x=torch.frombuffer(bytearray(raw),dtype=torch.float32).reshape(1,length,32)
                if not torch.isfinite(x).all():raise ValueError('activation finite')
                logits=model.head(model.ln(model.block(x,use_cache=False)[0]))[0,-1]
                token=int(torch.argmax(logits));before=tokenizer.decode(generated);after=tokenizer.decode(generated+[token])
                if not after.startswith(before):raise ValueError('stream prefix')
                wire.write(sys.stdout.buffer,{1:1,2:job,3:1,4:token,5:after[len(before):],7:1,9:prompt_count},wire.EVENT)
        wire.write(sys.stdout.buffer,{1:1,2:job,3:2,7:1,9:prompt_count},wire.EVENT)
        return
    prompt_count=len(tokens);last_text='';generated=[]
    with torch.inference_mode():
        for index in range(request[5]):
            logits=model(torch.tensor([tokens],dtype=torch.long,device=device),use_cache=False).logits[0,-1]
            token=int(torch.argmax(logits));tokens.append(token);generated.append(token)
            text=tokenizer.decode(generated)
            if not text.startswith(last_text):raise ValueError('tokenizer streaming prefix changed')
            delta=text[len(last_text):];last_text=text
            wire.write(sys.stdout.buffer,{1:1,2:job,3:1,4:token,5:delta,7:index+1,8:int((time.monotonic()-start)*1000),9:prompt_count},wire.EVENT)
    wire.write(sys.stdout.buffer,{1:1,2:job,3:2,7:len(generated),8:int((time.monotonic()-start)*1000),9:prompt_count},wire.EVENT)
if __name__=='__main__':
    try:execute()
    except Exception:
        wire.write(sys.stdout.buffer,{1:1,3:3,6:'runtime_failed'},wire.EVENT)
        sys.exit(1)
