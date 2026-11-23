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
exact transaction and treats successful `broadcast_tx_sync` only as mempool acceptance.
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

## Peer transaction submission — 2026-10-09

The `/dainet/submission/1` protocol forwards bounded canonical transaction bytes
over authenticated libp2p sessions to profile-pinned submission peers. It cannot
choose a trust root, sign a transaction, or authorize execution or spending. The
local service requires schema-2 profile membership and a numeric loopback
consensus RPC; consensus validates application signatures and sequence/budget
rules. Mempool acceptance and the returned transaction hash are not finality.
Clients bind the acknowledgement to the exact submitted bytes and obtain
independent verified header/application proofs before using any resulting state.

Frames are capped at 65,552 bytes, transactions at 65,536 and replies at 256.
Bound pending requests (eight), workers (four), channels (eight), shared per-peer
rate records (256) and transport deadlines (eight seconds); rejects, timeouts,
queue exhaustion and bans cannot grant authority. Duplicate retries use identical
signed bytes; a lost acknowledgement may still represent a submitted transaction.
No new listener, public profile or host deployment is enabled by this increment.

## Locally sealed restart checkpoints — 2026-10-09

The daemon's existing signing identity authenticates verifier restart records in
a separate local-only domain after adjacent consensus verification. Every seal
binds original pin/policy metadata, exact header, verification time and byte
counter. A peer cannot supply a seal; wrong keys, changed pins, altered records,
expired heads and durable clock rollback reject. Append-only header, seal and
conflict tables retain audit evidence. A valid conflicting witness still latches
a halt across restart. This optimization assumes the local identity/private
state are not controlled by an attacker; it is not remote attestation or recovery
from a compromised owner. Retained archive growth remains an operational disk
requirement; no historical evidence is deleted by the additive migration.

## Explicit compute contribution control — 2026-10-09

Contribution opt-in uses a separate bounded management edit and administrator
authorization. Preview checks the saved revision, existing network/registry and
owner execution limits, but changes nothing. Applying a changed edit requires
restart confirmation and an atomic same-revision save; resource editing cannot
enable contribution. This operation cannot install a profile, change validators,
change release mode or issue credit. Stop and pause controls retain precedence.
The GUI labels the configured candidate network and does not claim production
acceptance or a guarantee of funded work.

## First peer-network join and private-accounting exclusion — 2026-10-09

An attacker may supply a plausible profile containing its own validators,
bootstrap identities and checkpoint. The first-join helper requires a separate
explicit fingerprint, schema-2 peer-only permissionless candidate shape and
matching registry policy. The GUI tells the operator to compare that fingerprint
through independent participants. A matching digest verifies bytes, not the
independence or honesty of operators; no downloaded profile is automatically
trusted. A colluding pinned quorum remains an explicit genesis trust risk.

First join cannot replace a configured network/registry, enable production,
import private credits, enable resource sharing or discard retained public
state. It uses bounded JSON and a same-revision atomic config save, requires
restart approval and preserves all owner paths and identity. Local request-file
reads reject FIFOs, devices and symlinks, and cap bytes before parsing. The
privileged bridge accepts request content only, never caller-selected paths,
commands, keys or data directories. Public listeners use OS-selected available
ports; NAT/relay observations are still required to establish reachability.

Public mode rejects private-market offers, acceptance, provisional completion,
custody-credit exchange, private evidence import and private grant generation.
Public requester community/automatic remote and pipeline routes cannot reserve
private provisional balances. The existing finalized reference path is separate
and still requires exact funded hold, ordered role authorization and verified
result/review/adjudication evidence. Ordinary public-request integration remains
pending; unavailable funding is an explicit failure rather than unpaid remote
execution or an inferred reward.

First join also clears the registry's local validation-execution preference,
which is excluded from its authority policy ID. A peer cannot enable local
validation work by embedding an opt-in in a join bundle. The published authority
keys, quorum and profile fingerprint remain unchanged by clearing this flag.

## Funded peer dispatch — 2026-10-10

Only the funded payer may dispatch the exact committed reference prompt to the
funded provider over authenticated encrypted peer transport. Envelope kind 20,
operation 67 bind canonical bytes to the network and pinned profile, and expire
within 60 seconds. The receiver compares the signer with the Noise peer and payer.
The receiver requires the hold to be already present in its fresh locally
verified view. A missing reservation rejects without writing a watch or prompt;
an unverified payer cannot exhaust the persistent watch list using dispatch.
Freshness includes the pinned genesis/account/policy, observation clock bounds,
and the conflict/unavailable latch. A watch or queue acknowledgement authorizes
neither execution nor payment. Existing ordered one-use finalized start grants,
model/runtime checks and owner contribution/pause/resource controls remain required.

Keep at most eight outstanding dispatches, two per payer, and 1,024 retained
dispatch records. Atomic intent/payload insertion and claim prevent concurrent
or repeated execution. Recover an interrupted running attempt as interrupted,
never by automatically rerunning a consumed grant. Queued work survives restart;
timeouts/failures rely on the existing consensus refund deadlines and are not
reported as successful results. Evidence and final payment use the existing
provider/reviewer/adjudicator path. Prompt bytes remain in owner-only local state;
no prompt or arbitrary executable is submitted to consensus. Lifetime archival,
first-contact proof/watch negotiation, automatic quotes, requester result UI and interruption recovery remain
separate unfinished requirements.

## First-contact funded reservation discovery — 2026-10-27

Authenticated dispatch/artifact senders may cause one transient reservation query
through the pinned finality peers. The query is bounded by the existing frame,
header, source and rate limits and a six-second first-contact deadline. Before
persisting a subscription, verify consensus/application inclusion locally and
check the exact provider/prompt or funded artifact sender and recipient. Missing
or unrelated holds and unavailable finality cannot allocate a watch, inbox item,
queued prompt, execution grant or payment. Peers supply no replacement trust pin.
Invalid requests may still consume bounded query/verification work; the existing
per-peer ingress limits and bounded worker queues remain necessary abuse controls.

The original envelope expiry is rechecked after synchronization and before watch
admission. Dispatch also rechecks expiry and owner pause before queue admission;
artifact replay admission uses the current time. A request that expires while
waiting cannot extend its validity through the asynchronous lookup.

Public peers without a local consensus process may run funded settlement roles
using the same peer submission transport. Merely joining, running the worker or
receiving an artifact grants no role: finalized assignments, funded starts,
one-use signing controls, owner contribution settings and pause remain mandatory.
Refreshes are serialized within the daemon and watch mutations are serialized
within its process. Independent owner-side database/file mutation remains outside
that process boundary; SQLite stale-writer and conflict latches still apply.

