# Threat model

## Public desktop credit inspection increment — 2026-09-13

The new local management credit report is authenticated by the existing Unix
socket and privileged helper boundary, accepts no alternate account, returns
only metadata and bounds recent records to 32. Full-journal totals remain under
the existing ledger mutex and preserve its provisional/dispute rules. Private
grant receipts remain labeled as such. Unknown public balances and sponsor
allowances return null; they cannot be inferred from advertised hardware or
private receipts. No new public issuance or settlement capability is exposed.

The desktop marks account-refresh failure as stale and reviews community/auto
budget and processing-peer privacy before any job is sent. The daemon still
enforces spending; the GUI is not an accounting authority. Required checks cover
full-history totals, holds, replay, disputes, superseded custody, no-account state,
actual GUI cancellation and real funded-network report consistency. Remaining
public farming/collusion/finality threats are in public/CREDIT_POLICY.md and
public/TRUST_AND_SETTLEMENT_DESIGN.md; these UI controls do not resolve them.

Status: cumulative inventory, not a completed security review. The quoted M1
boundaries in the historical sections below no longer describe the current
candidate. Current public-testnet/production capabilities remain opt-in and
profile-pinned; their newer threat boundaries are recorded later in this file.

## Local browser inference boundary — 2026-09-24

The browser UI is compiled into the daemon and served only by the validated
loopback gateway. Static assets are unauthenticated but contain no node state;
models, status, metrics and inference retain bearer authentication. The page has
no third-party network dependency and is served with `default-src 'none'`,
explicit same-origin script/style/connect directives, frame denial, MIME
sniffing denial, no-referrer and no-store headers. It inserts model and peer text
through DOM text nodes, not HTML. The 16 KiB request, 64-connection and existing
inference/resource/accounting limits remain authoritative.

The privileged desktop helper can request only the exact configured launch URL.
The CLI opens the token with no-follow semantics and verifies one link, owner,
mode, length and hexadecimal encoding; the desktop independently rejects any
non-loopback, non-HTTP or malformed URL. The token travels in a fragment, which
is not included in the HTTP request, and JavaScript removes it before making API
requests. It is held only in page memory. It is nevertheless the node's bearer
credential: a malicious local browser, extension, accessibility client or
same-user desktop compromise can observe prompts, responses and token and can
submit bounded jobs until the daemon token is rotated. This candidate does not
claim isolation from the user's browser profile. Never expose or proxy the
loopback gateway.

Fenced-code presentation is intentionally a small structural parser rather than
a Markdown or HTML execution path. The page creates fixed DOM elements and
assigns both prose and code through `textContent`; incomplete fences are treated
as display-only code through end of response. Generated HTML, event attributes
and script tags therefore remain inert text. Clipboard access occurs only after
an explicit Copy action and copies exactly the displayed code.

Longer browser responses are a bounded composition, not a larger protocol job:
one to four sequential requests remain individually capped at 32 tokens, and the
reviewed total is capped at 128. A community continuation may be processed by a
different peer and includes the original prompt plus response-so-far, so every
processing peer must be treated as able to read that continuation context. Each
assistant prefix is included in a distinct input-commitment domain and the signed
provider acceptance; unsupported older peers fail binding. Each request receives
only its segment budget; cancellation prevents later segments but cannot undo
work already submitted. Failure leaves explicitly partial output visible rather
than retrying without a bound or representing it as complete.

Automatic/community execution receives an explicit pre-submit review of mode,
token limit, maximum provisional charge and provider prompt visibility. The
daemon, not the UI, enforces model admission, budgets and balance. Cancellation
before confirmation submits nothing; abort after submission cannot promise that
a peer has not already performed work. Public finality, independent operators
and confidential inference are not implied by this local interface.

## Automatic NAT and relay setup boundary — 2026-09-22

Public modes now attempt UPnP mappings for the already configured bounded TCP
and QUIC listeners. Private mode never activates UPnP. A successful mapping can
expose the authenticated libp2p ingress to the Internet, so Noise identity,
permissionless capability freshness, connection limits, request rate limits,
bounded frames/queues and local service authorization remain mandatory; UPnP
does not expose the Unix control socket, runtime broker, CometBFT RPC or ABCI.
Compromised consumer routers can lie about mappings or redirect traffic, and a
VPN can create asymmetric routing. A mapped address is therefore a routing hint,
not identity, authority, independent reachability evidence or permission to
execute work.

AutoNAT confirms observed direct addresses where independent connected peers
can probe them. Circuit Relay v2 supplies an authenticated fallback and DCUtR
attempts a direct upgrade; lost reservations are retried on a bounded interval.
Capability records prefer at most two confirmed direct and two active relay
addresses, remain signed and expire after 60 seconds. Peers still authenticate
the expected Ed25519-derived PeerId, so an address change cannot change network
or settlement identity. Relay operators can observe endpoints and traffic
volume, withhold service or exhaust their bounded allocation, but cannot forge
peer messages, finality, balances or governance. Multiple relays and bootstrap
peers remain necessary against outage/eclipsing.

