# Next GPU runtime integration boundary

The actual GTX 1650 Ti comparison and maximum-context measurements pass; see
GPU_REFERENCE_PROBE.md. This does not authorize public GPU jobs or establish
installed systemd/worker behavior. The SmolLM2 installed adapter remains CPU-only.

## Existing protections to preserve

`crates/daemon/src/runtime_broker.rs` already rejects a configured VRAM allowance
smaller than the physical selected device. Keep that full-device requirement:
PyTorch allocator fractions do not implement a complete native VRAM limit. The
broker serializes reference workers, validates owner-selected indices, remaps one
selected physical device to `cuda:0`, limits device nodes, uses a separate worker
account and cgroup CPU/RAM/time limits, and checks temperature/idle/battery policy.
GPU controls must explain full-device allocation and reject unsupported fractional
hard limits. Do not convert the probe's allocator cap into an advertised guarantee.

## Required implementation slice

- Introduce an explicit GPU adapter/profile identity while preserving existing CPU
  model identities and semantics. Select only the pinned artifacts and approved
  primitive architecture fields; no arbitrary remote model code or pipeline claim.
- Require the appropriate installed CUDA environment and local owner authorization.
  Device selection must refer to the intended physical device and its current
  telemetry; validate index/UUID consistency and fail closed on ambiguity.
- Replace the tiny-fixture free-memory heuristic with profile-specific admission
  requirements before supporting the larger model. Native/driver usage and resource
  contention need evidence beyond the reported PyTorch allocator values.
- Preserve whole-device exclusivity between network jobs, host RAM limits, owner
  pause/cancellation, temperature/battery/idle checks and bounded process cleanup.
  A failed/OOM request cannot receive a completed-work receipt or a second budget.
- Keep the CPU-only funded reference policy unchanged. A future paid GPU class needs
  a reviewed suite/runtime policy and its own verification assumptions; equivalent
  arithmetic on one card does not approve every GPU/provider/runtime combination.
- Expose the supported profile in GUI setup/resource/model review only after the
  actual runtime integration gates pass. Do not silently replace a configured CPU
  or GPU environment or broaden an existing model authorization.

## Required evidence

Use a disposable supported Linux GPU host with actual systemd and the installed
package. Verify device mapping, permitted device-node access, unauthorized/fractional
reservation rejection, maximum context, streaming, owner pause/cancellation, broker
crash cleanup, restart and upgrade preservation. The current container measurements
supply arithmetic/resource observations, not this installed acceptance evidence.
Do not change this workstation's installed node or detach its active GPU/driver to
manufacture a disposable host. Prepare source/tests while a suitable host is absent.

The measured maximum-shape request also passes under an actual 2 GiB host-memory
cgroup, zero swap and four CPUs. This is a recorded case, not a guarantee across
allocator histories, other drivers/hardware or every native allocation. Select
profile limits conservatively and retain failures instead of weakening the gate.