Committee vote-delivery receipts now survive restart through the existing journal.
Mempool acknowledgements do not stop decision submission retries; only fresh
finalized reservation state ends the phase. Transport inbox expiry and retained
work-history caps are unchanged and still limit long-lived recovery; these local
corrections do not establish archival completeness or public readiness.

## Public quote and requester boundary — implementation in progress

Quote requests disclose only an exact input commitment and workload metadata;
the prompt is disclosed after funding to the selected provider and funded
verification participants. Authenticate the transport signer and signed domain,
bind every quote to the full specification and exact role/payee, enforce short
expiry, bounded frames and local opt-in pricing, and reject self-paid roles.
Quotes reserve no credits and grant no execution. A stale, replaced, partial or
over-budget quote bundle must fail before payer signing. Fresh finalized account
and assignment proofs remain necessary even after user confirmation.

Request progress and confirmed terms must survive restart. Accepted provider
output is not a successful paid result until its commitment matches the finalized
funded decision. Cancellation/disconnection cannot erase prior starts, mint a
refund, or cause automatic repeated execution. Historical outcome display must
remain distinct from authority to start new work or spend a cached balance.

### Post-settlement result delivery — 2026-10-29

An offline payer can reconnect after its reservation closes. Recovery accepts
only freshly authenticated transport from the funded provider, scoped to the
original network, payer and intent, and an exact transcript matching the approved
request and accepted finalized decision. Archived reservations cannot authorize
new work or financial transitions. The provider retains a bounded watch until
payer delivery is acknowledged; unavailable recipients cannot stop attempts to
other recipients. Duplicate evidence adds no inbox entry. Closed evidence remains
outside active voting work. Current finality availability and conflict checks
remain required; long-term retention and expired-trust recovery are separate gates.

### Authenticated absence — candidate implementation

An absent account or reservation requires canonical bounded Merkle proofs of
adjacent neighbors (or an authenticated first/last edge), strictly bracketing the
requested kind/key under the same finalized root, height and genesis. Reject empty
witnesses, present keys, skipped positions, reversed neighbors, mixed roots and
stale/future headers. A missing RPC field, failed source or empty local watch list
is never absence. A zero account view neither creates a ledger entry nor credits.
An expired unsubmitted authorization may be retired only after its final deadline
under fresh finality; retain its signature and retirement evidence across restart.
The account's finalized sequence and cross-role exclusions govern any later signing.

### Loopback public requests and local selection

Every public gateway route requires the existing local bearer token. Bound quote,
approval and cancellation bodies separately; reject unknown JSON fields, malformed
intent paths and unconfirmed mutation. Quoting does not authorize spending or
persist prompts. A local-availability answer is advisory; capacity loss must not
trigger unapproved paid fallback. Public status uses only fresh finalized balances,
never the private ledger. Browser output remains text-rendered and same-origin;
the token is removed from the address fragment after loading. Approved requests
survive UI disconnection. If approval transport fails, retain/display its intent
and disclose uncertainty rather than promising cancellation or zero charge.

The system desktop's authorized root helper retrieves its web session through
the existing UID-authenticated control socket. The daemon checks token ownership
against its own UID, strict file mode, length and link count; nonblocking no-follow
reads reject FIFOs and symlinks. There is no network-facing token-retrieval route
and no CLI fallback that bypasses local control authorization. An unrelated UID
remains denied by the protected socket and peer-credential checks.

## Governed desktop model retrieval — 2026-10-29

The authenticated local catalog operation reads independently verified finality,
not a bootstrap-supplied list. Hostile peer advertisements can make a download
unavailable but cannot replace its governed root. The preview verifies the exact
signed manifest; user confirmation binds root, assignment, profile, byte size and
at most eight source peers. The helper accepts no commands, paths or URLs and
passes peer identifiers as bounded argv. The existing store verifies chunks,
resumes partial downloads and enforces quota. Transfer has a ten-minute bound;
registry synchronization has a separate one-minute bound. The helper rechecks
fresh finalized assignment after transfer, so stale or revoked authority cannot
produce a successful current-catalog result. Cache bytes may remain on failure;
this never creates admission, spending authority, sharing consent or a job.
Revocation still must be enforced at every execution boundary. This source
increment does not solve governed assignment rotation or paid transfer rewards.

## Verified range snapshots — 2026-10-29

A hostile local file replacement between verification and a range read must not
cause unverified bytes to be served. Range responses now slice a bounded immutable
whole-chunk snapshot verified under the existing content-hash domain. The cache
holds at most four chunks/16 MiB. File metadata changes invalidate entries; a hit
still serves only previously verified bytes, never newly read unverified bytes.
Corruption is quarantined as before. Inventory/custody checks continue to verify
disk contents; cached availability is not durable custody evidence. Tests cover
same-size mutation, replacement, missing content and symlinks after a warm cache.

## Finality refresh at a moving tip — 2026-10-29

Warm clients request their current head instead of requiring a not-yet-committed
next block. Only verified fresh headers and matching application proofs authorize
operations. Different witness response lengths are aligned to the common prefix;
proofs must come from its exact terminal height. A stale peer can delay progress,
but cannot roll back the durable head or authorize a longer unwitnessed suffix.
Conflicting valid hashes within the shared prefix continue to latch durable
conflict. No initial checkpoint, trust window or independent-source requirement
is relaxed. Signed synthetic-header checks exercise mismatched tips and repeated
current-head verification; installed real-engine checks are separately recorded.

## Payer versus observer proof separation — 2026-10-29

A funded provider/reviewer is not the payer. Bundle schema 3 carries a separate
payer account proof, while local state projection continues to authenticate the
observer. Execution and role starts bind the payer proof to the funded payer;
role signing separately verifies the local participant's account. Proof swapping,
missing data and authentic proofs for another key cannot authorize work. Both
proofs bind to the same witnessed height/root; no balance is inferred from an
advertisement or cached display. Legacy fallback is still subject to exact-key
verification, and older clients fail closed on schema 3. Candidate client/query
service upgrades preserve existing identities, checkpoints and durable holds.

## Ambiguous provider start submission — 2026-10-29

A lost acknowledgment can follow an accepted transaction. The provider now waits
for and independently verifies its exact signed start even if all submit replies
fail, retrying identical bytes within the existing deadline. It cannot execute
from acknowledgment, timeout or cached balance. Changed starts, a different
participant sequence and stale/conflicting proofs still reject. Execution claims
remain one-use and crash recovery cannot reset them. No ordered-state rule changes.