No NAT technique guarantees connectivity when a VPN or firewall blocks inbound
traffic, the router lacks mapping support, symmetric NAT prevents hole punching,
and no reachable relay exists. Like trackerless BitTorrent, a fresh node still
needs at least one reachable initial DHT/bootstrap or relay peer. This source
change is not external NAT/relay evidence and does not close P07, P14 or P17.

| Threat | Required mitigation / future acceptance evidence | Milestone |
| --- | --- | --- |
| Compromised update infrastructure | Verified signatures, checksums, pinned dependencies, SBOM, least-privilege package lifecycle | M1 and release |
| Key theft, replay, equivocation | Owner-only identity files, canonical domain-separated signatures, bounded nonce/sequence checks, redacted diagnostics | M2 |
| Malicious peers, eclipse, bootstrap poisoning | Authenticated encrypted sessions, private allowlist, multiple bootstrap peers, observed reachability, connection limits | M3 |
| DHT spam and denial of service | Record TTL/size limits, concurrency caps, per-peer quotas, bounded queues | M3 |
| Path traversal, symlinks, decompression bombs | Constrained content paths, safe file creation, parser limits, bounded transfers | M4 |
| Chunk withholding and corruption | Atomic hash-verified ingest, resumable multi-provider transfers, probes, leases, repair | M4/M10 |
| Runtime escape and resource exhaustion | No arbitrary code, unprivileged supervised workers, enforceable limits, cancellation and cleanup | M5 |
| Model poisoning and artifact/license fraud | Safetensors-only, remote code disabled, immutable artifacts, independent validator quorum; declarations do not prove license rights | M6 |
| Incorrect inference, false capability claims | Measured observations, verification tiers, bounded failure, evidence-based quarantine; hashes do not prove computation | M7/M8 |
| Privacy leakage | Encrypted transport, log redaction, explicit processing-peer visibility; no confidential-inference claim | M7/M8 |
| Receipt replay, collusion, balance divergence | Signed idempotent receipt journal, deterministic projections, conflict disputes, provisional-only credits | M9 |
| Sybil identities and reputation gaming | Private trust policy, capped workloads, deduplicated evidence; no production Sybil-resistance claim | M3/M6/M9 |
| False replication and forged demand | Unpredictable sampling, conservative demand caps, independent observations; no proof-of-replication theorem | M10 |

Review this inventory at each milestone. Replace planned mitigations with concrete implementation references and required test evidence. No row is presently considered verified merely because it appears here.

M2 implementation additions: atomic Ed25519 key publication, strict owner/mode checks, explicit temporary-secret zeroization, domain-separated canonical envelopes, transactional bounded replay tables, append-only audit triggers, and allowlisted diagnostics. Required restart/signature/replay/redaction checks passed in the M2 CI run (docs/evidence/M2-act.log); no public network mode is enabled.

M3 implementation additions: private allowlist enforced during libp2p connection establishment, Noise/TCP and authenticated QUIC, canonical signed TTL records, bounded DHT store/queries/connections, persistent bans, and capped authenticated-address cache. Live TCP and QUIC discovery/bootstrap-removal tests passed in CI (docs/evidence/M3-act.log). Public endpoints, DNS bootstrap and community execution remain disabled.

M4 work in progress adds canonical signed immutable manifests, safe hashed storage paths, no-follow reads, streaming hashes before atomic publication, bounded partial reservations, and read-only allowlisted transfer. Pin/lease checks protect GC. No model code is executed; storage admission is distinct from M6 execution admission. Integrity fixture tests do not establish safetensors parser safety. Store operational audit is a bounded ring; the security/accounting journal remains append-only.

M5 implementation under verification: inference runs as a separate `dainet-worker` account in a transient systemd unit. A root broker accepts bounded canonical requests only over a service-owned Unix socket, permits a fixed adapter and locally authorized content roots, verifies artifacts, and supplies a fixed command with cgroup CPU/RAM/time limits. Workers have no Internet socket family, no node-state mounts, and no arbitrary model code. The broker is part of the trusted computing base; a broker compromise remains serious despite its service hardening. CPU execution uses private devices; opt-in NVIDIA execution permits only selected devices and requires a full-device VRAM allowance because fractional GPU memory is not hard-enforced. GPU isolation is not confidential computing. Runtime VM acceptance and source CI passed; see docs/evidence/M5-installer-act.log and M5-act.log.

M6 implementation under verification: admission evidence uses a separate durable signature domain and policy hash; role checks exclude proposer self-votes, duplicate records are idempotent, equivocation stays disputed after later votes, and immutable history preserves rejection/revocation. Ordinary inference under a registry policy requires a valid local certificate; validation is a distinct opt-in fixed-adapter purpose. The broker strips registry inputs before invoking Python. Known limitations: selected validators can collude, the narrow smoke suite is not a backdoor detector, and explicit synchronization means revocations can be delayed across partitions. The four-host VM gate passed (docs/evidence/M6-network-act.log); no production governance claim is made.

M7 implementation under verification: compute sharing requires explicit private-network opt-in and independent model admission. Every offer/reservation/receipt/cancellation is bound to a signed typed payload and authenticated peer identity. Token batches, queues, reservations, retries and retained job counts are bounded. Work receipts bind the observed output stream and require a requester acknowledgment; they do not prove honest execution. Providers cannot bill partial failed work through this interface. Local resource leases prevent GC of active model chunks. Pausing or losing the requester terminates local execution through bounded cancellation/poll deadlines. The four-host remote execution, reservation-loss and no-double-charge gate is pending. No public network mode is enabled.

