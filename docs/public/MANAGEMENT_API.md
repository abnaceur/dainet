# Local management v1 — candidate

## Desktop package-update IPC (2026-11-05)

`update-plan`, `update-install`, and `update-status` are desktop helper operations,
not daemon/network RPCs. They work only with the installed system node. A plan
takes exactly `package` (a bounded `dainet_VERSION_amd64.deb` basename) and `sha256`.
The files must already be imported into the original Polkit user's private cache;
caller-selected filesystem paths, keyrings and package-manager options reject.
The helper verifies a root-private snapshot against
`/etc/dainet/release-keyring.gpg` before parsing package metadata. It returns exact
installed/target versions, signing fingerprint, package/keyring digests and
`plan_sha256`. A download never supplies its own release authority.

Installation adds `plan_sha256` and literal `accept_install:true`. Only the separate
`org.dainet.desktop.update-install` Polkit helper accepts installation; a general
management session rejects it. All files, release trust and installed version are
checked again before starting the fixed `dainet-update.service`. The response says
`started`, not completed. Status takes no arguments and reports service activity,
phase, target version and package digest. Equal-version/replayed, downgraded,
unconfirmed, substituted and stale plans reject. See [desktop operation](DESKTOP.md)
for update persistence, recovery and the production release boundary.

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

### Explicit compute contribution opt-in

`sharing-preview` and `sharing-apply` accept a JSON edit with `version: 1`,
`expected_revision`, `enabled`, and optional `accept_restart`. They change only
the existing configuration's compute contribution flags, never network authority
or credits. Enabling requires an existing valid network, registry and enabled
owner resource limits. Applying a changed revision requires `accept_restart: true`
and the existing atomic save/restart boundary. `snapshot.saved_sharing` reports
the persisted preference separately from running state. The desktop exposes a
separate confirmation dialog; ordinary resource edits remain unable to opt in.

Public funding submission acknowledges mempool acceptance only. Management status
`submitted_not_finalized` must not be interpreted as inclusion, settlement or
permission to execute; independent fresh verified proofs remain authoritative.

### First peer-only candidate network join

`network-join-preview` and `network-join-apply` accept at most 32 KiB of JSON:
`version: 1`, `expected_revision`, `profile`, `expected_fingerprint`, `registry`
(object or null), and optional `accept_restart`. Only a schema-2
`permissionless-testnet` profile is accepted. The profile fingerprint is compared
exactly, and `Config.validate` binds the registry policy and bootstrap identities.
No HTTP finality service, contributor allowlist, production flag or caller-chosen
data/key path is accepted. The caller must independently establish genesis trust;
a digest supplied by the same untrusted sender does not do this.

Only an unconfigured private node can first join. Existing network/registry trust
and any retained public verifier, snapshot, watch or submission file reject;
profile replacement and expired-history recovery require another authenticated
process. Applying requires explicit restart confirmation and the same atomic
same-revision save as resource edits. Owner paths and identity are preserved,
OS-selected TCP/QUIC ports are used, and compute/storage sharing remain disabled.
The registry's local `allow_validation` execution preference is forced off; that
preference is excluded from its authority policy ID. A downloaded bundle cannot
opt the operator into validation execution.
`snapshot.network_join_available` is a UI hint; apply revalidates all boundaries.

The Settings page reads a bounded regular JSON bundle containing only `profile`
and `registry`, asks for the independently checked fingerprint and previews the
join before confirmation. The privileged helper receives content, never file
paths. Cancel leaves configuration and credits untouched. This configures a
candidate, not an accepted production network or a finalized starting balance.

### Funded provider dispatch

`dainet public dispatch PAYER INTENT PROMPT.txt MAX_TOKENS ACK.json` asks the local
daemon to send the exact prompt for an already finalized funded reference hold.
PAYER must be the local identity. The encrypted request is signed, bound to the
configured network/profile, and addressed to the hold's provider. The provider
independently checks fresh finality and the exact prompt/token commitment before
placing it in its bounded durable queue. A missing local subscription triggers
a transient query through its pinned sources; only a valid matching funded hold
can create a durable watch. Invalid or unavailable requests fail for retry.

