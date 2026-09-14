# Fixed two-stage execution — M8 controlled POC

This adapter splits the generated two-block, 32-feature GPT-2 reference model. It is not arbitrary LLM sharding. A new manifest names `gpt2-pipeline-v1`, boundaries `[1,2]`, and four immutable artifacts: config, tokenizer and two stage safetensors. Whole-model validation reconstructs the state from those stage files. Independent validators also execute the two actual stages and require the reference token. Existing manifests and identities are unchanged.

Stage 1 loads token/position embeddings and the first block. Stage 2 loads the second block, final normalization and output head. Each isolated worker loads only its stage modules. The broker materializes only that stage's hash-verified artifacts. A provider can download only its stage:

```
sudo dainet model fetch ROOT SOURCE_PEER --stage 1
sudo dainet model fetch ROOT SOURCE_PEER --stage 2
```

Run each command on the corresponding provider. Each must also synchronize admission decisions and opt into compute sharing. The requester needs the manifest and admission decisions. Run:

```
sudo dainet job submit ROOT 'hello world' --mode pipeline --providers STAGE1_PEER,STAGE2_PEER --max-tokens 2 --budget 4
```

The requester selects a route from fresh connected compute peers, sorted by measured latency and peer ID when not explicitly supplied. The fixed route must have distinct peers. Stage-specific signed offers recheck artifact and resource availability. Explicit provider ordering is useful when peers host different stages; an unavailable or incompatible route fails clearly. Peers exchange activations through the requester over authenticated encrypted sessions. No project scheduler or relay authority assigns the route.

Hybrid mode runs the first stage on the requesting node and charges only remote second-stage work:

```
sudo dainet job submit ROOT 'hello world' --mode hybrid --providers STAGE2_PEER --max-tokens 2 --budget 2
```

Install the local runtime and fetch stage 1 first. Context is recomputed each step; there is no KV cache or checkpoint recovery. The adapter supports CPU, greedy generation, at most four generated tokens, and at most 64 context positions with 32 float32 features. Every child stage is bounded by the established runtime policy; the entire parent is bounded by the owner's maximum job duration. Cold Python startup makes this slow. The controlled test prints measured elapsed time rather than claiming interactive performance.

A completed remote stage costs one provisional unit and has a provider receipt and requester acknowledgment in `credits receipts`. The parent job has its own durable lifecycle; it does not mint a duplicate aggregate receipt. A failed or cancelled stage creates no acknowledged receipt. Previously completed stages remain charged if a later stage fails. No silent stream restart or concatenation occurs. These receipts are signed completion evidence, not a proof that an untrusted provider computed the correct tensor. Prompts and activations remain visible to participating compute peers.

The local control protocol is version 7 and private discovery uses `/dainet/kad/4`; upgrade private peers together. Wire and stage changes do not rewrite persisted model identities or prior work receipts.

For audit linkage, child IDs are the first 16 bytes of the work-commitment hash of the parent ASCII job ID followed by the zero-based token step and stage number as little-endian uint32 values. Both signed child requests and receipts bind that ID. The parent has no aggregate charge.

The controlled two-token demonstration sets `[resources].max_seconds=180`. A first 60-second run returned one correct token and then bounded failure during the next step. Cold per-stage startup requires a larger owner deadline on the test hosts; it is a known performance limitation, not hidden failover.