### M8 activation boundary

The fixed pipeline accepts canonical bounded stage messages only: float32 little-endian finite activations, explicit context length, at most 64 positions by 32 features, and at most three prior generated token IDs. Stage identity and input are signed and bound to the offer and receipt. Workers load fixed shipped modules and stage-specific safetensors; received tensor bytes are never executable serialization. A malicious stage can still return plausible incorrect activations; signed receipts establish accountability, not semantic correctness or prompt confidentiality. Validation compares the known reference tokens using the actual two stages. Failure ends the parent stream; completed stages may already have acknowledged receipts. Parent deadlines and child disconnect cancellation bound cleanup.

### M9 provisional accounting boundary

A controlled independent validation certificate authorizes a bounded deduplicated reward; colluding genesis validators can attest false work. Mutually signed receipts prove agreement, not execution correctness. Network policy bindings prevent cross-profile replay. Canonical object IDs, signing nonce/sequence claims, append-only evidence and local holds prevent duplicate local charging and expose equivocation. Registry sequences are scoped per model; work sequences are scoped per issuer/message kind. Nonces remain scoped to their signing domain. Missing receipts can create a temporary deficit that clears after reconciliation; no fraud penalty is inferred solely from missing history.

Cloned identities and partitions can overspend across independent views. Conflicts and deficits freeze new spending conservatively; this is detection after exchange, not Byzantine finality. Authorized collusion can therefore deny service to a private ledger. Disputes preserve evidence and require a future resolution protocol, not last-write-wins. The test-only adversarial receipt example independently signs conflicting statements on the two guest nodes using their own keys; it is never installed in the product or exposed as a remote action. Diagnostics must not expose those keys.

Reputation separates direct availability observations from correctness and from credit balances. Decay reduces confidence. Signed completion alone does not establish correctness, and local subjective observations are not accepted as unsigned remote accusations. Genesis proposer/validator lists remain independent of numerical reputation thresholds.

## M10 custody and repair review

New peers cannot trigger arbitrary downloads: repair is opt-in for at most 16 operator-configured, locally admitted roots. Transfers retain content verification, quotas, bandwidth caps, bounded per-cycle bytes and a deadline. Pause takes priority. The signed lease RPC requires configured custody eligibility; challenges require an independent configured validator, fresh authenticated signature, known manifest chunk and bounded offset. Returned samples are bounded and compared against a local verified source before acknowledgment. No peer-controlled filesystem path or executable is accepted.

Custody rewards share the genesis-validator trust assumption. Colluding witnesses can fabricate observations, peers can fetch samples on demand, and domain labels cannot establish physical independence. Rewards deduplicate per root/node/hour, are capped at three units, and remain provisional. Replica counts derive from live authenticated leases; stale/offline commitments are reported separately. Hash-based ranking and jitter reduce duplicate repairs but cannot prevent partition races. Existing owner pins may exceed desired target copies. The final proof covers a controlled private network, not permissionless deployment.

## Restricted runtime configuration after dependency review

The worker constructs GPT2Config only from a bounded allowlist of primitive architecture values, rejects executable config extensions and forces eager local attention. Arbitrary nested config dictionaries never reach Transformers constructors. Safetensors is the only weight loader; AutoModel/AutoConfig, checkpoint converters, Trainer, remote-code loading, tokenizer/processor save_pretrained and other architecture classes are not exposed. The worker network sandbox remains active. A focused injection regression runs without ML imports; actual reference inference is checked in the Linux gate. This narrows exposure to library advisories but does not claim Transformers is vulnerability-free.

## Public desktop candidate boundary (2026-09-13)

The approved public extension does not enable public listeners by itself. The native GUI runs without privilege. System-node management uses an active-session administrator Polkit action targeting a fixed root-owned helper. Only allowlisted structured operations pass to a fixed CLI/config path. No shell expansion, private-key reads, raw SQL, arbitrary commands or arbitrary config paths are exposed to the GUI. Bounded request frames, idle/partial-read deadlines and per-command deadlines contain a disconnected or malformed client. Authenticated local administrators can still change resource policy and interrupt their node's work; this is intended authority. Resource edits require an expected revision, owner-only file locking and explicit restart acceptance. No production Sybil, settlement, privacy or security-review claims follow from this local control work.

Desktop2 close/inspection boundary: local preference corruption defaults to asking; it cannot configure the daemon or enable sharing. Pause-on-close requires a live acknowledgement and verified state, and explicitly does not survive service restart. Helper subprocess stdout/stderr and elapsed time are bounded while pipes are drained; oversized CLI/manifest output fails instead of growing helper memory indefinitely. Signed model metadata is displayed as declarations and never treated as admission or proof of runtime safety.