The JSON acknowledgement reports queue admission, with `finality: false`. It is
neither a result nor a payment. Provider execution, funded reviews/adjudication
and charges require their existing separate finalized authorizations. Public
peers can run settlement workers and submit through pinned peers without a local
consensus RPC. This command does not enable the private provisional-payment path
in public mode. The candidate quote/request APIs below now provide the ordinary
desktop path; their full paid-runtime acceptance is still pending.

### Public quotes, approval and durable requests (candidate)

`dainet management public-quote` reads JSON on stdin with `root`, `prompt`,
`max_tokens` (1–32), `budget`, optional `provider` (`ed25519:` plus the key),
and optional `mode` (`auto` or `community`, default community).
Automatic mode first checks local admission, artifact integrity, broker presence,
capacity and resource policy. A local choice returns `execution_mode: "local"`
and zero debit; submit it through local inference. It is advisory, and a local
failure never silently authorizes a paid fallback. Community selection returns
`execution_mode: "community"` with the signed quote plan below.
The daemon discovers a connected provider and requests signed prices from that
provider and the finalized assignment's reviewers/adjudicators. Each participant
must opt into contribution and configure `public_pricing`; absent prices reject
new quotes. Preview creates no funding authorization and persists no prompt.
Its response includes exact line prices, reserved total, maximum debit, intent,
quote expiry and `plan_hex`. Quotes disclose a commitment, not the prompt.

`public-quote-submit` reads `plan_hex`, `intent`, `maximum_debit`, the exact
`prompt`, and `accept: true`. The daemon revalidates every quote, the selected
network, balance, prompt commitment and confirmed terms before durable approval.
The response is an approval acknowledgment, **not** execution or settlement.
An exact repeated approval observes the original request rather than paying again.
Subsequent payer signing, finalized hold, provider dispatch, verification and
settlement are separate daemon-owned steps. Only a matching transcript and
finalized accepted decision produce a completed public answer.

`public-requests` lists at most 64 recent requests; `public-request-status` reads
`{"intent":"<64 hex digits>"}`. Pending state explicitly distinguishes finality
availability from historical outcomes. Terminal outcomes include accepted state,
text (only on accepted verification), charged/refunded totals and finalized height
when applicable. Closing the desktop does not erase or cancel an approved request;
reopen it from public request history. Finality outages retain pending work and do
not authorize execution or cached-balance spending.

`public-cancel` reads the intent and `accept: true`. The acknowledgment records a
cancellation request. Already-signed funding must retain its reserved account
sequence and may still reserve the reviewed amount before ordered cancellation.
Already-started work can be charged; refunds require finalized settlement. An
unsubmitted expired authorization reports `FUNDING_EXPIRED_REQUIRES_RECONCILIATION`
until fresh finalized adjacent-leaf proofs establish reservation absence at or
after its final deadline. It then records `EXPIRED_UNFUNDED`, with zero charge and
zero refund, preserving the original signed authorization and retirement evidence.
A new explicit approval may use the current finalized sequence. A missing response
or local record cannot release a sequence or manufacture a refund. New accounts
likewise require authenticated absence before displaying zero; this issues no credits.

Late provider output may be admitted after closure only for the original payer,
matching its approved prompt and accepted finalized decision. The provider keeps
retrying delivery until acknowledgment, subject to retained history/watch bounds.
This recovery does not rerun work, change balances or reopen committee voting.

`public-pricing-preview` / `public-pricing-apply` use versioned, revision-bound
configuration edits, with explicit restart approval for apply. Pricing changes do
not alter prices already issued for a finalized hold. The desktop Resources page
exposes these controls; Use AI exposes quote review, approval, history and cancel.
These interfaces remain candidate source; installed paid-ML, full recovery,
governed assignment rotation and external launch gates remain unaccepted.

### Loopback HTTP public requests

`web-ui-url` now requests `management_web_ui_url` through the existing protected
control socket. The daemon validates its own token before replying, so both its
unprivileged owner and the Polkit-authorized system helper work. The CLI no longer
reads the token file directly. Unsafe file modes, links and FIFOs reject without
blocking; an unrelated UID has no socket access.

