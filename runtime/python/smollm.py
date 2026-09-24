"""Pinned SmolLM2 CPU adapter. No remote classes, templates or executable config."""
import hashlib
import json
import time

REVISION = '12fd25f77366fa6b3b4b768ec3050bf629380bac'
REPOSITORY = 'HuggingFaceTB/SmolLM2-135M-Instruct'
RUNTIME = 'smollm2-135m-instruct-v1'
ARTIFACTS = {
    'config.json': (861, '8eb740e8bbe4cff95ea7b4588d17a2432deb16e8075bc5828ff7ba9be94d982a'),
    'model.safetensors': (269060552, '5af571cbf074e6d21a03528d2330792e532ca608f24ac70a143f6b369968ab8c'),
    'tokenizer.json': (2104556, '9ca9acddb6525a194ec8ac7a87f24fbba7232a9a15ffa1af0c1224fcd888e47c'),
}
NOTICES = {
    'README.md': (6772, '4f97533ad95b1b2fea15fbc075c01b94578ebdd7c8138888fa43fa3abd530dc4'),
    'tokenizer_config.json': (3764, '4ec77d44f62efeb38d7e044a1db318f6a939438425312dfa333b8382dbad98df'),
}
CONTEXT = 512
MINIMUM_RAM = 2 * 1024**3

def verify_file(path, expected):
    # Size is checked before reading; callers provide an owner-controlled directory.
    if path.is_symlink() or not path.is_file() or path.stat().st_size != expected[0]:
        raise ValueError('catalog artifact size or type mismatch')
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    if digest.hexdigest() != expected[1]:
        raise ValueError('catalog artifact hash mismatch')

def config_fields(raw):
    # The exact publisher config is pinned as well as reducing the constructor
    # input to these audited primitives. Unknown metadata is never forwarded.
    if len(raw) != ARTIFACTS['config.json'][0] or hashlib.sha256(raw).hexdigest() != ARTIFACTS['config.json'][1]:
        raise ValueError('unsupported SmolLM2 config')
    data = json.loads(raw)
    fields = {key: data[key] for key in (
        'vocab_size', 'hidden_size', 'intermediate_size', 'num_hidden_layers',
        'num_attention_heads', 'num_key_value_heads', 'hidden_act',
        'max_position_embeddings', 'initializer_range', 'rms_norm_eps',
        'rope_theta', 'attention_bias', 'attention_dropout', 'mlp_bias',
        'tie_word_embeddings', 'bos_token_id', 'eos_token_id', 'pad_token_id',
    )}
    fields['use_cache'] = False
    return fields

def prompt_tokens(tokenizer, prompt, maximum, assistant_prefix=''):
    if (type(prompt) is not str or type(assistant_prefix) is not str or
            not 1 <= len(prompt.encode()) + len(assistant_prefix.encode()) <= 4096 or
            type(maximum) is not int or not 1 <= maximum <= 32):
        raise ValueError('request bounds')
    # Encode user content separately and reject reserved control tokens, so text
    # cannot close the user role or inject a new role through tokenizer markers.
    user = tokenizer.encode(prompt, add_special_tokens=False).ids
    if not user or any(token < 17 for token in user):
        raise ValueError('reserved prompt token')
    prefix = '<|im_start|>system\nYou are a helpful AI assistant named SmolLM, trained by Hugging Face<|im_end|>\n<|im_start|>user\n'
    suffix = '<|im_end|>\n<|im_start|>assistant\n'
    continuation = tokenizer.encode(assistant_prefix, add_special_tokens=False).ids
    if any(token < 17 for token in continuation):
        raise ValueError('reserved continuation token')
    tokens = tokenizer.encode(prefix, add_special_tokens=False).ids + user + tokenizer.encode(suffix, add_special_tokens=False).ids + continuation
    if len(tokens) + maximum > CONTEXT or any(token >= 49152 for token in tokens):
        raise ValueError('context bounds')
    return tokens

def execute(request, directory, wire, output):
    if request.get(15) or request.get(9, 'cpu') != 'cpu':
        raise ValueError('SmolLM2 supports whole-model CPU execution only')
    if request.get(6, 0) < MINIMUM_RAM:
        raise ValueError('SmolLM2 memory bound')
    start = time.monotonic()
    for name, expected in ARTIFACTS.items():
        verify_file(directory / name, expected)
    import torch
    from transformers import LlamaConfig, LlamaForCausalLM
    from safetensors.torch import load_file
    from tokenizers import Tokenizer
    torch.set_num_threads(request[7])
    torch.set_num_interop_threads(1)
    config = LlamaConfig(**config_fields((directory / 'config.json').read_bytes()))
    config._attn_implementation = 'eager'
    model = LlamaForCausalLM(config)
    state = load_file(str(directory / 'model.safetensors'))
    # safetensors omits the duplicate tied output embedding. This one alias is
    # expected; all remaining names and tensor shapes must match strictly.
    if 'lm_head.weight' in state:
        raise ValueError('unexpected duplicate tied embedding')
    state['lm_head.weight'] = state['model.embed_tokens.weight']
    model.load_state_dict(state, strict=True)
    del state
    model.eval()
    tokenizer = Tokenizer.from_file(str(directory / 'tokenizer.json'))
    tokens = prompt_tokens(tokenizer, request.get(4, ''), request[5], request.get(17, ''))
    prompt_count = len(tokens)
    generated = []
    last_text = ''
    with torch.inference_mode():
        for index in range(request[5]):
            logits = model(torch.tensor([tokens], dtype=torch.long), use_cache=False).logits[0, -1]
            if not torch.isfinite(logits).all():
                raise ValueError('nonfinite output')
            token = int(torch.argmax(logits))
            tokens.append(token)
            generated.append(token)
            # Byte-level BPE can temporarily end with an incomplete UTF-8
            # character. Hold that suffix until its next token completes it.
            text = tokenizer.decode(generated, skip_special_tokens=True)
            if token != config.eos_token_id and index + 1 < request[5]:
                text = text.rstrip('\ufffd')
            if not text.startswith(last_text):
                raise ValueError('tokenizer streaming prefix changed')
            wire.write(output, {1: 1, 2: request[2], 3: 1, 4: token,
                5: text[len(last_text):], 7: index + 1,
                8: int((time.monotonic() - start) * 1000), 9: prompt_count}, wire.EVENT)
            last_text = text
            if token == config.eos_token_id:
                break
    wire.write(output, {1: 1, 2: request[2], 3: 2, 7: len(generated),
        8: int((time.monotonic() - start) * 1000), 9: prompt_count}, wire.EVENT)