## Lost provider-result submission — 2026-10-29

Persist the validated transcript artifact and exact signed result atomically
before network submission. Reject changed bytes for either half and retain the
same one-use execution tombstone. Retry requires fresh finalized funding, local
provider identity, exact start nonce, signature and transcript commitment through
the existing completion validator. No network reply can create a new execution,
sequence or signature. A rotating bounded worker retries at most one completion
for five seconds per tick, including after restart. Closed, conflicting, stale or
expired state blocks retries. Existing evidence-only history is preserved without
manufacturing missing signatures. Result records share the 1,024-entry bound.

## Assignment substitution and authority across rotation — 2026-10-29

An untrusted publisher cannot select committee members or model/runtime bytes:
application v5 requires the exact hash already approved by delayed quorum
governance, matching network/policy and the next epoch. Governance updates take
effect before assignment publication and new funding, closing the activation-block
race. An unavailable or malformed replacement stops new work instead of retaining
obsolete funding authority. Reservation rules v4 commit immutable assignment
history; existing funded decisions use their original assignment, not whichever
committee is current. Historical proof verification binds the assignment hash to
the authenticated reservation. New funding requires the current-assignment proof
and enabled policy, never a history leaf. Invalid publication/replay cannot alter
balances, sequences, or history. Legacy versions reject the new route/rules.
Bounded retained history is explicit; lifetime archival recovery remains open.

## Daemon authority confusion during retirement/rotation — 2026-10-29

Profile-pinned rule selection prevents a proof server from selecting old or new
semantics. Start/admission capabilities carry the selected rules into result
signing; a successor cannot switch them. Fresh current policy controls only new
funding. Authenticated per-hold assignment history controls existing roles and
result verification, even while replacement bytes are unavailable or the policy
is retired. Persist immutable assignment bytes with each closed reservation
before retiring its watch so late delivery cannot borrow a new committee/model.
Missing or conflicting history rejects; no current assignment fallback is allowed
for a different funded hash. This integration does not reset finality trust,
weaken witness/freshness checks or bypass explicit model/runtime admission.

### Governed registry replacement (ADR 0066, candidate source)

An attacker may relay a policy with substituted validators/quorum, replay an old
model approval, omit approved replacement bytes, switch the network namespace or
try to elevate a registry publisher into approval authority. Application v6 binds
the exact registry digest in the quorum-delayed assignment; kind-4 publication
checks canonical bounded bytes, scope and active approval. New funding fails
closed until bytes are present. Immutable kind-6 proofs retain old policies;
clients must select the matching current policy for new admission and must not
reuse old-policy votes. Owner validation opt-in is excluded from the governed
payload and cannot be enabled remotely. Legacy rules reject extended assignment
authority. Old funded holds preserve original authority and balances. Public
client capability selection remains disabled for these rules pending integration.

### Registry client projection and history isolation (ADR 0067)

A malicious finality peer may omit registry bytes, substitute historical policy
inclusion or mix heights. A registry peer may replay original validator votes
under a new committee or reuse nonce/conflict records across namespaces. Verify
the registry digest against the authenticated current assignment at the same
fresh root/height; absence is unavailability, never permission to spend. Keep
original funded authority for drain controls. Partition persistent records by
exact policy ID, retain immutable conflicts and reject namespace/network changes.
The configured policy remains the startup pin; persisted vote data cannot select
a new authority. Preserve owner-local validation opt-in and global history bounds.
Do not expose profile selection until runtime and daemon apply the same authority.

### Runtime broker registry courier (ADR 0068)

A compromised daemon could supply a fabricated registry, replay a retired policy,
submit mixed-height proofs, flood local proof frames or try to reset the broker
to an old checkpoint. The broker independently checks the pinned checkpoint,
signed quorum headers and exact current assignment/registry proofs using separate
owner-protected durable trust. Observed valid conflicts latch; cached proof bytes
cannot override a newer head. Header count, proof-frame size and the existing
single admission slot bound work. Proof control messages cannot launch inference.
The broker retains AF_UNIX-only access and cannot read node keys/state. Local
proof delivery does not establish independent witness operators. Owner consent,
model safety and ordinary request bounds remain separate checks.

### Resumable broker proof relay (ADR 0069)

A malicious peer can delay, truncate or disagree with a witness; a compromised
daemon can lie about fetch progress or mix proofs. Treat returned heights and
source selection as availability hints only. Keep conflicting signed headers
intact for the broker's durable checks, match proofs to the shortest shared batch,
and reject mismatched checkpoints, out-of-scope responses and oversized controls.
Interrupted or stale batches cannot install current authority, although verified
header progress persists. Retry from the broker's head without deleting state.
Bound each cycle and use the existing admission slot so relaying cannot create an
unbounded queue or turn proof controls into worker launches.

### Historical funded runtime authority (ADR 0070)

A peer or compromised daemon may substitute a new committee, replay an old model
policy for new work, replace a funded job/prompt, claim another executor's role,
or reuse a closed/cancelled/expired reservation. Authenticate the original
assignment and registry digest from the live reservation at one fresh finalized
root, bind exact line/executor/start nonce/job and enforce each role's lifecycle.
Missing historical registry bytes fail closed. Historical observations do not
bypass certificates, prompt commitment, installed runtime, owner consent or
one-shot execution journals. Current retirement may drain old funded work but
cannot resurrect settled reservations or authorize additional funded jobs.

### Broker funded request replay and scope (ADR 0071)

A daemon may replay a funded start under a new local job ID, change prompt/token
cap, attach a current-policy certificate to historical work, or mix a proof-control
profile with stale execution configuration. Recompute the actual request's job
commitment, independently verify the original registry/certificate and live role,
reload owner configuration, then atomically tombstone intent/work ID immediately
before spawning. Reopen, changed nonce, local job ID or interrupted setup cannot
clear that tombstone. Keep owner sharing/resource limits, installed CPU generation,
64-KiB frames and worker evidence stripping. Missing/future schema or exhausted
history denies work; no replay fallback or node-key access is added.

The same-application profile-repin case additionally uses an exclusive durable
marker under `/var/lib/dainet-runtime/execution-history/<application genesis>/`,
shared across profile verifier directories. Persist it before worker launch so
repinning a checkpoint cannot clear execution history. A failed marker write
denies work and retains the verifier tombstone; only explicit owner-controlled
state recovery can replace this root-owned history.

### Funded handoff and proof-update races (ADR 0072)