All routes require the node's bearer token and remain loopback-only. Request JSON
rejects unknown fields. `POST /v1/public/quotes` accepts the quote input above
(8 KiB); `POST /v1/public/requests` accepts the exact explicit approval above
(55,000 bytes). `GET /v1/public/requests` lists recent history and
`GET /v1/public/requests/{intent}` returns a saved request's state.
`POST /v1/public/requests/{intent}/cancel` requires `{"accept":true}` (128-byte
body limit). Intent path parameters are exactly 64 lowercase hexadecimal digits.
An interrupted approval response is ambiguous: inspect the same intent/history
before approving another request. Legacy completion routes do not authorize paid
public work. `/v1/status` labels the network and credit type; public balance is
null without fresh verified state and never falls back to private accounting.

### Confirmed download of the governed model (candidate)

`public-model-preview` reads the current enabled assignment from fresh witnessed
finality and verifies its exact signed manifest. The bounded response contains
model name/license, artifact size, resource/runtime metadata, assignment/profile
bindings, runtime/suite commitments and up to eight connected provider peers.
Advertisements select transfer sources only; they cannot admit a model.

Desktop helper `public-model-download` requires exactly `root`, `assignment`,
`profile_fingerprint`, `maximum_bytes`, `providers` and `accept: true`. Preview
and transfer recheck those bindings and use only still-available reviewed peers.
The existing CLI verifies all downloaded chunks and synchronizes registry
admission separately. A post-transfer policy check rejects changed authority;
retained bytes do not authorize execution. Download has zero credit charge and
does not enable sharing, execution or paid work. Cancellation closes the helper
or terminates its bounded CLI child and retains resumable partial/verified data.
The Models page displays admission separately. This is a current-assignment
catalog; governed assignment replacement and a multi-model catalog remain open.

Pending request status also includes the approved `settlement_deadline_height`
and, when fresh proofs are available, `current_finalized_height`. Once ordered
cancellation is verified, status becomes `CANCELLED_AWAITING_SETTLEMENT`; it is
not still waiting for cancellation inclusion. The desktop/browser explain that
credits remain reserved pending settlement. These are display fields, not refund
authority or a wall-clock deadline. The unchanged ordered settlement rules decide
final charges/refunds; only the historical terminal outcome reports them.

### Assignment rule selection and recovery

Explicit profile schema 3 selects reference reservation rules 4 and retains the
peer-only first-join pin/confirmation rules of schema 2. The finalized current
assignment governs new prices and funding. Existing funded requests retain their
original authenticated assignment through replacement or retirement, including
closed-hold late-result recovery. Closed reservation and assignment bytes are
archived atomically before watch removal. Profile schemas 1/2 keep rules 3.
Application-6 governed registry selection is not enabled by these profiles yet.

### Funded content transfer (development candidate)

`public-transfer-quote` takes `root`, `budget` (1–1,000,000,000), optional explicit
`provider`, and optional `chunks` (1–16 unique content IDs). Omitted chunks select
up to 16 missing chunks from the exact current governed model. Signed metadata
and admission history may be cached during preview; content and funding are not.
The current assignment must explicitly select the separate transfer runtime and
suite. CPU assignments cannot authorize this service. Preview reports exact
content bytes, recipient, provider, per-role charges, privacy and verification,
plus the signed `plan_hex` and its expiry. Quotes use unique bytes, not retries.

`public-transfer-submit` requires exactly `plan_hex`, `intent`, `maximum_debit`
and `accept: true`. Exact repeated approval observes the same request. Durable
request history/status/cancellation use the existing `public-requests`,
`public-request-status` and `public-cancel` commands. A transfer is complete only
when its exact recipient receipt and accepted committee decision are finalized.
Partial files survive failure; a failed execution is not automatically authorized
again. The user can approve a new request after reconciliation/settlement.

Owners separately configure `public_transfer_pricing` with `byte_numerator`,
`byte_denominator`, `verification_numerator`, `verification_denominator` (each
1–1,000,000,000). `public-transfer-pricing-preview` and `-apply` require a versioned
revision-bound edit; apply additionally confirms a required restart. Absence
means no transfer offers. The Resources page exposes this opt-in policy and the
Models page exposes paid download review. Sharing/storage/resource policy and
fresh governed admission remain separate prerequisites. This is recipient
attestation checked by the assigned committee, not proof of physical independent
delivery, a custody lease, issuance or reputation credit.

Transfer sessions enforce the owner execution time (at most 300 seconds), transport
bandwidth limits and a total retry allowance of twice the quoted content bytes.
Retries do not change paid units. A live session can refresh original finalized
authority, but expiry, interruption or restart cannot recreate it. Every range
rechecks locally retained admission/revocation under the original funded registry
scope. A saved exact recipient receipt can finish publication after restart.

