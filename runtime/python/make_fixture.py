#!/usr/bin/env python3
"""Generate project-owned tiny GPT-2 weights for protocol validation, not model quality."""
import json,sys
from pathlib import Path
import torch
from transformers import GPT2Config,GPT2LMHeadModel
from safetensors.torch import save_file
from tokenizers import Tokenizer,models,pre_tokenizers,decoders
out=Path(sys.argv[1]);out.mkdir(parents=True,exist_ok=False)
torch.manual_seed(7);torch.set_num_threads(1)
vocabulary=['<unk>','<eos>','hello','world','the','network','model','works','a','tiny','test','node','local','peer','one','two']
tokenizer=Tokenizer(models.WordLevel({word:i for i,word in enumerate(vocabulary)},unk_token='<unk>'))
tokenizer.pre_tokenizer=pre_tokenizers.Whitespace();tokenizer.decoder=decoders.WordPiece(prefix='##',cleanup=False)
tokenizer.save(str(out/'tokenizer.json'))
config=GPT2Config(vocab_size=16,n_positions=128,n_embd=32,n_layer=2,n_head=2,bos_token_id=1,eos_token_id=1,resid_pdrop=0.,embd_pdrop=0.,attn_pdrop=0.,use_cache=False)
model=GPT2LMHeadModel(config).eval()
(out/'config.json').write_text(json.dumps(config.to_dict(),sort_keys=True,separators=(',',':'))+'\n')
save_file({key:value.detach().clone().contiguous() for key,value in model.state_dict().items()},str(out/'model.safetensors'),metadata={'format':'pt'})
spec={'version':1,'name':'dainet-tiny-gpt2','model_version':'1','source':'project-generated:make_fixture.py seed=7','author':'DAInet contributors','license':'Apache-2.0','architecture':'gpt2','task':'text-generation','quantization':'float32','runtime':'gpt2-reference-v1','runtime_version':'1','strategies':['whole'],'minimum_ram':536870912,'tested_compatibility':'reference CPU adapter; untrained protocol fixture','validation_suite':'gpt2-reference-v1','chunk_size':65536,'weight_format':'safetensors','artifacts':[{'path':name} for name in ['config.json','model.safetensors','tokenizer.json']]}
(out/'import.json').write_text(json.dumps(spec,indent=2)+'\n')
print(out)

# A separate immutable manifest retains the existing whole-model fixture identity.
if len(sys.argv)>2 and sys.argv[2]=='--pipeline':
    state=model.state_dict()
    for index in (1,2):
        prefix=f'transformer.h.{index-1}.'
        part={'block.'+k[len(prefix):]:v.detach().clone().contiguous() for k,v in state.items() if k.startswith(prefix)}
        mapping={'wte.weight':'transformer.wte.weight','wpe.weight':'transformer.wpe.weight'} if index==1 else {'ln.weight':'transformer.ln_f.weight','ln.bias':'transformer.ln_f.bias','head.weight':'lm_head.weight'}
        part.update({k:state[v].detach().clone().contiguous() for k,v in mapping.items()})
        save_file(part,str(out/f'stage{index}.safetensors'),metadata={'format':'pt'})
    (out/'model.safetensors').unlink()
    spec.update(runtime='gpt2-pipeline-v1',strategies=['whole','pipeline'],stage_boundaries=[1,2],model_version='2',artifacts=[{'path':n} for n in ['config.json','stage1.safetensors','stage2.safetensors','tokenizer.json']])
    (out/'import.json').write_text(json.dumps(spec,indent=2)+'\n')
