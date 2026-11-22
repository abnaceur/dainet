# Local reference runtime — M5 accepted CPU reference

The base Debian package starts an unprivileged node with execution disabled. Install the pinned CPU runtime with `sudo dainet-install-runtime`. It creates a versioned virtual environment under `/opt/dainet/runtime`, verifies locked wheel hashes, and starts a local runtime broker. It does not install Python packages into system Python or alter kernel drivers. Offline installation accepts `--offline --wheelhouse PATH` when the distribution's python3-venv package is already installed.

Generate the project-owned untrained test model using `/opt/dainet/runtime/venv/bin/python3 /usr/lib/dainet/runtime/make_fixture.py NEW_DIRECTORY`. Import with `sudo dainet model import NEW_DIRECTORY/import.json NEW_DIRECTORY`. Source files must be readable by the node service user: root key-dependent CLI commands delegate to the key owner. The manifest and chunks remain unadmitted storage objects.

For the M5 local demonstration, add `[gateway]` with `listen="127.0.0.1:8123"` and `local_models=["blake3:ROOT"]`, and set `[resources].enabled=true`. Restart `dainet` and `dainet-runtime` services after manual configuration edits. This explicit local test authorization is separate from the M6 network validator quorum. No remote node can add itself to it. Then run `sudo dainet job submit ROOT 'hello world' --max-tokens 4`.

Every job runs as `dainet-worker` in a transient systemd unit. Only verified, materialized model files are mounted read-only into the worker. Node identity, model cache, configuration and runtime broker sockets are inaccessible to it. CPU quota/affinity, memory, zero swap, task count, output limit and runtime deadline are enforced. The broker verifies materialized artifact hashes again before execution. It reports completion only after process success and cleanup. Runtime failure or client cancellation does not terminate the node daemon.

The reference adapter supports bounded GPT-2 models using safetensors, local config and tokenizer files, greedy decoding, at most 32 generated tokens and a bounded context. It loads no remote code. The generated fixture validates execution and protocol behavior; it is not a useful trained language model. The reference supervisor runs one job at a time, even if the configured maximum is larger.

The loopback API provides `/v1/models`, `/v1/completions`, `/v1/chat/completions` and `/metrics`. Read the generated bearer token from `/var/lib/dainet/api.token` as the node owner. Do not include it in diagnostics or logs. JSON bodies are capped at 16 KiB and connections at 64. Supported completion fields are model, prompt (or messages), stream, max_tokens, temperature=0 and top_p=1, plus the optional DAInet mode/max_budget extensions (see API_CLI.md) and device extension (cpu or an owner-enabled cuda:N). Unknown fields reject explicitly. Streaming emits token deltas, a length finish reason and `[DONE]`; failed streams return an explicit error. Prompts and output are not logged by default.

`resource show` prints the policy, `resource hardware` reports observable CPU/RAM/vendor/power information, and `resource set FIELD JSON_VALUE` updates a field with strict validation. System-node policy changes restart the active services, canceling outstanding work. User-mode changes require restarting that node. `node pause` cancels local requests and rejects new ones; `node resume` permits requests again.

Policy includes CPU percentage and core count, aggregate RAM plus reserved free RAM, job count/duration/output limits, minimum free disk, UTC schedule, idle-only behavior, battery pause, GPU temperature, selected GPU devices and per-device VRAM allowance. CPU percentage is per permitted core. Schedules and power/idle observations are rechecked during work; unavailable required telemetry fails closed. The reference worker uses at most eight CPU threads even if the owner's maximum is higher.

Peer bandwidth caps count authenticated multiplexed stream bytes, including discovery and storage protocols, shared across all TCP and QUIC peers. Each direction has a one-second burst allowance. Encryption framing, retransmissions and transport handshakes are outside this accounting; this is not a promise to cap physical NIC ingress from an attacker.

NVIDIA CUDA is a separate opt-in profile: use Resources → Review GPU allocation to bind a selected `cuda:N` device to its detected UUID, then run `dainet-install-runtime --cuda` with existing functional NVIDIA driver devices. The installer does not install drivers. Use the separately activated CUDA starter-model variant. Requests with no device choose that model’s allocated GPU; `job submit ROOT PROMPT --device cuda:N` (or the API device field) selects it explicitly. CPU models continue to use CPU. Device access is limited to the selected devices and required NVIDIA control devices. The reference backend requires a VRAM allowance at least as large as the physical device; fractional hard VRAM limits are rejected. GPU execution is not validated by CPU-only CI. AMD hardware detection is present; the current reference runtime does not provide a ROCm profile.

M5 CPU reference acceptance evidence is recorded in IMPLEMENTATION_STATUS.md: source CI, all three package lifecycle VMs, and actual isolated runtime CI passed. The trained CUDA adapter now passes direct GTX 1650 Ti upstream/repeatability/EOS/cancellation checks in a network-disabled read-only container. A single request passes a kernel-enforced 2 GiB RAM ceiling, zero swap, two CPUs and 128 tasks; recorded memory peak is 1,045,225,472 bytes. Installed broker CUDA isolation remains unverified; see the current status ledger for exact evidence and scope.

Desktop3 candidates add Setup → Check runtime setup → Review and install CPU runtime for the installed system node. Installation has its own administrator authorization and continues as `dainet-runtime-setup.service` when the app closes. The current source adds CPU/CUDA selection, exact pinned wheel download sizes and byte progress, with hash-verified partial-download resume. CPU and CUDA use separate `venv` and `cuda-venv` links. Unreviewed legacy GPU selections and unmanaged device overrides require administrator review. CUDA needs compute capability 7.5+, Linux driver 570.124.06+, whole-device VRAM allowance and at least 2 GiB system RAM. Its runtime setup has a two-hour bound. The CLI installer shares the same exclusive installation lock. Incomplete environments remain inactive until verified; a changed packaged lock requires reviewing setup again. `journalctl -u dainet-runtime-setup.service` provides installation diagnostics. Node upgrade/removal waits until the setup service finishes.


The trained local candidate adds the pinned SmolLM2 CPU adapter described in
[model onboarding](public/MODEL_CATALOG_PLAN.md). Temporary assembled artifacts
live in root-private `/var/cache/dainet-runtime/jobs`; this avoids charging large
model copies to the broker's 128 MiB memory limit through tmpfs. The same limit
and isolated worker memory policy remain enforced. Broker startup stops orphaned
matching job units and removes only validated scratch directories. These are
reconstructible copies, never the authoritative model cache or identity store.


Uncharged local job history is bounded separately from payment evidence. The
scheduler retains 256 recent terminal local jobs and all active/disputed jobs.
Older expired zero-budget jobs without receipts enter signed archive batches;
32 recent batches remain available. Export before that rolling window expires
if longer retention is required:

```
dainet node history-export NEW_PRIVATE_DIRECTORY/local-history.json
dainet node history-verify NEW_PRIVATE_DIRECTORY/local-history.json NODE_PUBLIC_KEY_HEX
```

The output directory must already be private and owned by the node identity user;
existing output files are never overwritten. The export includes input commitments,
model IDs and state transitions, not prompts or output text. It cannot restore
balances or authorize execution. Private paid receipts are not pruned by this policy.
