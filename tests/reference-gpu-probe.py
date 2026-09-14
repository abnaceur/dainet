#!/usr/bin/env python3
"""Actual isolated hardware comparison; does not enable the CPU-only adapter on GPU."""
import argparse
import json
import os
from pathlib import Path
import platform
import resource
import sys
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('model', type=Path)
parser.add_argument('--resource-envelope', action='store_true', help='Measure the maximum context and all 32 decode steps; not a correctness comparison')
args = parser.parse_args()
probe_start = time.monotonic()
assert os.geteuid() != 0, 'run the probe unprivileged'
cgroup_limits = {name: (Path('/sys/fs/cgroup') / name).read_text().strip()
    for name in ('memory.max', 'memory.swap.max', 'cpu.max', 'pids.max')}
assert cgroup_limits['memory.max'] in ('2147483648', '3221225472', '4294967296')
assert cgroup_limits['memory.swap.max'] == '0' and cgroup_limits['pids.max'] == '128'
os.environ['CUBLAS_WORKSPACE_CONFIG'] = ':4096:8'
os.environ['HF_HUB_OFFLINE'] = '1'
os.environ['TRANSFORMERS_OFFLINE'] = '1'
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'runtime/python'))
from smollm import ARTIFACTS, NOTICES, REVISION, config_fields, prompt_tokens, verify_file
verify_start = time.monotonic()
for name, expected in {**ARTIFACTS, **NOTICES}.items():
    verify_file(args.model / name, expected)
verify_seconds = time.monotonic() - verify_start
setup_start = time.monotonic()

import torch
from safetensors.torch import load_file
from tokenizers import Tokenizer
from transformers import LlamaConfig, LlamaForCausalLM
assert torch.cuda.is_available(), 'actual CUDA device required'
assert torch.cuda.device_count() == 1, 'expose exactly one selected test GPU'
torch.set_num_threads(4)
torch.set_num_interop_threads(1)
torch.use_deterministic_algorithms(True)
torch.backends.cuda.matmul.allow_tf32 = False
torch.backends.cudnn.allow_tf32 = False
# This caps PyTorch's allocator only, not all driver/native VRAM allocations.
# It is measurement scaffolding, not evidence of production GPU isolation.
torch.cuda.set_per_process_memory_fraction(0.5, 0)
config = LlamaConfig(**config_fields((args.model / 'config.json').read_bytes()))
config._attn_implementation = 'eager'
model = LlamaForCausalLM(config)
state = load_file(str(args.model / 'model.safetensors'))
assert 'lm_head.weight' not in state
state['lm_head.weight'] = state['model.embed_tokens.weight']
model.load_state_dict(state, strict=True)
del state
model.eval()
setup_seconds = time.monotonic() - setup_start
tokenizer = Tokenizer.from_file(str(args.model / 'tokenizer.json'))
prompt = prompt_tokens(tokenizer, 'What is the capital of France?', 32)
expected = [504, 3575, 282, 4649, 314, 7042, 30, 2]

def run(device, stop_at_eos=True):
    tokens = list(prompt)
    result = []
    logits_history = []
    if device != 'cpu':
        torch.cuda.synchronize()
    start = time.monotonic()
    with torch.inference_mode():
        for _ in range(32):
            logits = model(torch.tensor([tokens], dtype=torch.long, device=device), use_cache=False).logits[0, -1]
            assert torch.isfinite(logits).all(), 'nonfinite reference logits'
            token = int(torch.argmax(logits))
            result.append(token)
            tokens.append(token)
            logits_history.append(logits.cpu())
            if stop_at_eos and token == config.eos_token_id:
                break
    if device != 'cpu':
        torch.cuda.synchronize()
    return result, logits_history, time.monotonic() - start