Desktop runtime setup: separate administrator installation action, one bounded confirmed request, fixed CPU-only executable/arguments, digest-bound plan, systemd duration/control-group cleanup, duplicate-start serialization, shared manual/desktop installation lock and GPU downgrade rejection. The installer consumes a private immutable lock snapshot, verifies actual imports before completion, rechecks the packaged profile before activation, and atomically records completion. Root-owned wheel fixtures in VM tests retain pip hash verification; they do not demonstrate public-index availability or a public security review. Package removal/upgrade refuses an active desktop setup.

Runtime completion must be verified as the restricted worker account, not merely as the root installer. The setup service initially used a private file-creation mask that made shared runtime directories unusable for workers. Runtime installation now explicitly uses readable/executable shared package permissions while retaining private locks/progress/markers.


## Trained local catalog and reconnect extension

The new SmolLM2 adapter adds a single pinned Llama CPU path to the earlier GPT-2
boundary. Exact config/tokenizer/weight hashes are checked before loading, and
only selected primitive config fields reach LlamaConfig. The worker executes no
downloaded template, remote class, pickle or caller-supplied Python. Context,
output, device and memory bounds are explicit; GPU and sharded execution for this
adapter reject. This remains an implementation review with retained dependency
advisories, not independent production assurance.

The ordinary user's downloader uses fixed HTTPS revision/size/hash metadata,
private files, an exclusive lock, bounded reads and verified publication. A real
interruption/resume/offline test passed. Catalog activation has a separate Polkit
action. It accepts no arbitrary path, URL, manifest or executable, derives the
source from the original user, copies only bounded regular user-owned files,
then verifies the copied bytes. The snapshot remains root-owned; the node group
receives read/traverse access only after verification so signing stays in the node
account. Stale configuration, unconfirmed requests, extra fields, corrupt bytes
and insufficient RAM were rejected through the installed helper. Local activation
cannot alter a community registry or grant public credits/admission.

Large assembled files live in a root-private disk cache, under the same broker
memory bound. Runtime startup checks scratch names, stops orphaned matching jobs
and cleans their disposable copies. Unexpected entries fail for inspection;
identity, authoritative model chunks and journals are never scratch-cleanup
inputs. The installed trained-job broker-crash test demonstrated cleanup and
subsequent inference. Explicit uninstall purge includes the new scratch path;
ordinary uninstall preserves it and never removes per-user downloads.

Peer reconnection now retains verified capability/configured bootstrap addresses
in the existing bounded journal and retries only allowed, unbanned disconnected
peers. A valid address is a routing hint, not fresh capacity or proof of operator
independence. Existing signature/expiry/replay checks still precede persistence.
The private TCP/QUIC and four-host failure/repair/accounting gates passed; they do
not establish permissionless Internet security or Byzantine settlement.

## Pinned trained-model network admission

The trained model has a distinct network validation-suite identifier; the
local-owner catalog identifier cannot produce an approval. Validators execute a
fixed prompt through the isolated pinned adapter and sign only an exact expected
token sequence including EOS. Altered weights, tokenizer, config, architecture,
runtime version, stage declaration, memory claim, device, output, or evidence
string fail closed. Validation remains CPU- and memory-expensive by design and is
bounded by the configured one-job limit, runtime deadline, process cgroup, and
existing peer/request limits. Operators must budget this work and can decline to
enable validation.

Two approvals still mean two configured signing identities, not necessarily two
independent people or machines. The controlled three-peer test uses two VMs on
one physical host and therefore provides no Sybil, collusion, host-compromise, or
operator-independence assurance. SmolLM2 remains whole-model-only: a provider
must retain every verified execution artifact. Partial storage and cross-peer
execution are valid only for manifests authored with reviewed pipeline stages;
arbitrary byte splitting of a whole model is neither executable nor claimed.

## Desktop job and peer action review

Reviewed local actions bind the exact job or peer ID before displaying the
confirmation dialog. A fresh authenticated read follows confirmation, preventing
a reordered selection or already-changed ban state from silently redirecting an
action. The daemon still serializes actual state changes; this read is not a new
distributed compare-and-swap guarantee. Finished jobs remain terminal and their
receipts remain auditable. The helper accepts only a bounded hex job ID for the
new read-only status operation, with no path/command/account override. Failed
refreshes disable local mutation controls until the state can be read again.
Local bans are not network-wide sanctions or evidence of computational fraud.

The broker's exclusive worker permit remains held through service teardown and
scratch removal. One authenticated subsequent connection may wait at most three
seconds for admission; an occupied worker still produces `runtime_busy` after
that bound. Waiters are not spawned into separate tasks. This avoids a
cancellation-to-next-request race without relaxing the enforced concurrency limit.
## Draft governance application review

The separate draft application checks canonical encoding, strict signatures,
network/genesis and committee/epoch binding, sequences, candidate consent and
bounded command windows before mutation. Fixed-size commitments and per-proposer
pending limits bound control state. Distinct operator records prevent duplicate
declared operators; they do not establish real independent control. Committee
review and an explicit Byzantine-power assumption remain necessary.

No raw signature collection, local block, state root or replay journal grants
public authority. The daemon does not consume this draft state. A caller can
invent competing ordered histories; detecting/choosing final history is the
missing finality adapter's responsibility. This explicitly avoids a quorum-only
substitute for consensus. Unsupported upgrade activation halts without changing
state. Review periods currently use application block heights, requiring a
production time policy and tested backend activation offsets before exposure.

