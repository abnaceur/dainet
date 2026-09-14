# Pinned local starter model — candidate implementation

HuggingFaceTB/SmolLM2-135M-Instruct is pinned to publisher revision
`12fd25f77366fa6b3b4b768ec3050bf629380bac`. The publisher declares Apache-2.0 in
its [immutable model card](https://huggingface.co/HuggingFaceTB/SmolLM2-135M-Instruct/blob/12fd25f77366fa6b3b4b768ec3050bf629380bac/README.md).
The pinned catalog records exact sizes and SHA-256 digests for config,
safetensors, tokenizer, tokenizer metadata and that card. The download is
271,176,505 bytes, including retained publisher metadata. Weights are downloaded
from the publisher; no mutable `main` artifact or downloaded model Python is used.

The new explicit CPU adapter accepts only those exact runtime artifacts. It
constructs LlamaConfig from primitive fields, forces eager attention, implements
the publisher's one-user instruction format without executing its template, and
rejects injected role tokens. On-disk bfloat16 weights load into float32 for the
CPU reference path. Context, including template and output, is capped at 512
tokens; output is capped at 32. Worker allowance must be at least 2 GiB. The
actual temporary filesystem must have room for 271,165,969 bytes plus the owner's
free-space reserve. GPU and pipeline execution for this model are rejected.

The upstream comparison checks token IDs against the pinned upstream loader and
generation routine. The factual smoke prompt produced eight tokens including EOS
and “The capital of France is Paris.” This is correctness evidence for one runtime
case, not a model-quality or factual-reliability guarantee. The desktop9 installed systemd/GTK onboarding, actual CPU streaming and
broker-crash cleanup/restart gates passed. The real HTTPS downloader also passed
interruption after 5 MiB, resume, exact hashes and offline re-verification. See
[the evidence ledger](../PUBLIC_IMPLEMENTATION_STATUS.md).

In the app: install the CPU runtime in Setup, enable local execution and assign
at least 2 GiB in Resources, then open Models. Download/verify runs as the ordinary
user and supports interrupted-file retry. Cancel retains complete and partial
files. A separate activation review and Polkit action imports verified bytes,
authorizes the resulting local content root and restarts only active services.
The helper takes no caller path, URL, manifest or executable. Stale config,
corrupt files, insufficient RAM or a community/registry profile cause rejection.
Closing/removing the app does not delete the user's downloaded model files.

For an offline source checkout download verification:

```sh
python3 runtime/python/fetch_model.py /absolute/private/download-directory --offline
```

Omit `--offline` to fetch missing fixed artifacts. The directory must be owned by
the invoking ordinary user with mode 0700. The installed tool is
`/usr/lib/dainet/runtime/fetch_model.py`. `import.json` is derived only after all
files verify; importing it does not constitute network admission.

The existing GPT-2 validator remains strict and cannot approve this model using
its fixture suite. P06/P10 remain incomplete: an independently reproducible public
admission suite, validated GPU/hardware profiles, public provider availability and
revocation still require their separate gates. Catalog inclusion and local
activation do not mint credits, enable sharing or establish public availability.
