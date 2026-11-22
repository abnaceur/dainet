"""Separate pinned CUDA adapter. Never changes the paid CPU executable identity."""
import importlib.util
import os
from pathlib import Path
import time

spec=importlib.util.spec_from_file_location('dainet_smollm_cpu_contract',Path(__file__).with_name('smollm.py'))
catalog=importlib.util.module_from_spec(spec);spec.loader.exec_module(catalog)
RUNTIME='smollm2-135m-instruct-cuda-v1'
MINIMUM_VRAM=2*1024**3

def execute(request,directory,wire,output):
    if (request.get(1)!=1 or request.get(15) or request.get(9)!='cuda:0' or
            request.get(6,0)<catalog.MINIMUM_RAM or not 1<=request.get(7,0)<=8 or
            not 1<=request.get(5,0)<=32):
        raise ValueError('bounded whole-model CUDA request required')
    for name,expected in catalog.ARTIFACTS.items():catalog.verify_file(directory/name,expected)
    # Fixed deterministic float32/eager profile. No caller-selected kernels,
    # precision, arbitrary configuration, cache growth or remote Python code.
    os.environ['CUBLAS_WORKSPACE_CONFIG']=':4096:8'
    import torch
    from transformers import LlamaConfig,LlamaForCausalLM
    from safetensors.torch import load_file
    from tokenizers import Tokenizer
    if torch.__version__.split('+')[0]!='2.8.0' or torch.version.cuda!='12.8' or not torch.cuda.is_available() or torch.cuda.device_count()!=1:
        raise ValueError('pinned single-device CUDA 12.8 runtime required')
    props=torch.cuda.get_device_properties(0)
    if (props.major,props.minor)<(7,5) or props.total_memory<MINIMUM_VRAM:
        raise ValueError('CUDA device capability or capacity unsupported')
    torch.set_num_threads(request[7]);torch.set_num_interop_threads(1)
    torch.backends.cuda.matmul.allow_tf32=False;torch.backends.cudnn.allow_tf32=False
    torch.use_deterministic_algorithms(True)
    torch.cuda.reset_peak_memory_stats()
    tokenizer=Tokenizer.from_file(str(directory/'tokenizer.json'))
    tokens=catalog.prompt_tokens(tokenizer,request.get(4,''),request[5],request.get(17,''))
    start=time.monotonic();config=LlamaConfig(**catalog.config_fields((directory/'config.json').read_bytes()))
    config._attn_implementation='eager';model=LlamaForCausalLM(config)
    state=load_file(str(directory/'model.safetensors'))
    if 'lm_head.weight' in state:raise ValueError('unexpected duplicate tied embedding')
    state['lm_head.weight']=state['model.embed_tokens.weight'];model.load_state_dict(state,strict=True);del state
    model.to(device='cuda:0',dtype=torch.float32);model.eval()
    prompt_count=len(tokens);generated=[];last_text=''
    with torch.inference_mode():
        for index in range(request[5]):
            logits=model(torch.tensor([tokens],dtype=torch.long,device='cuda:0'),use_cache=False).logits[0,-1]
            if not torch.isfinite(logits).all():raise ValueError('nonfinite CUDA output')
            token=int(torch.argmax(logits));tokens.append(token);generated.append(token)
            text=tokenizer.decode(generated,skip_special_tokens=True)
            if token!=config.eos_token_id and index+1<request[5]:text=text.rstrip('\ufffd')
            if not text.startswith(last_text):raise ValueError('tokenizer streaming prefix changed')
            wire.write(output,{1:1,2:request[2],3:1,4:token,5:text[len(last_text):],7:index+1,8:int((time.monotonic()-start)*1000),9:prompt_count},wire.EVENT)
            last_text=text
            if token==config.eos_token_id:break
    torch.cuda.synchronize()
    wire.write(output,{1:1,2:request[2],3:2,7:len(generated),8:int((time.monotonic()-start)*1000),9:prompt_count},wire.EVENT)
    return {'peak_allocated_bytes':torch.cuda.max_memory_allocated(),'peak_reserved_bytes':torch.cuda.max_memory_reserved(),'device':props.name,'compute_capability':[props.major,props.minor]}