The local journal rejects stale writers, foreign genesis/databases, over-budget
replay and corrupted roots. It preserves rejected ordered inputs. Its owner can
rewrite an entire database; local hashes are not a defense against that threat.
Only independently verified finality/checkpoints can provide such a trust anchor.
Journal payload caps exclude SQLite physical overhead, and bounded replay is not
yet a production snapshot/archival strategy. Existing node storage is untouched.
## Tray control review

Tray actions share the existing authenticated local management API and owner
authorization. No identity, API token, prompt or credit balance is exported in
indicator metadata. Explicit state changes bring the manager forward, read current
state, issue idempotent pause/resume and verify it. Stale observations (30 seconds)
and in-flight operations disable the tray action. No automatic privileged refresh
or hidden authorization loop is introduced. Watcher connection loss restores a
hidden window; absent tray support preserves the launcher reopening path. The
desktop session bus remains within the user's local trust boundary, not a source
of network authority. Panel visibility and human authorization usability require
desktop-specific verification beyond library registration.

## Experimental public finality integration

ABCI can mutate authoritative application state and therefore binds only to an
owner-only Unix socket with bounded connections/frames. Its local engine is
trusted; an ABCI root alone is never a public authorization. Checkpoints require
an independently authenticated trust input; stale, wrong-chain, wrongly linked
and tampered headers fail before advancing the local verifier. Full-node journal
replay remains separate from client finality verification. Snapshot retention,
witness conflict handling and durable client trust remain open. Committee
attestations authenticate statements, not honest work: draft settlement stays
disconnected from paid execution until work-policy services and finality proofs
are integrated. Its supply is finite, refunds deterministic, and disputes scoped
to unpaid work rather than entire unrelated accounts.

Hardware inventory runs one fixed local driver query with cleared environment,
1.25-second timeout and 16 KiB output cap. Reported UUID/VRAM does not establish
model compatibility, operator independence or enforceable capacity. No GPU work
is enabled merely because the query succeeds.

### Experimental governed work authority

Combined version 2 binds committee changes to committed governance epochs. Stale
work signatures, removed voters, rollback/gapped authority, and same-epoch key
substitution fail closed. Payer/payee signatures remain excluded after admission.
Rejection tombstones cannot be reset by rotation or evidence repackaging. Pending
committed claims retain their bounded challenge window; compromised-majority
statements and collusion remain unsolved without real verification and independent
review. No public paid worker uses this interface yet.

### Durable client verification boundary

The separate client journal re-verifies pinned header history and fails on expired
trust, changed pins/policy, clock rollback and stale concurrent writers. Valid
conflicting next headers persist a safety latch that survives restart. Invalid
input does not create a permanent latch. Two inputs only establish independently
checked signatures; authenticated endpoint selection, operator independence,
scalable retention and reviewed recovery are still required. A hostile local
owner can roll back files/clock; this store is not hardware rollback protection.

### Account and hold proof boundary

Experimental combined version 3 commits typed account/hold leaves and tree size.
Clients require separately authenticated genesis, fresh verified consensus root
and exact state height before decoding a proven object. Queries expose committed
state only; legacy roots, unsupported queries, absent objects and oversized paths
fail closed. A valid historical hold can be closed, cancelled or expired; proof
inclusion alone is not paid execution authority. Worker-side terms, deadlines,
remaining budget and finality availability checks remain required.

### Experimental paid-work admission boundary

Hold inclusion alone is insufficient. Admission now checks current verified
history, successor freshness, exact provider/payer/job/quote, deadlines, untouched
single-line budget and an append-only local business-work tombstone. Foreign roots,
replayed starts and substituted prompts cannot authorize through this boundary.
The client trust schema adds tables without erasing existing history or conflicts.
This module does not launch a worker or prove a correct result. Independent source
selection, governed work suites, runtime/resource isolation, bounded authorization
timeouts, cancellation fairness and real earned-work settlement remain required.
Local key/journal cloning or rollback is not prevented by SQLite; header freshness
bounds stale authorization but cannot certify instantaneous Internet availability.
A committed start is deliberately not automatically retried after a crash.

### Experimental runtime handoff and reference transcript — 2026-09-14

The consumed admitted context now retains quote/job/provider roots and deadlines.
The bridge uses daemon IPC rather than bypassing its pause/capacity checks through
the broker. It requires the installed node identity for provider execution, exact
fixed CPU source/lock/suite/model scope, bounded canonical event collection and
an actual second runtime invocation for recomputation. Results are not certificates;
there is no new public ingress or enabled reward policy. Current checks trust the
local OS/root administrator and reject observed runtime-generation changes, but
are not an immutable image pin or TEE. Native dependencies and public verification
assignment/collusion remain separate security gates.

Client journal v3 persists a local clock floor for successful checks/admissions,
header advances and reopening. Migration preserves the maximum prior header/work
observation. The in-memory handoff also has a monotonic expiry. File/clock rollback
by a malicious owner is still outside this storage guarantee. Signed timestamps
only bound staleness; a fast validator clock can make a cached successor look newer
than a local check. Do not describe this as proof of instantaneous quorum liveness
or a finalized promise to pay after cancellation.