if args.resource_envelope:
    # Find a real allowed prompt whose template plus input occupies 480 tokens.
    # Continue through EOS only in this explicit resource upper-bound experiment.
    for count in range(1, 481):
        try:
            candidate = prompt_tokens(tokenizer, 'a ' * count, 32)
        except ValueError:
            break
        prompt = candidate
    assert len(prompt) == 480, 'maximum-context fixture must fill the supported input budget'
    transfer_start = time.monotonic()
    model.to('cuda:0')
    torch.cuda.synchronize()
    transfer_seconds = time.monotonic() - transfer_start
    torch.cuda.reset_peak_memory_stats()
    tokens, _, seconds = run('cuda:0', stop_at_eos=False)
    assert len(tokens) == 32 and len(prompt) + len(tokens) == 512
    print(json.dumps({
        'gate': 'ACTUAL_GPU_MAX_CONTEXT_ENVELOPE_PASS', 'revision': REVISION,
        'device': torch.cuda.get_device_name(0), 'torch': torch.__version__,
        'cuda_runtime': torch.version.cuda, 'dtype': str(next(model.parameters()).dtype),
        'attention': 'eager', 'kv_cache': False, 'tf32': False,
        'input_tokens': len(prompt), 'decode_steps': len(tokens), 'continued_after_eos_for_upper_bound': True,
        'generation_seconds': seconds, 'gpu_model_transfer_seconds': transfer_seconds,
        'runtime_and_cpu_model_setup_seconds': setup_seconds,
        'peak_allocated_bytes': torch.cuda.max_memory_allocated(),
        'peak_reserved_bytes': torch.cuda.max_memory_reserved(),
        'process_peak_rss_bytes': resource.getrusage(resource.RUSAGE_SELF).ru_maxrss * 1024,
        'allocator_fraction': 0.5, 'total_probe_seconds': time.monotonic() - probe_start,
        'cgroup_limits': cgroup_limits,
        'correctness_comparison': False, 'production_resource_isolation': False,
        'installed_runtime_gpu_support': False, 'public_network_evidence': False,
        'work_rewards_issued': False,
    }, indent=2), flush=True)
    raise SystemExit(0)

cpu_tokens, cpu_logits, cpu_seconds = run('cpu')
assert cpu_tokens == expected, 'CPU reference differs; GPU comparison not accepted'
transfer_start = time.monotonic()
model.to('cuda:0')
torch.cuda.synchronize()
transfer_seconds = time.monotonic() - transfer_start
torch.cuda.reset_peak_memory_stats()
runs = []
for _ in range(2):
    tokens, logits, seconds = run('cuda:0')
    assert tokens == cpu_tokens, 'GPU greedy token sequence differs'
    difference = max(float((left - right).abs().max()) for left, right in zip(cpu_logits, logits))
    assert difference <= 0.001, f'CPU/GPU logit difference {difference} exceeds 0.001'
    runs.append({'seconds': seconds, 'maximum_absolute_logit_difference': difference})
print(json.dumps({
    'gate': 'ACTUAL_REFERENCE_CPU_GPU_COMPARISON_PASS',
    'revision': REVISION, 'python': platform.python_version(), 'torch': torch.__version__,
    'cuda_runtime': torch.version.cuda, 'device': torch.cuda.get_device_name(0),
    'compute_capability': list(torch.cuda.get_device_capability(0)),
    'device_total_bytes': torch.cuda.get_device_properties(0).total_memory,
    'allocator_fraction': 0.5, 'peak_allocated_bytes': torch.cuda.max_memory_allocated(),
    'peak_reserved_bytes': torch.cuda.max_memory_reserved(),
    'dtype': 'float32', 'attention': 'eager', 'kv_cache': False, 'tf32': False,
    'prompt_tokens': len(prompt), 'output_tokens': cpu_tokens, 'cpu_seconds': cpu_seconds,
    'gpu_runs': runs, 'cgroup_limits': cgroup_limits, 'artifact_verification_seconds': verify_seconds,
    'runtime_and_cpu_model_setup_seconds': setup_seconds, 'gpu_model_transfer_seconds': transfer_seconds,
    'total_probe_seconds': time.monotonic() - probe_start, 'public_network_evidence': False, 'installed_runtime_gpu_support': False,
    'production_resource_isolation': False, 'work_rewards_issued': False,
}, indent=2), flush=True)