Reject local hints containing substituted proofs, certificates, fingerprints or
another executor. Authenticate actual prompt/job and original funded authority
from fresh paired peer data. Historical certificate lookup must not temporarily
switch shared current registry policy. Serialize normal broker updates through
its first execution response, target the daemon's verified head and retain both
verifiers' conflict/clock checks. Bounded catch-up failures deny setup, never reset
trust or relax spent-start tombstones. Distinct peers do not establish independent
operators; the root broker independently rechecks its own pinned state.

### Startup registry fallback and mixed history pages (ADR 0073)

For rules 5, fail all current admission reads/writes when the trusted finalized
projection is stale, retired, absent or foreign. Never use the last successful
selection as fallback. Bind each certificate to one resolved policy/record pair.
Obtain CLI signing policy from authenticated local control and request every peer
page with its exact digest; later rotation rejects old-policy ingestion. Retained
public histories can be served after retirement, but a peer-supplied digest is
only a read selector. It cannot enable local validation, change current authority,
authorize funded execution or import records into historical authority. Root
runtime verification remains independent of the daemon's protected projection.

### Historical recovery truncation and partial admission (ADR 0074)

Only a fresh funded verifier result supplies historical recovery authority.
Untrusted pages must preserve exact root/digest request, stable total, canonical
encoding, unique bounded records and offset progress. Discard partial sequences;
validate every signature and manifest relationship before an atomic record batch.
A final nonce/capacity failure must not leave a preceding quorum admitted. Never
switch current policy during import, and never discard retained revocations when
merging a peer's subset. Bound peers/pages/bytes/time; peer history can be unavailable
or incomplete and is not proof of absence of unknown revocations. Recheck the
original certificate and current funded scope at the independently pinned broker.

### Rules-5 activation and profile downgrade (ADR 0075)

Require explicit schema 4 in the independently pinned profile, an initial registry
pin, distinct authenticated finality peers and no web query sources. Preserve
older schema bytes and fingerprints. Never infer rules 5 from supplied proofs,
bootstrap responses or registry records. First join must retain private identity
paths and disable contribution/validation until the owner opts in. The governed
registry callback and broker verifier must be engaged by the same explicit rules
selection; unsupported profile versions fail instead of using legacy authority.

### Management projection compatibility and retirement (ADR 0076)

Accept only explicit bounded registry/history fields in protected finalized
snapshots. Validate canonical current registry/assignment scope and original
funded assignment bindings before display. An inactive policy must not hide a
finalized account or old hold; retain policy_enabled=false and spendable=false.
The display projection remains distinct from proof-based spend/execution rights.

### Advisory quote reuse versus payer authorization (ADR 0077)

A fresh protected projection can choose a quote specification; it cannot authorize
a debit. Require every payee's signed exact terms, current preview checks and new
independently verified proofs at payer signing. Missing/conflicted/stale projections
may trigger only a bounded refresh and otherwise deny the quote. Courier caching
retains only a broker-accepted pinned checkpoint, never current authority or height;
all paired successor/current proofs are still independently verified. Keep service
concurrency/size limits. Diagnostic events contain phases/durations, no user payloads.

### Equivalent quorum certificate amplification (2026-10-30, ADR 0078)

A participant can resubmit a valid decision with a different quorum subset. Treating
certificate byte differences as verdict equivocation lets ordinary asynchronous
aggregation, or an adversary, force false disputes and indefinite-until-expiry holds.
Rules 6 must validate every alternate certificate fully, then make identical complete
decisions idempotent while retaining the first certificate's payout set and deadline.
This must not admit forged voters, reward additional subsets, suppress differing
signed decisions, or reinterpret existing rules-5 commitments. Installed rules-5
failures stay visible; the new rule needs explicit application/profile selection.

### Desktop update substitution and privilege escalation (2026-11-05, ADR 0079)

Downloaded updates are untrusted until their detached checksum signature validates
under the administrator-owned release keyring. Never accept a download's own key,
caller-selected installer command, package name or downgrade. Snapshot bounded
regular user-owned files through directory descriptors with no symlink traversal
before signature verification or package parsing. Bind confirmation to installed
version, exact package bytes and keyring digest; repeat checks before installation.
Use a separate Polkit action and a fixed systemd worker. An interrupted GUI cannot
interrupt a package transaction. Preserve identities, configurations, network pins
and accounting state; do not infer successful installation from service launch.
Deterministic package mtimes must not preserve stale executable bytecode after an
authenticated same-size source update. Refresh only protected package caches and
use checked-hash invalidation; reject symlinks and unexpected cache entries.

### Local replay compaction (2026-11-05, ADR 0080)

A checkpoint can omit a spent sequence, a conflict or an old funded authority and
thereby re-enable work after restart. Restore the complete canonical state against
the retained expected application root, including reconstructed used-work indexes,
and recheck supply conservation. Compaction and prefix removal must be one durable
transaction with a stale-writer check. Retain recent proof-serving state and a
chained audit commitment; report unavailable historical payloads explicitly.
Local root equality detects corruption but does not authenticate a malicious
owner's database. Never accept these files as peer authorization, repin a client,
or extend an expired trust period merely because a local checkpoint parses.

Archive recovery must bind an independently supplied genesis, height and state
root, not trust metadata selected by the archive. Bound each frame before
allocation, replay every retained block, check the complete checksum and reject
trailing bytes. A late failure must roll back inserted rows and publish no output.
Use private temporary files, reject input links/nonregular files and existing
destinations, checkpoint the WAL and verify a fresh reopen before publication.
Application recovery does not replace consensus anti-double-sign state; operators
must coordinate engine recovery separately and preserve client journals.

### Client header archive retirement (2026-11-06, ADR 0081)

Retiring a header still referenced by a prepared start can break result recovery;
dropping work tombstones can authorize replay. Preserve referenced immutable header
hashes while bounding raw-header and local-seal archives. Advance the retention
floor monotonically only behind a verified identity-signed restart seal. Protect
the original pin, latest seals, clock floor and conflicting-header latch with
database constraints. An expired or conflicting head must still fail before any
pruning. No network message may select the local signing identity or reset trust.

### Versioned terminal-work retirement (ADR 0082, development)