### Standalone ordered-start experiment (2026-09-14)

Settlement v2 binds a payee-signed start nonce to one exact funded line/deadline.
Cancellation ordered first rejects starts; a prior start protects only a bounded
claim opportunity, not a guaranteed reward. Existing verifier certificates remain
required, and unclaimed/disputed amounts expire under conservation checks. Input
ordering is still supplied by the caller; this isolated version is not a finality
source or a public worker authorization. Combined v1–v3 reject it. Next integration
must prove the provider's exact nonce under consensus and retain durable local
tombstones. No unit signature fixture demonstrates honest computation.

Installed execution also exposed umask-dependent group-writable package code
directories. Normalize the staged tree and check installed code permissions; do
not relax runtime trust checks or grant the node access to root-only installer
records. Desktop15 tests verify the corrected package on all baseline systems.

The experimental v4 combined commitment explicitly marks ordered-start rules.
Legacy paid-worker authorization rejects that marker; stripping it changes the
authenticated root. Exact nonce/line/deadline inclusion checking does not establish
that a nonce was generated and persisted by this provider before submission.
Until that local boundary and actual consumed runtime grant exist, v4 proof
inspection must not authorize paid execution. Existing v1–v3 histories are retained.

### Durable provider preparation and ordered authorization (P024)

The local boundary now records an OS-random nonce, exact funded request and
verified predecessor before returning a non-serializable preparation ticket.
Confirmation requires that journal, a witnessed successor and the exact committed
start. A successful check atomically records the execution tombstone and consumes
the ticket; invalid proof checks can be retried before consumption. Schema v4
adds immutable preparation records while preserving existing history and clock
floors. It does not persist prompts or automatically resume execution after a
crash. Journal cloning, filesystem rollback and a malicious local root remain
outside this guarantee. History caps currently bound long-running service.

The controlled actual-engine test demonstrates prepare/commit/confirm, cancellation
after start, bounded refund and restart. Installed CPU execution and separate rerun also pass in the disposable VM.
Its transaction signer and trusted profile are explicit test fixtures, not public
services. This boundary does not prove computation, assign independent verifiers,
issue rewards or guarantee settlement after the claim deadline or a long partition.

### Prepared provider signing (P025, integration ongoing)

Only the local provider identity and exact prepared start can reach this signer.
Canonical genesis and current witnessed account/hold proofs establish the signing
domain, sequence and budget; no remote missing-account response supplies defaults.
Schema v5 atomically reserves provider sequence and business work ID before
returning signed bytes. Repeated submission uses identical bytes, and stale
proofs, another job/journal/key or changed sequence cannot replace a reservation.
The installed host is untouched. Public ingress, transport, reconciliation and
recovery remain absent; cloned keys/journals and local root compromise remain
outside these local guarantees. Focused, full source and all six real-engine signing scenarios pass. An installed
signing run stopped earlier during model activation and remains unverified.

### Bounded local artifact import (P028)

Local owner-only operation 18 accepts one manifest-declared chunk from an absolute
local path. It preserves quota, hash identity, per-chunk memory bounds and final
synchronization/atomic publication, while remote requests still reject writes and
retain their original range synchronization. Nonblocking no-follow opens reject
FIFOs and symlinks before reading. Interrupted chunks are not inventory; recovery
synchronizes and verifies full partials before promotion. No public ingress,
private-credit migration or arbitrary worker execution is introduced. The initial
FIFO test exposed a misplaced nonblocking flag; retain its failed-run evidence
and require the corrected negative check before packaging this implementation.


## P029 — Local import across the installed service namespace

Retain systemd PrivateTmp and ProtectHome. CLI source files can be outside the
service namespace; copy one declared chunk at a time into a mode-0600 exclusive
file under the existing private node state directory and use local operation 18
with offset zero. Memory stays bounded; extra transient disk is at most 64 MiB
per CLI import process. The daemon still enforces quota and hashes before atomic
publication. Remove staging on normal success/error. A killed CLI may leave an
unadvertised `.chunk-import-PID-TIME` file; administrators may remove such files
only after confirming no import is running. No automated broad deletion occurs.
Remote peers cannot invoke this operation or create these staging files. Preserve
the failed desktop17 installed test and verify the fix with PrivateTmp enabled.

### Public finality peer ingress (updated 2026-09-22)

Finality/query peers are untrusted data sources, not trust-root discovery.
Production profile schema 2 pins chain, genesis, checkpoint, freshness policy and
two to eight distinct Ed25519 peer identities; URL sources are forbidden. Each
query identity must also match a bootstrap address in the fingerprinted profile.
The daemon uses the Noise-authenticated `/dainet/finality/1` protocol and rejects
oversized, slow or noncanonical frames, invalid light blocks, wrong checkpoints,
proof/root/context mismatches and candidate-header disagreement. At least two
configured peers must agree, while durable
verification preserves the existing witness and clock-floor checks across
restart. Snapshots and status files are atomically replaced, owner-only and
no-follow when consumed. Source unavailability or disagreement fails closed as
`unavailable` or `conflict`; stale snapshots are not spend authority. A common
operator controlling multiple configured identities remains an
operational-independence risk and must be addressed by deployment evidence, not
inferred from identity count.

