# Local management v1 — candidate

`dainet management credits` adds an authenticated, local-only `management_credits`
control-v9 command. Desktop operation `credits` uses this report. It accepts no
account override or other arguments and reports the managed node only. The result
contains `version`, `release_stage`, `observed_at`, `public_account:null`,
`sponsored_allowance:null` and `report`. An unconfigured private policy returns
`report:null`, not a zero public balance. A configured report includes the existing
private balance, received/spent totals, private grants separately from service
receipts, an account-scoped evidence count and at most 32 recent metadata records.

Totals cover the whole bounded journal, retain its exact provisional semantics
and exclude disputed/superseded evidence as the balance projection does. Receipt
metadata contains no prompt, activation, raw proof, key or token. Reads cannot
create an onboarding reward; refreshing may ingest already verified private
evidence through the existing accounting refresh. The new view neither changes
the journal schema nor creates public issuance or finality. Older daemons reject
this additive operation explicitly. The GUI marks failed refreshes as stale and
shows reserved credits using the actual `reserved` field.

The existing Unix control socket remains mode 0600 and authenticates root or the daemon UID. `management_snapshot` is an additive control-v9 command; it returns JSON in the existing bounded store response. No network wire identity or signed object changes. The management JSON envelope has its own version 1.

`dainet [--config PATH] management snapshot|hardware|pause|resume|resource-preview|resource-apply` returns `{version:1,ok:true,result:...}` or `{version:1,ok:false,error:{code,message}}` with nonzero exit status. Unsupported daemons fail explicitly. Snapshot includes public identity, actual pause state, resources, bounded model/job/peer views, store usage and optional provisional balance. It never exposes tokens, private keys, raw configuration paths, prompts or journal files. `public_network_ready` is false in this candidate.

Snapshot's `running_revision` hashes the effective configuration loaded by the daemon. `saved_revision` hashes the currently saved configuration. `restart_pending` distinguishes them. Formatting/comments do not affect the digest. `saved_resources` and `saved_storage_quota` are editable; running resources describe actual enforcement.

Preview/apply read <=16 KiB JSON from stdin: `{version:1,expected_revision:HASH,resources:FULL_POLICY,storage_quota:BYTES,accept_restart:false}`. Unknown top-level/policy keys reject. Preview validates without writing and returns the old/new revision plus restart requirement. Apply requires `accept_restart:true` for changes and checks the expected revision again under an owner-only cross-process file lock. Cooperating writers cannot silently overwrite newer settings. Manual editors do not honor that lock; operators should use the API while the app is open. Paths, identities, network authority and sharing flags cannot be edited through resource controls.

System application restarts only services that are active, broker first. No stopped service is silently enabled. A restart failure is returned as a saved-but-pending result; it is not reported as a successful activation. User-mode application reports restart pending until that user restarts their daemon. Live pause/resume does not write configuration.

Desktop system access is a Polkit-authenticated root-owned helper with no argv/path overrides. The unprivileged GUI exchanges versioned bounded JSON over private stdin/stdout pipes. The helper maps an explicit operation allowlist to fixed `/usr/bin/dainet --config /etc/dainet/config.toml` argument arrays, never a shell. It exposes no arbitrary file read, subprocess, key export or SQL operation. Partial frame timeout is five seconds and idle session timeout is ten minutes. Each CLI operation has a deadline. The GUI developer mode directly invokes the same contract as the node owner.

Implemented desktop commands: snapshot, hardware, pause/resume, resource preview/apply, model list/inspect/pin/unpin/health, job list/cancel, peer ban/unban, receipts and reputation. Inference uses a separate bounded helper stream with started/text/progress/completed/failed events; elapsed progress reports actual time and never a fabricated completion percentage. Prompt size, output tokens, budget and mode are validated before CLI execution. Disconnecting the GUI closes its helper input and cancels the CLI request. Full production model onboarding and network-profile management remain P03/P04 work, not accepted APIs yet.

Desktop model inspection verifies the signed manifest through the CLI and returns bounded display metadata, omitting the chunk table. CLI subprocess output and stderr are drained with explicit memory limits and a total deadline, including while stdin is sent; output is not accumulated without a bound. Ordinary responses retain the 64 KiB frame limit. Inspection alone permits an 8 MiB intermediate CLI JSON bound before projecting the small response.

Runtime setup adds `runtime-plan` (no arguments) to ordinary desktop management. `runtime-install` accepts exactly `{expected_lock_sha256:HEX,accept_install:true}` through a separate one-request root-owned `runtime-setup-helper.py` and Polkit action `org.dainet.desktop.runtime-install`. The management helper explicitly rejects installation. The setup helper can only start the fixed CPU installer service; it cannot select commands, sources, filesystem paths or devices. Both helpers retain bounded JSON framing and timeouts. Runtime setup is unavailable for arbitrary development node configurations.


The trained candidate adds `local_onboarding_available` to the management snapshot
and `dainet management local-model-apply` with exactly
`{version:1,expected_revision:HEX,root:CONTENT_ID,accept_restart:true}` on stdin.
The CLI requires a verified supported local model, enabled CPU resources with at
least 2 GiB RAM, no sharing and no registry. It uses the existing atomic revision
check and restarts only active services. Public admission and credits are unchanged.
The installed GUI reaches this through the separate `catalog-install` helper,
which accepts only `{expected_revision:HEX,accept_install:true}` and derives its
fixed verified download path from the original Polkit user. Ordinary management
cannot authorize catalog installation. The new helper is unavailable for arbitrary
development node paths.

Activity/Peers adds `job-status` with exactly `{job:HEX_ID}` to the desktop
allowlist. It delegates to authenticated `dainet job status`, shares the existing
32–64 lowercase-hex validation and 15-second deadline with `job-cancel`, and
returns the daemon's bounded job record. No control-wire or database migration
is required. The GUI inspects and cancels recent jobs by immutable ID, confirms
local peer ban/unban, and rechecks state before mutation. Terminal cancellation
is idempotent in the daemon; the UI reports the returned terminal state without
claiming a refund. A failed snapshot disables these actions until refresh.

Cancellation acknowledgment records the terminal job state; worker teardown
continues under the broker's exclusive permit. A subsequent local request can
wait at most three seconds at broker admission for that permit. If capacity is
still occupied, it receives `runtime_busy`; cancellation never authorizes
overlapping workers or implies a credit refund.

The `hardware` response now adds inventory `version:1`, per-vendor status,
`nvidia_devices` (stable UUID, index, name, total/free VRAM bytes, driver) and
`gpu_allocation_available:false`, while preserving the previous CPU/RAM/vendor/
battery fields. It is a read-only local inspection, not a daemon reservation.
The fixed NVIDIA driver query has a 1.25-second deadline and 16 KiB output cap;
missing tools, malformed output and timeouts return explicit status without
inventing devices. AMD detailed inventory remains unsupported. The runtime's
existing admission detection path is unchanged. The GUI never reads node keys.