An arbitrary old intent/work ID can be replayed after its tombstone is removed.
New opt-in rules must derive both from the signed payer sequence and exact scope;
legacy rules must retain their original tombstones. Removing a zero account must
not reset its sequence: recreate only with a height-derived floor strictly above
every possible previous committed or one-ahead signed sequence. Prune only at
block boundaries with no retained obligations, and preserve positive balances.
Retired conflicts and terminal records contribute to an audit commitment; exact
evidence requires archived payloads. Do not accept a missing hold as proof that
runtime work is authorized, or use this feature to clear a client conflict latch.
An absent retired hold must not be reported as never funded or as a zero charge.
For rules 7, that reconciliation requires inclusion of the payer account and an
unconsumed original sequence; absence of the account cannot supply this evidence.
An ambiguous historical outcome remains pending authenticated archive recovery.

### Local signed-work retirement (ADR 0083, development)

Deleting a signed start or execution tombstone can replay work unless its scope
is permanently unusable under the currently authenticated rules. Permit only
scope-derived rules-7 work with a current terminal proof or post-deadline absence;
archive exact removed rows and proof atomically with a locally signed audit chain.
Never treat the absence case as an accounting outcome. The broker validates
independently of node state. Fetch hints are bounded and confer no authority.
Original pin, conflicts and clock floors survive every retirement and restart.
Broker execution markers additionally span profiles. Persist and fsync a verified
application-wide ancestor before deleting markers, under an application lock.
Require every admission to authenticate that ancestor; an unrelated initial pin
must fail even if it can authenticate an old funded proof. Retain a signed cleanup
outbox until matching marker deletion is durable, so interruption cannot lose the
cleanup obligation. Exported local archives require an independently supplied
local key and original pin and never authorize a trust reset or payout.

Scheduler retention must independently preserve pending requester outcomes and
prevent stale asynchronous writes from recreating archived work. For explicitly
enabled rules 7, require registered scope-derived funding for settlement writes;
reject new scopes whose deadline is behind the durable retirement floor. Archive
only terminal scopes after their final deadline and retention grace, with exact
rows and proof captured before deletion. Local audit signatures are not finality.

Expired trust recovery (ADR 0085) requires an explicitly approved, independently
authenticated fresh checkpoint. Peer agreement cannot supply that approval.
Quarantine signed progress while verifying backward hash ancestry to the exact
old verified head. Preserve clock, pin, conflict and work records; activation
requires the entire bridge, fresh target and an unchanged original journal head.
Never backdate a trust decision or clear a conflict. Broker recovery independently
proves its execution ancestor; a node's recovery cannot grant broker execution.

Recovery controls must not let a compromised node select the broker's new trust.
Purpose-5 approval/discard require UID 0 from the accepted Unix socket credentials;
worker UID arguments and request fields are not caller credentials. A protected,
locally signed approval binds profile, exact old/new hashes, execution floor and
random approval ID. Header couriers may only advance that approval. Reject mixed
worker/control fields, oversized batches, stale IDs, unsigned/tampered files and
changed floors. Fsync approval before publication; retain it through interrupted
activation until the fresh journal proves the protected floor. Forward registry
updates pause while this approval is pending. Preserve execution markers.

A header-only recovery query is bounded separately (at most four historical
headers, no application watches). It cannot authorize work or change trust. It
must serve independently of retained application proofs or the old profile's
checkpoint RPC availability. The courier uses three-header batches to fit both
witnesses within the existing two-MiB control-frame limit. Management previews
are bounded and never approve automatically; approval compares exact old trust
and configuration revision. Historical peers can deny service or withhold the
bridge, but cannot bypass ancestry or authorize a replacement checkpoint.

### Trained CUDA runtime and device allocation (ADR 0086, development)

A detected GPU is not an owner grant. Bind explicit full-device allocation to its
UUID as well as index, recheck both before execution, reject partial VRAM grants,
and serialize DAInet jobs per device with a protected lock. A changed driver/device
or missing telemetry must fail closed. Close the worker device cgroup except the
selected GPU and necessary NVIDIA control nodes; preserve no-network, filesystem,
CPU, system-RAM, output, temperature and deadline restrictions. Do not claim that
this isolates unrelated host applications' VRAM or guarantees free capacity.

Separate the trained CUDA runtime/model identity, worker and environment from the
existing CPU paid-work commitment. GPU output does not authorize payment under a
CPU assignment, and a CUDA installation cannot silently replace that CPU runtime.
Verify every downloaded dependency hash before offline installation/activation;
retain bounded size/progress and reject changed plans, unsafe paths, partial files
and replacement device identity. Driver installation remains outside this helper.

### Uncharged local activity retention (ADR 0087, development)

Only terminal, expired local jobs with zero budget/units and no signed receipt may
leave the live activity tables. Archive exact job/event bytes under the existing
node identity before deleting in one transaction; verify the retained signed chain
on restart and export. Preserve all private paid evidence and active operations.
A persistent clock floor rejects rollback/stale admission. A local history export
cannot authorize execution, issue credit, reset public trust or restore a balance.

## Bounded advisory quote retries — 2026-11-06

A lost transport reply must not create a different intent, reprice a request or
fund work. Retry at most three times with the same signed envelope and exact
request bytes; retain the existing peer timeouts and concurrency limits. Each
retry rechecks envelope validity. Stop on any received successful reply and
validate its signer/content without retrying malformed signed data. Advisory
role-unavailable responses may be retried within the same bound; no error text
from a peer enters a log or becomes authority. Cap the entire peer-quote phase
at 30 seconds. Approval and fresh finalized funding verification remain separate.

## Explicit discovery replay epochs (ADR 0089, development)

Only the newly pinned profile 7 admits domain-separated v2 capability envelopes.
Require kind 1, canonical encoding/signatures, expiry within both 60 seconds and
the authenticated five-minute epoch, and that epoch equal the receiver's current
one. Never expire a legacy sequence floor. The separate replay journal binds its
owner and monotonic clock, atomically archives the preceding epoch's count/digest
and clears only already-invalid epoch state. Retain nonce/sequence/capacity checks,
32 signed aggregate archives and fail-closed rollback/stale-writer checks. An
archive is routing telemetry, not proof of ML work, independent identities or
payment. Old profiles cannot accept v2 records through another DHT namespace.
Concurrent identity churn can exhaust current capacity; the bound prevents a
permanent lifetime lockout, not all Sybil denial of service. No public default or
exposure changes follow from this source feature.

## Typed funded transfer evidence (ADR 0090, development)

An authenticated receipt alone is insufficient evidence of useful delivery. Bind
the exact paying destination, distinct provider, manifest and sorted unique chunk
digests/lengths to a separate job domain. Check content with bounded streaming
hashes and exact offsets before acknowledging; reject truncated, oversized,
reordered, duplicated or corrupt chunks. Bind the acknowledgment signature to the
finalized intent/work ID/start nonce; do not count retries or network overhead.
An untrusted reservation supplied to an evidence validator is not a finalized
proof. Fresh independent verifier state, model admission, owner policy, durable
one-use admission and assigned review/adjudication remain separate requirements.
No new service execution is enabled by the evidence library.