The validator-side bundle builder reaches only numeric-loopback CometBFT RPC. A
node responds only when its own identity is a profile-pinned finality peer. The
peer layer bounds queries to 16 KiB and proof bundles to 1 MiB, caps concurrent
streams/workers and applies per-peer rate limits; upstream error details are not
returned. Compromise can withhold or corrupt responses but cannot replace a pinned
checkpoint or produce accepted finality without valid consensus signatures.
Schema-1 HTTPS retrieval and the loopback HTTP helper remain non-production
compatibility surfaces and retain their earlier redirect/TLS exposure risks.

Public funding authorization does not read the management snapshot. It obtains
fresh witnessed finality and authenticates the payer account, governed assignment
and enabled policy against the resulting root. Profile-pinned application and
reservation genesis values prevent a query source from changing the spending
domain. Complete funding terms pass the existing canonical settlement validator;
the actual reserved amount must fit the finalized balance. A durable append-only
sequence reservation occurs before signed bytes are exposed, so concurrent or
restart retries cannot sign different intents at one payer sequence. Finality
unavailability, conflict, clock rollback, stale headers and proof mismatch fail
closed. Local identity-key or root compromise remains outside this boundary.

Consensus submission is separately restricted to a configured numeric loopback
socket. The bounded client verifies CometBFT's returned hash against SHA-256 of the
exact transaction and treats successful `broadcast_tx_commit` only as inclusion.
Owner-only durable status distinguishes submitted, pending, included and finalized;
only a subsequent independently witnessed reservation proof can create the final
state. RPC failure cannot roll back the already reserved payer sequence, preventing
a retry from signing conflicting bytes; operators must reconcile a pending hash.

Settlement artifacts use point-to-point request-response operations 60–66 and
distinct signed-envelope kinds. The receiver checks canonical encoding, bounded
payload, signature/expiry, authenticated-peer identity, network, profile and
reservation intent before atomically entering the replay cache and bounded inbox.
Malformed or foreign-context messages therefore change no settlement state.
Inbox admission is not a vote, quorum or consensus transition; later orchestration
must independently validate the embedded existing settlement control/certificate.

The settlement worker cannot turn message count into quorum. It decodes the raw
finalized reservation retained in the owner-only snapshot and requires each vote
to map to a distinct funded committee line and exact committed start. Conflicting
verdicts, duplicate voters, bad signatures, stale deadlines and foreign scopes do
not produce a certificate. A valid certificate is submitted through the same
loopback-only bounded client and remains merely included until witnessed finality.
The worker validates fragments one at a time, deduplicates a voter within one
exact-decision group, and searches groups independently. Malformed duplicates or
a minority conflicting verdict cannot poison an honest quorum. More than one
valid quorum is surfaced as a conflict and nothing is submitted automatically.

Settlement artifact payer fields are signed transport context, not proof of payer
authority. They select a reservation proof query, after which the durable verifier
checks the reservation and funding envelope against finalized state. The local
reviewer/adjudicator account proof remains separate for role-sequence authorization.

Automatic role starts cannot be triggered from an inbox claim alone. The daemon
requires a fresh durable-finality snapshot, local committee membership, a funded
role line and current finalized local sequence. The signer durably reserves the
sequence and nonce before submission. Contribution-disabled or paused nodes do not
start reviewer/adjudicator work, and consensus inclusion is still not finality.

The owner-only artifact-send surface is not a generic signing or exfiltration
endpoint. It rejects private mode, missing/stale finalized state, foreign
network/profile/payer/intent, role-inappropriate local senders and destinations
outside the funded participant set. Inner authority signatures are checked before
the durable transport sequence advances. Honest retries cannot fill the bounded
inbox or consume new sequences because the sender reuses its exact owner-only
cached envelope until expiry. The receiver still applies ordinary sequence/nonce
replay checks; different signed bytes remain distinct so retry handling cannot
hide equivocation.

Automatic committee execution accepts only evidence-reference version 2 from the
authenticated funded provider. The bundle has strict prompt/event/count/byte
bounds, canonical framing, domain-separated transcript/content commitments and
must reconstruct the exact funded job and unique finalized provider result.
Multiple byte-distinct authenticated bundles for one live intent fail closed.
Only an exact finalized local funded start reaches the pinned installed reference
adapter. Setup, isolation, model, transcript or runtime failure signs nothing;
only a completed independent mismatch can justify a rejection vote. A durable
one-shot tombstone is written immediately before runtime handoff, preventing crash
or failure loops from repeatedly consuming local compute; operator intervention
cannot erase it through the supported API.

A completed local vote is written durably before delivery and bound to intent,
phase, work ID and start nonce. A restart reuses it; a changed nonce or artifact
is an error. This prevents repeated recomputation from becoming multiple paid role
actions, but does not make a local signer honest or available. Delivery retries
remain bounded authenticated inbox operations and cannot replace quorum/finality.

