#!/usr/bin/env python3
"""Executable model configuration never reaches the fixed adapter constructor."""
import importlib.util,json
from pathlib import Path
p=Path(__file__).resolve().parent.parent/'runtime/python/worker.py'
spec=importlib.util.spec_from_file_location('worker_policy',p);worker=importlib.util.module_from_spec(spec);spec.loader.exec_module(worker)
base={'model_type':'gpt2','vocab_size':16,'n_positions':128,'n_embd':32,'n_layer':2,'n_head':2}
assert worker.config_fields(json.dumps(base))['use_cache'] is False
for field,value in [('_attn_implementation_internal','attacker/repository'),('auto_map',{'AutoModel':'remote.code'}),('custom_generate','remote'),('n_inner',2**60),('n_head',0),('layer_norm_epsilon',float('nan'))]:
    try:worker.config_fields(json.dumps({**base,field:value}))
    except (ValueError,TypeError):continue
    raise AssertionError('unsafe configuration accepted: '+field)
assert 'unknown_metadata' not in worker.config_fields(json.dumps({**base,'unknown_metadata':{'nested':'code'}}))
print('RUNTIME_CONFIG_CODE_AND_RESOURCE_INJECTION_GATE_PASS')

spec=importlib.util.spec_from_file_location('smollm_policy',p.with_name('smollm.py'));adapter=importlib.util.module_from_spec(spec);spec.loader.exec_module(adapter)
# A new architecture never enters the generic GPT-2 constructor, and even a
# plausible Llama configuration cannot substitute for the pinned artifact.
for data in [{'model_type':'llama','hidden_size':576}, {'model_type':'llama','auto_map':{'AutoModel':'remote.code'}}, base]:
    try:adapter.config_fields(json.dumps(data).encode())
    except ValueError:continue
    raise AssertionError('unpinned trained configuration accepted')
import tempfile
with tempfile.TemporaryDirectory() as folder:
    file=Path(folder)/'chunk';file.write_bytes(b'bad')
    try:adapter.verify_file(file,(3,'0'*64))
    except ValueError:pass
    else:raise AssertionError('corrupt catalog artifact accepted')
    link=Path(folder)/'link';link.symlink_to(file)
    try:adapter.verify_file(link,(3,'0'*64))
    except ValueError:pass
    else:raise AssertionError('catalog symlink accepted')
print('TRAINED_MODEL_PINNING_REJECTION_GATE_PASS')