A paying recipient and provider can collude or deliberately purchase another
copy. Distinct keys do not establish independence or useful external demand.
Service transfers redistribute only an explicitly approved finite hold; this
mechanism cannot authorize a subsidy, minting, reputation credit or a private
receipt import. Custody cannot derive persistence or unpredictable challenges
from a delivery acknowledgment.

Transfer authorization additionally verifies the original funded registry policy
under the durable finalized head and merges admission records with preserved local
history. Reject an old admission certificate after a locally retained revocation.
Consume a one-use runtime tombstone before exposing a short-lived transfer grant;
failed network execution cannot restore it. Result signatures require that exact
admission and recipient acknowledgment, are sequence-exclusive with starts,
funding and cancellation, and persist before publication. Finality/clock rollback,
changed start nonces and changed jobs reject. Library grants do not replace local
owner allocation, pause checks, per-peer bandwidth limits or durable transfer
receipt recovery. Those daemon boundaries must be wired before enabling traffic.

Transfer integration must reject inference/transfer cross-decoding before work or
payment. Quote v3 binds exact byte units and the recipient; absent transfer prices
must reject before model disk work. Committee verification validates recipient
attestation under fresh original funding/admission proofs before consuming its
one-use opportunity. It cannot prove external demand or physical operator
independence. A separate bounded range session must bind its authenticated payer,
intent and finalized start nonce and recheck grant freshness, pause and current
funding on every range. Interrupted execution cannot automatically reacquire the
grant. Immutable scoped receipt storage must precede acknowledgment; recovery
only publishes the same receipt/result. Preserve these rows until authenticated
terminal retirement. Replay may return existing bytes, never new paid units.

A live transfer continuation must authenticate fresh original funding, start and
registry state, match its durable admission, and retain the original header-age
limit. Never revive an expired or dropped grant. Continuation cannot extend the
owner's absolute execution deadline or byte allowance. Network proof preparation
must not hold the session mutex; range handlers still reject expired authority
while preparation runs. Receipt publication remains independently recoverable.

Funded custody must not interpret a transfer receipt or an initial lease offer
as proof of persistence. Bind every challenge/response/acknowledgment to the exact
job, intent, provider start, funded witness and witness start, round and fresh
unpredictable nonce. Verify actual complete selected chunk bytes before the
witness acknowledges them. Three distinct rounds must span the full declared
lease under wall and monotonic checks; late, repeated or backdated challenges
must fail. Authenticate the exact original manifest and registry authority.
Never authorize work solely from a signed transcript. Provider and witnesses
need fresh finalized funding/start proofs and durable one-use admission first.
Local cache leases, owner limits and revocation checks apply throughout. Quorum
payment and disputes remain separate from physical independence and outsourced
response assumptions; finite payer spending is not an issuance mechanism.

Custody witness history must be saved with its exact matching decision before
publication and retained through authenticated terminal retirement. Restart may
retransmit saved evidence but cannot recreate a timed observer. Historical
adjudication verifies original funded starts, full round signatures, exact units,
and a distinct assigned reviewer quorum; unavailable transcripts do not become
acceptance or rejection evidence. Provider challenges use current original
funding/registry proofs and exact assigned witness starts. Each witness gets three
ordered rounds, same-round retries cannot replace the challenge nonce, and total
range bytes per round (including retries) cannot exceed twice the selected chunk.

Custody proof preparation must not block the bounded peer request handler. A
pending challenge queue is limited to 16 assigned witnesses, one ordered round
per witness. Repeated polling retains the exact nonce and signed issue deadline.
An empty pending response confers no sample authority; only the live verifier
worker can produce an answer after fresh original proofs and exact witness start
verification. Cached answers still require live authority, owner limits and
unexpired challenge time. No restart recovery of pending challenges is permitted.

Public work handlers use a separate bounded four-task pool with an eight-second
preparation deadline; dead response channels are discarded before processing.
This prevents a slow first-contact proof refresh from serially blocking all
sample/transfer traffic. Transport peer rate/bandwidth limits, typed authorization,
durable transaction serialization and owner execution capacity remain separate
and unchanged. The handler pool does not grant four execution slots. Timeouts
retain already durable exact transactions; retries never mint new authority.

Public volunteer cache repair must never reuse private custody grants, demand
rewards or ledger imports. Only owner-configured roots and current fresh governed
admission permit read-only repair. Recheck admission, revocation and allocation
between bounded ranges and after network waits; stale/conflicting finality stops
repair. Count all received retry/corrupt bytes against the cycle budget, retain
only hash-verified complete chunks, and share the content execution capacity with
paid content work. Signed advertisements cannot establish possession, independent
replicas or payment. Owner-local repair cannot spend automatically or create
public credit. Configuration changes require reviewed owner consent.


Concurrent governed assignments must not turn a historical funding proof into
new-work authority. Rules 8 must select an exact current policy slot, require its
matching enabled governance approval and registry, and retain monotonically
advancing slot epochs even after disablement. Every old funded obligation retains
its original assignment/committee/registry; changes to another slot confer no
rights over it. The canonical bounded catalog must survive checkpoint/restart and
terminal retirement without dropping current authority or reviving old grants.
Client activation is separately versioned; legacy profiles must reject new rules.

Typed service grants retain their original rules selector; renewal cannot switch
proof schemes or reuse an old admission under another profile. Catalog transport
may decode assignment policy hints only to route proof reads. Such hints cannot
activate a slot, authenticate membership or authorize funded execution; clients
must bind every fetched proof to the same pinned root and original reservation.

Concurrent paid runtime requests carry an explicit policy selector only under
rules 8. A daemon cannot authorize another slot by changing this selector: the
broker independently binds it to the funded assignment, exact committed prompt,
role, executor, nonce, registry, finalized root and durable admission journal.
Legacy profiles reject this additive selector instead of silently accepting it.

A model root is a lookup key, not registry authority. Current multi-slot record
reads must bind that exact root to fresh enabled catalog slots and reject
conflicting registry digests across matching slots. Preserved signed historical
records continue under explicit funded authority; they cannot activate a current
model after governance retirement or catalog freshness loss.