Reference verification necessarily discloses the raw prompt to every selected
reviewer and, after challenge, adjudicator. Noise encryption hides it from passive
network observers, not committee operators, compromised hosts, local backups or
storage remnants in their owner-only inbox journal. Outbound evidence is phase
restricted: reviewers only during initial review and adjudicators only after a
challenge, in addition to payer/provider who already possess the prompt. Public UX must disclose this
before spending. No confidential-compute, zero-knowledge or prompt-erasure claim
is made by this candidate path.

Provider completion no longer depends on an operator copying runtime events into
an evidence file. The governed daemon path captures the same event bytes used by
the result collector, stages the evidence before result submission, and releases
it only after a fresh finalized reservation proves that exact result. The staged
record is immutable per intent; a different bundle is retained as a conflict
rather than silently replacing prior evidence. Durable delivery receipts prevent
restart-driven redisclosure to peers that already acknowledged the exact artifact.
They do not prove that a remote operator erased the prompt or kept it private.

Desktop funding previews are non-authoritative. The helper receives bounded bytes,
not a caller-controlled privileged path; preview validates unsigned v2 terms
against fresh finalized assignment, sequence, profile-pinned reservation genesis
and balance. Balance admission uses the exact role-cap sum the ledger reserves,
while the separately displayed maximum debit remains a signed upper ceiling.
Confirmation binds the exact intent and maximum debit. The actual signing boundary
independently refreshes proofs and durably reserves its sequence. A stale screenshot,
modified file, changed balance or changed preview therefore cannot become spend authority.
An authorized local administrator can still intentionally approve spending, which
is within the desktop management trust boundary.

Operator-side aggregation must not be a weaker parser than daemon aggregation.
Otherwise a malformed signature, stale deadline, unfunded start or duplicate voter
could pass an offline tool and fail only after submission. All operator aggregation
entry points therefore use the authoritative settlement validator, bounded
canonical no-follow reads, explicit state height and create-new owner-only output.
The controlled process gate exercises negative inputs and durable replay, but its
fresh keys share one administrative host. It is evidence against implementation
regressions, not collusion, operator compromise, Internet partitions or false
claims of independence.

The installed public-profile desktop check deliberately uses two unavailable
loopback witnesses. It proves only that the shipped daemon and GTK app expose an
unavailable public account and disable funding rather than falling back to cached
or private credits. It does not exercise a successful signature, public finality,
provider execution or external availability. The separate installed funded
reference run is controlled loopback evidence and cannot fill those gaps.

## Founder seed deployment boundary

The optional founder deployment places four validators and four DAINet peers on
one host. Process isolation limits accidental file access, but host, Docker
daemon, kernel, operator or backup compromise reaches the entire validator
quorum, all finality responders and the locally stored profile-signing key. It
therefore provides availability redundancy only against an individual process
failure, not Byzantine independence, governance separation or signing custody.
Clients still verify signed headers and application proofs, but a compromised
greater-than-two-thirds founder quorum can finalize invalid application state.

The generated public IPv4 multiaddresses are commitments, not reachability
proof. NAT, VPN routing or firewall configuration may make them unreachable;
operators must test from an unrelated Internet host before publishing them as
reachable. CometBFT RPC is loopback-only. Exposed CometBFT P2P and DAInet ports
remain subject to connection exhaustion and host-network contention, bounded by
their protocol limits but sharing one machine. Monitoring is local and creates
no protocol dependency; loss of that monitoring cannot authorize fallback state.

Genesis allocations are explicit new-network credits and never import private
balances. Reviewer identities are the four running peers, while distinct founder
adjudicator identities are initially offline; contested work can therefore
remain unresolved until those roles are independently enrolled and online. This
availability limitation is preferable to allowing one identity to occupy both
committees or weakening the required committee separation.

A validator restart retains only recent states in memory, but public onboarding
may begin from an older signed checkpoint. The proof adapter therefore replays
the append-only application journal to reconstruct a requested committed state
and verifies every stored root. Peer rate/concurrency limits bound simultaneous
requests, though old sequential catch-up can consume material validator CPU and
must be monitored. A changed profile fingerprint is not an automatic recovery
mechanism: durable clients reject it until a reviewed descendant-migration
protocol exists.

## Public checkpoint exhaustion and Internet-peer enrollment

Bounded verifier history is a fail-closed resource limit, not a profile-rotation
trigger. Once a client reaches its 4,096-header journal capacity, or lets its
trusted head expire, a newly signed checkpoint is not sufficient proof that the
new checkpoint descends from that client's retained head. An operator controlling
the profile key and validator quorum could otherwise erase a conflicting branch
by presenting a replacement profile. The application therefore retains the old
database and rejects a changed pin. The founder apply helper now rejects a
different profile fingerprint before touching node configuration.

For the controlled Internet proof, a new candidate genesis pre-enrolls the known
public peer's identity, finite balance and reachable multiaddress. The server is
administered by the founder and is not an independent witness, validator or
operator. Root SSH, the host profile key, the four co-located validators and the
remote node remain one administrative fault domain. Compromise can disrupt the
network and the founder quorum can finalize bad state; this deployment supplies
connectivity evidence only. The remote node's resource limits, runtime isolation,
authenticated libp2p identity, signed profile pin and local firewall remain
required. No profile replacement, verifier deletion or VPN disablement is an
accepted recovery path.
