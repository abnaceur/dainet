#!/usr/bin/env python3
"""Actual CUDA adapter/reference, repeatability and process-cancellation check.

Run with the separate pinned CUDA environment. This is direct hardware evidence,
not an installed broker, cgroup isolation or paid-public-work acceptance check.
"""
import importlib.util
import io
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import time

ROOT=Path(__file__).resolve().parent.parent
directory=Path(sys.argv[1]).resolve()
modules={}
for name in ('smollm_cuda','wire'):
    spec=importlib.util.spec_from_file_location(name,ROOT/'runtime/python'/(name+'.py'))
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);modules[name]=module
adapter,wire=modules['smollm_cuda'],modules['wire']
prompt='What is the capital of France?'
request={1:1,2:'a'*32,4:prompt,5:32,6:adapter.catalog.MINIMUM_RAM,7:2,9:'cuda:0'}
if len(sys.argv)>2:
    if sys.argv[2]=='--stream-child':
        request[4]='Write a long list of facts about the planets in our solar system.'
        adapter.execute(request,directory,wire,sys.stdout.buffer)
    else:
        output=io.BytesIO();stats=adapter.execute(request,directory,wire,output)
        output.seek(0);events=[]
        while output.tell()<len(output.getvalue()):events.append(wire.read(output,wire.EVENT))
        assert events[-1][3]==2 and all(event[3]==1 for event in events[:-1])
        limits={name:(Path('/sys/fs/cgroup')/name).read_text().strip() for name in ('memory.max','memory.peak','memory.swap.max','cpu.max','pids.max') if (Path('/sys/fs/cgroup')/name).is_file()}
        print(json.dumps({'tokens':[event.get(4,0) for event in events[:-1]],'text':''.join(event.get(5,'') for event in events),'input_tokens':events[-1][9],'elapsed_ms':events[-1][8],'observed_cgroup':limits,**stats}),flush=True)
    raise SystemExit(0)

os.environ['CUBLAS_WORKSPACE_CONFIG']=':4096:8'
import torch
from tokenizers import Tokenizer
from transformers import LlamaForCausalLM,PreTrainedTokenizerFast
assert torch.cuda.is_available() and torch.cuda.device_count()==1
torch.set_num_threads(2);torch.set_num_interop_threads(1)
torch.backends.cuda.matmul.allow_tf32=False;torch.backends.cudnn.allow_tf32=False
torch.use_deterministic_algorithms(True)
for name,expected in {**adapter.catalog.ARTIFACTS,**adapter.catalog.NOTICES}.items():adapter.catalog.verify_file(directory/name,expected)
tokenizer=PreTrainedTokenizerFast(tokenizer_file=str(directory/'tokenizer.json'))
template=json.loads((directory/'tokenizer_config.json').read_text())['chat_template']
inputs=tokenizer.apply_chat_template([{'role':'user','content':prompt}],chat_template=template,add_generation_prompt=True,tokenize=True)
assert adapter.catalog.prompt_tokens(Tokenizer.from_file(str(directory/'tokenizer.json')),prompt,32)==inputs
model=LlamaForCausalLM.from_pretrained(directory,local_files_only=True,use_safetensors=True,dtype=torch.float32,attn_implementation='eager').to('cuda:0').eval()
with torch.inference_mode():
    reference=model.generate(torch.tensor([inputs],device='cuda:0'),attention_mask=torch.ones(1,len(inputs),dtype=torch.long,device='cuda:0'),max_new_tokens=32,do_sample=False,use_cache=False,pad_token_id=2,eos_token_id=2)[0,len(inputs):].tolist()
del model;torch.cuda.empty_cache()
actual=[]
for _ in range(2):actual.append(json.loads(subprocess.check_output([sys.executable,__file__,str(directory),'--adapter-child'],text=True,timeout=90)))
for value in actual:
    assert value['tokens']==reference and value['tokens'][-1]==2,value
    assert value['text']=='The capital of France is Paris.',value
    assert 0<value['peak_allocated_bytes']<=value['peak_reserved_bytes']<adapter.MINIMUM_VRAM,value
    assert value['input_tokens']==len(inputs)
process=subprocess.Popen([sys.executable,__file__,str(directory),'--stream-child'],stdout=subprocess.PIPE,stderr=subprocess.PIPE)
try:
    assert select.select([process.stdout],[],[],90)[0],'CUDA stream timeout'
    first=wire.read(process.stdout,wire.EVENT);assert first[3]==1
    start=time.monotonic();process.terminate();process.wait(timeout=5)
    assert process.returncode<0
    cancelled_ms=int((time.monotonic()-start)*1000)
finally:
    if process.poll() is None:process.kill();process.wait(timeout=5)
print(json.dumps({'gate':'TRAINED_CUDA_DIRECT_HARDWARE_UPSTREAM_REPEAT_EOS_MEMORY_PROCESS_CANCEL_PASS','runtime':adapter.RUNTIME,'torch':torch.__version__,'cuda':torch.version.cuda,'revision':adapter.catalog.REVISION,'runs':actual,'cancelled_ms':cancelled_ms,'scope':'direct development process; no broker isolation or paid authority claim'}),flush=True)