ADR 0093 broker continuation: rules-8 registry control messages carry the complete
bounded catalog index and current assignment/policy/registry proofs, under the
existing 2 MiB local control limit. The unprivileged courier fetches pages of at
most eight slots at the exact source height; its decoding and root checks are
routing checks only. The broker independently verifies every slot against its
own durable fresh witnessed head and the complete index before caching authority.
Model lookup rejects missing, disabled or conflicting registry authority. Partial
updates and stale caches grant nothing. Legacy messages retain empty additive
fields. Funded execution continues using original funded proofs independently of
current model selection. No control proofs are sent to model workers.

ADR 0093 synchronization correction: the first actual multi-service peer run
exposed repeated catalog refresh work inside existing admission deadlines. For
catalogs of at most eight slots, previously discovered policy IDs may be included
as bounded query hints in the next paired finality request. Fresh inline proofs
must cover the new authenticated complete index exactly before reuse; additions
or missing entries fall back to paging. The default slot reuses identical source
proof bytes. Broker verification remains independent and complete. This removes
a redundant network round without extending deadlines or granting authority to
cached IDs, partial catalogs or peer claims.

ADR 0093 atomic publication: paired finality and complete catalog verification
must finish before one atomic public-finality projection publishes balances,
historical reservations and the complete current catalog. The separate catalog
file is only a bounded routing cache. Readers cannot combine heights from two
files. A previously published internally consistent projection retains the
existing freshness/status checks; fresh signing/execution still independently
verifies current proofs. Conflicts remain durable and fail closed. This corrects
the second live campaign's inconsistent-head read failures without extending
owner execution limits, granting new admissions or dropping failed history.

### Finite funded custody coordination (ADR 0094; source development)

Automatic renewal must not become unrestricted spending authority. Immutable
owner-reviewed terms bind network/pin/assignment, payer, exact chunks, allowed
provider keys, finite attempts, expiry and debit ceilings. Atomic request/budget
insertion prevents crash and concurrent-worker duplication. Refunds do not
replenish approval. Stop and attempt creation serialize in the same journal;
network or assignment rotation cannot widen consent. Retained clock floors reject
rollback. Quotes and fresh governed proofs remain mandatory and each real lease
uses the existing one-use custody grants and quorum decision. Stale hints, demand
spam, Sybil keys and a cached manifest establish no independent replica. Cache
placement requires the recipient owner's existing opt-in and resource controls.
Cancellation can only prevent charging according to the existing settled rules;
stopping a plan cannot erase already funded work or historical obligations.

Custody proof reuse is bounded to one recent in-process synchronized bundle and
two monotonic seconds, keyed by directory, account and pinned profile. Reuse is
only a transport optimization: the durable verifier checks the current head,
proof membership, wall/monotonic freshness and conflicts again before any grant
renewal or sample. Changed heads/missing watches fall back to peer synchronization;
no stale-head acceptance or sample deadline extension is permitted.

Consent retirement must not reset finite budgets. Archive only terminal policies
after their five-minute confirmation window, retaining a global owner-bound clock
floor checked at every approval and attempt. Old confirmations then fail expiry
or clock-floor checks even when their active rows are gone. Signed chained audit
batches preserve terms, allocated ceilings and attempt summaries; archival grants
no execution/finality authority. Never retire unresolved requests or delete their
settlement evidence as a side effect of consent-history maintenance.

Prepared custody batches retain one durable verifier handle only while holding
the existing finality synchronization lock. Reuse does not cache authorization:
each grant, sample and signature still checks transactional current-head,
freshness, conflict and one-use state. No verifier handle crosses an unlocked
network submission or relaxes the timed custody challenge bounds.

Custody range transport retries retain the original challenge, offset and sample
deadline. Consumer state advances only after a verified response. The existing
provider byte budget charges lost replies too; retries cannot recreate a grant,
reset a timed round or obtain more than the existing twice-chunk serving ceiling.

### Funded model-validation scope (ADR 0095; not enabled)

Validation is a distinct typed service bound to an exact signed proposal and
installed adapter, not ordinary inference or an admission certificate. Reject
proposer execution/review, self-work and cross-network/job/policy substitution.
The planned broker path must independently verify the proposal and fresh original
funding, enforce owner validation consent and one-use execution, and run only the
fixed existing adapter. Payments and registry votes remain separate authorities;
neither a quoted unit nor a copied successful transcript proves computation.

Finality transport sources may construct at most four admitted responses
concurrently, matching ingress. Closed reply receivers cancel RPC construction;
a seven-second service ceiling bounds abandoned work. Existing eight-entry queue,
per-peer limits, bounded RPC/frame parsing and independent client proof/trust
verification remain mandatory. Service shutdown aborts outstanding builders.

A custody provider waiting for local capacity holds no execution/start authority.
Its wait is bounded to 30 seconds and observes owner pause; after acquiring the
same single permit it must recheck owner consent and pending funding before
publishing a start. Cancellation/timeout drops its queued permit request. This
does not increase concurrent work, reset a dispatch tombstone, extend a custody
sample deadline or make unpaid cache placement a funded contribution.

The explicit purpose-6 validation broker route now rejects supplied proof hints
at daemon ingress, independently verifies its historical reservation/assignment
and signed proposal against the original registry, and binds the installed
unchanged CPU adapter. Owner sharing and validation opt-in are required even for
a funded contributor; political validator membership is not substituted for that
consent. Exact proposal/model/suite checks precede existing one-use admission and
proofs are removed before the isolated worker. A completed transcript cannot by
itself authorize payment or publish a registry vote; peer settlement integration
remains separate and incomplete.

Paid-validation service integration must keep proposed-model validation separate
from admitted-model inference. Exact proposal signatures and current governed
authority are required for new quotes; original funded authority is required for
execution. Review/adjudication must launch their own one-use broker run and compare
normalized results before signing. Evidence parsing or a favorable verdict alone
is not executed work. Canonical provider transcript commitments remain bound even
when reviewers use different local job IDs/timings; mismatches bind a deterministic
independently computed result. No paid decision changes registry admission.

Validation price edits cannot turn on proposed-model execution. Separate owner
consent is revision-bound, requires rules 8 when enabling, and preserves profile,
registry membership, sharing and allocation. New version-5 quote bounds are
4,096 bytes plus at most 16 request-wrapper bytes; older versions keep their
existing specification limits. The result signer requires the exact durable
runtime admission and finalized start, rejects zero/conflicting digests and
preserves signed bytes across restart. A digest remains a provider claim until
independent execution and funded quorum review. Default-Cancel desktop approval
shows proposal, proposer, provider, maximum debit, fees and the possibility of
paying for a completed negative verdict. Candidate tests are not independent
security review or proof of public readiness.

