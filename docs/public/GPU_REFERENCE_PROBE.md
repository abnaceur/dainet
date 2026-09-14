# Isolated GPU reference measurement

This developer probe does not enable GPU execution in the installed SmolLM2
adapter, admit a public model, verify resource isolation or issue credits. It
compares actual CPU and CUDA computation with the pinned licensed model. P06
requires subsequent supported runtime integration and a broader hardware matrix.

The host must already have a working NVIDIA driver and Docker GPU device access.
Do not install drivers or alter the host node as part of this probe. Preparation
uses a separate build-directory virtual environment and hash-pinned dependencies;
allow at least 20 GiB free space for CUDA wheels, temporary extraction and the
probe image. The existing pinned model directory is verified before loading.

```sh
python3 scripts/prepare-gpu-probe.py
docker build -t dainet-gpu-probe:cuda12.8 - < scripts/Dockerfile.gpu-probe
scripts/test-reference-gpu.sh > .build/reference-gpu-probe.log 2>&1
```

Preparation pins the developer installer to pip 25.2 using a separate wheel hash.
[Pip's release announcement](https://discuss.python.org/t/announcement-pip-25-2-release/100716)
documents automatic resumption and caching of resumed downloads. Four independent
requirement groups retain all original hashes, use a persistent build-directory
cache/wheelhouse and allow eight bounded resume attempts with 60-second socket
timeouts. The final installation uses the complete unchanged CUDA lock offline;
missing/incompatible dependencies remain failures. Preserve failed logs and cached
complete wheels when retrying. This replaces the initial pip 24 no-cache attempt
that lost progress after a PyTorch download timeout; hashes are never bypassed.

The image base digest is pinned. APT supplies Python and libgomp for this local
measurement image; it is not a reproducible production runtime image. Preserve
the image build log/ID, dependency lock and actual result with hardware evidence.
The runner exposes only GPU 0, runs as the caller, disables networking, drops
capabilities and uses a read-only root with 512 MiB temporary space, four CPUs,
4 GiB RAM and 128 processes. A 180-second deadline terminates the probe, with
a ten-second grace period before forced termination. It mounts no node keys/configuration or credit state.

The probe verifies exact artifact hashes and builds the existing approved primitive
Llama configuration without loading remote code. It runs float32/eager/no-cache
inference for the public France reference prompt on CPU and twice on CUDA, with
TF32 disabled. GPU tokens must exactly equal the CPU reference, and maximum
absolute logit difference must be <=0.001. It reports artifact verification, runtime/model setup, GPU transfer and generation
timings separately, plus actual peak
PyTorch allocated/reserved memory. These are measurements for this case, not a
model-quality, interactive-latency or cross-hardware determinism guarantee.

The 50% PyTorch allocator fraction does not constrain every native/driver allocation
or demonstrate hostile-worker VRAM enforcement. The public GPU scheduler, selected
device reservation, isolation, pause and crash cleanup remain separate work.
Existing recorded runtime dependency advisories still apply; this isolated test is
not a security clearance. Failure or missing CUDA must remain a failing result,
never be replaced with CPU-only execution labelled as a GPU pass.


## Recorded first hardware result

The [actual GTX 1650 Ti result](evidence/P06-actual-reference-gpu-probe.log) passes:
CPU/GPU tokens agree across both GPU runs; maximum absolute logit difference is
0.00006103515625. CPU generation took 1.084 seconds; GPU generation took 0.803 and
0.548 seconds. PyTorch peak allocated/reserved memory was 569.3/590 MiB. Full
artifact verification, setup, transfer and generation took 10.503 seconds. These
are one controlled prompt and hardware profile, excluding production native VRAM
isolation, concurrent resource contention and installed/public integration.


For the separate resource envelope check, run:

```sh
scripts/test-reference-gpu.sh --resource-envelope > .build/reference-gpu-envelope.log 2>&1
```

This uses a valid 480-token templated input and deliberately executes all 32 decode
steps, even through EOS, to measure the allowed maximum shape. It is a resource
upper-bound experiment, not normal API stopping behavior or a second correctness
comparison. Record GPU allocator peaks and Linux process RSS separately; neither
is a complete measure of every native GPU/driver allocation. An OOM, timeout or
incorrect fixture shape is a failed envelope test, not a supported resource claim.


`DAINET_GPU_PROBE_RAM_GIB=2` (or `3`) selects a smaller actual cgroup host-memory
limit for an affected resource-envelope check; `4` remains the default. Swap stays
disabled. Results record actual cgroup v2 limits and reject an unbounded memory,
swap or process configuration. Preserve a failed/OOM result rather than inferring
that an observed RSS value alone establishes a safe memory allowance.