### Funded sampled storage (development candidate)

`public-custody-quote` takes `root`, `budget`, `lease_seconds` (30–300),
`response_seconds` (15–60), optional `provider`, and optional 1–16 unique `chunks`.
The lease must be at least twice the response bound. Omitted chunks select the
first 16 manifest chunks, whether or not the payer has them. The provider must
already hold the selected content; this service does not purchase a download.
The current governed assignment must select the distinct custody runtime/suite.
Preview reports exact bytes, seconds, byte-seconds, per-role charges, provider,
content IDs and sampling/independence assumptions. It may cache authenticated
metadata but cannot fund or start a lease.

`public-custody-submit` requires the reviewed `plan_hex`, `intent`,
`maximum_debit` and `accept: true`. Approval is idempotent; history, cancellation
and outcome use the existing public-request commands. A provider first commits
an offer. Payment requires completed timed observations from the assigned
reviewer quorum and the normal finalized decision/challenge rules. Three
full-chunk samples span the lease; sampling is not proof of continuous possession,
independent operators or resistance to outsourced responses. Historical
adjudication uses saved signed quorum observations. Missing evidence yields no
vote; a new sample cannot establish a past lease.

Owners separately configure `public_custody_pricing` with
`byte_second_numerator`, `byte_second_denominator`, `verification_numerator` and
`verification_denominator`, all positive integers no greater than 1,000,000,000.
`public-custody-pricing-preview`/`-apply` use the same version, expected revision
and explicit restart acceptance as other pricing edits. Absence disables new
custody offers and does not change sharing. The owner's time limit must cover
`lease_seconds + 3 * response_seconds + 30`; every live session also has an
absolute owner deadline capped at 600 seconds. Pause, schedule, battery, RAM,
content capacity, free disk and transport bandwidth limits apply. Sample retries
are limited to twice the chosen chunk bytes and never increase paid units.

Custody uses operation 70/envelope 24 with canonical request version 4. Action 2
polls the same signed challenge: an empty successful response means preparation
is pending, and a nonempty response is its signed answer. Polling cannot replace
the nonce or extend the original response deadline. Fresh
original funding/registry and durable one-use admissions are mandatory. Providers
protect exact existing chunks with expiring store leases; the first such use
upgrades cache schema 1 to 2. Scheduler schema 5 preserves witness observations
and exact votes until authenticated terminal retirement. Old binaries reject
these newer schemas. Neither journal recreates execution after interruption.
Only saved signed evidence can drain after restart. See the status ledger for
which local and installed campaigns have actually run.

### Concurrent service catalog (profile 8 candidate)

`public-model-catalog` returns a normalized bounded `models` list. Each entry
binds an assignment, model root, service class, profile fingerprint and bounded
provider hints. `public-model-select` takes `{"assignment":"<64 hex digits>"}`
and rechecks that exact current assignment before returning the download preview.
The legacy no-argument preview is only valid when one enabled assignment exists.
Selection, metadata and download previews cannot spend credits or enable sharing.

Profile schema 8 selects rules 8 explicitly. The public account projection embeds
the complete current catalog atomically with balances and reservations; local
management omits its internal catalog bytes from the credit display. Funding
previews also report the exact `assignment` and `policy`. Service quote selection
matches the requested model and exact governed runtime/suite. When several slots
match that same service, the sorted policy order selects a candidate; the approved
quote still binds its exact assignment and finite debit. Generic model operations
reject conflicting current registry authorities for the same root.

Catalog transport and cached IDs grant no execution authority. See
[concurrent service catalog](CONCURRENT_SERVICE_CATALOG.md) for bounded paging,
independent broker verification, retirement and legacy compatibility.

Finite custody coordination adds `public-replica-preview`, `public-replica-approve`,
`public-replica-list`, `public-replica-status` and `public-replica-stop`. Bodies are
bounded to 8 KiB. Approval requires the exact preview policy/digest and `accept`;
stop is durable and requests cancellation of unfinished work. The daemon owns all
keys, budgets, quotes, proofs and journals. See [finite custody plans](FUNDED_CUSTODY_PLANS.md)
for fields, ceilings, restart behavior and evidence limits.