Lifetime account totals are committed by consensus alongside balances.
A recent local receipt list, provider claim or expired-reservation archive cannot
supply a lifetime value. New totals-enabled genesis/profile selection is explicit;
legacy journals and state roots remain unchanged. Allocation plus settled receipts
must equal available plus reserved plus settled spending for every account.
Refund counters cannot add spendable value. Lifetime counters use canonical fixed
16-byte unsigned encoding and checked arithmetic; display uses decimal strings.
Terminal-history retirement must not remove nonzero economic totals; only accounts
with entirely zero economic history may retire under the existing sequence-floor
rules. Economically used identities retain the existing 4,096-account bound.
Present-account totals are mandatory in the new profile; only verified account
absence permits all-zero totals. No execution authorization changes follow from
these reporting fields.

Application 10 explicitly retains the already-funded Control/Review/Adjudicate
routes across policy retirement. Account reporting must not accidentally disable
start, completion, review or refund authority for existing holds. The first
local integration run exposed the missing version-range entry; it was corrected
and covered by a start/replay/completion/retirement regression.

Planned paid pipeline work (ADR 0097) must separate whole-parent correctness
from correctness of one purchased stage on an explicit input. A malicious stage
one can poison activations; stage-two agreement alone cannot validate that
predecessor. The parent controller must retain verified dependencies and stop
on rejected/incomplete work. Finite owner ceilings must be consumed atomically
and never restored by refunds or restart. Local hybrid work cannot receive a
self-payment. Stage providers/payer cannot judge the parent. All activation bytes,
prefixes, prompts, frames and token counts are bounded and canonically committed.
Only an exact admitted fixed adapter may execute; scope parsing alone enables no
worker, contribution or reward. Runtime IDs and existing persisted models remain
unchanged. Current public pipeline execution remains rejected until integration.

ADR 0097 local broker continuation: purpose 7 now prepares independently verified
original funded stage proofs, binds the local executor, recovers the admitted
model certificate and repeats exact stage/model/adapter checks in the broker.
Explicit separate pipeline prices are required in addition to sharing and owner
resource permission; neither old inference prices nor structural transcripts
enable this path. The isolated worker receives the bounded stage input with
authority fields cleared, after durable one-use admission. A missing certificate,
wrong parent/stage/nonce, stale head or repeated admission fails closed. Price
withdrawal, resource changes and profile changes stop local execution. Paid
peer quotes/dispatch, result signing, parent coordination and GUI remain pending.
Synthetic signed-header checks are not actual worker execution evidence.

Pipeline parent persistence must resist duplicate concurrent allocators, restart,
clock rollback, forged outcome JSON, unproven predecessor transcripts and
refund-based budget reset. Schema 9 stores immutable consent/stage identities
and monotonic allocation/stop state, then retires only fully expired/terminal
parents through owner-signed bounded archives and the shared monotonic owner
clock. Exported history grants no authority. Paid progression requires exact closed
funding and accepted evidence, not a caller's boolean. Local hybrid completion
cannot finalize a paid stage. Missing completion remains pending; cancellation
stops later allocation and preserves ordinary funded refund handling. Parent
history is capped rather than deleted or reused. New quote/dispatch bounds are
version-specific at admission; migration copies old records and reinstalls
settlement scope guards in the same transaction.

ADR 0097 service integration reserves peer operation 72 and signed envelope kind
26 for version-6 stage dispatch. Provider evidence routing decodes only its
version before selecting the typed service parser; it must never interpret
opaque stage bytes using inference string/varint fields. Original funding,
selected executor, exact provider start and fresh independent broker admission
remain mandatory. Provider completion is saved before signature submission and
recovered without repeating computation. Review/adjudication execute the stage
independently; normalized semantic equality binds the accepted evidence.

Parent progression waits for both accepted finalized evidence and its saved
terminal outcome. Charge/refund summaries are copied atomically with ordinary
request completion so request-history retirement cannot erase parent accounting.
The GTK review explicitly approves future signed stage quotes within finite
ceilings, exposes the exact route, and states partial-failure charges and prompt/
activation disclosure. No initial preview reserves credits or executes a worker.
An expired/stopped parent cannot allocate another stage; existing funded work
retains normal cancellation and settlement behavior.

ADR 0098: an expired finite parent may leave the live activity table only after
all paid outcomes are terminal, its exact records have entered a signed archive
and the persistent global owner clock prevents replay of its original expiry.
Archive export grants no recovery of spending/runtime/finality authority. Parent
retirement and signature/head advancement must be atomic; concurrent or stale
writers cannot delete a newer consent or reset its budget. Private financial
conflicts have no corresponding expiry guarantee and must remain preserved.

ADR 0099: requester cancellation is a durable stop request, never evidence that
funds have been refunded. The public requester writes terminal accounting only
after fresh authenticated closure at a finalized height; cancellation cannot turn
an unaccepted result into accepted work or increase payout. The approved debit
remains an upper bound, and unreserved headroom is distinct from refunded funds.

## Operator enrollment, checkpoints and resource reserve

Operators authenticate the public enrollment records, both genesis files and the checkpoint height and block hash out of band. Substitution before participants compare those values can redirect a network. Profile creation checks the native header hash and application proofs of the approved work assignment and registry. The checkpoint trust period limits first join. An invited roster is part of the fingerprint distributed to joining users.

Public join starts with sharing disabled. Active execution checks available host memory against the owner's reserve on its policy timer and stops the worker if the reserve is crossed. Worker cgroup memory and swap limits bound its own usage between samples. Other host processes can still consume memory independently.

The open preview co-locates its four validator identities on the publishing server. Compromise or loss of that server affects all four. The public download origin mounts only the static release directory. Consensus RPC and application sockets stay local. The release key signs the checkpoint publisher delegation. A newer profile can select a block later than a witness's original checkpoint. Each responding witness must supply the owner's approved block, verified against the signed profile height, chain and hash before the normal finality checks.

## Windows and macOS guest launchers

The host account, QEMU installation and host launcher are trusted. The launchers
pin the SHA-512 of the base image. The seed is privileged first-boot code and is
part of the host package trust boundary. Its Public40 archive digest and inner
package signature are checked during packaging, and the guest installer verifies
the signed package again. The host packages currently lack platform publisher
signatures. An altered launcher or seed could replace these checks. Use a trusted
copy of the host package. Treat the writable VM disk and its backups as private
node credentials. The guest can reach services accessible through its NAT
network. The launcher configures no inbound port forwards, host filesystem
shares or GPU passthrough.
