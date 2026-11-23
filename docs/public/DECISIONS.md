# Public production decisions

## P-001 — Preserve the accepted private protocol

The owner approved the public/desktop extension on 2026-09-13. Retain POC model/identity IDs and existing journals; new production settlement has a separate genesis and domain. Do not convert provisional credits into globally final balances. Private and eventual public network profiles must remain distinguishable in the app and on the wire.

## P-002 — Separate management from authority

Use the existing Rust daemon as the source of truth. A native GTK/PyGObject app uses a versioned management contract. It runs unprivileged and never loads identity.key, API bearer tokens or SQLite journals. System-node administration uses a narrowly scoped, authenticated local privilege boundary; user-mode development uses the owner's socket. The GTK 3 baseline is available on all existing target distributions and on the inspected host. No remote web content is needed for the UI. References: https://www.gtk.org/docs/language-bindings/python and https://docs.gtk.org/gtk3/.

## P-003 — Settlement architecture remains a security gate

Public contributors may ultimately join without an identity allowlist; that does not confer validator or governance authority. Credits remain non-monetary and non-transferable unless separately authorized. Receipt verification, spend authorization, settlement proofs and validator-set verification have separate interfaces. Never invent a new consensus algorithm by adding a signature quorum to the current journal.

CometBFT is a candidate finality engine, not an adopted dependency or a solution to validator selection. Its safety depends on fewer than one third Byzantine voting power; validator admission/rotation still needs an independently defensible Sybil and collusion model. Reference: https://docs.cometbft.com/v0.38/spec/consensus/consensus. Membership scarcity, validator rotation, reward verification and dispute policy remain unresolved P02/P09/P12/P13 work. Public issuance/settlement must fail closed until these choices are implemented and tested. This does not block a local management GUI.

The proposed interface boundaries, escrow lifecycle, partition behavior, issuance constraints and adversarial acceptance cases are detailed in [TRUST_AND_SETTLEMENT_DESIGN.md](TRUST_AND_SETTLEMENT_DESIGN.md). This is a draft dependency analysis, not adoption of a consensus or economic mechanism.

## P-004 — Management changes and compatibility

Expose read-only snapshots and validated resource-policy previews first. Configuration changes carry an expected digest and are atomic; reject stale edits and immutable path/identity/network changes through resource controls. Classify changes as restart-required before applying. Pause/resume is live. No resource editor silently enables community sharing. Preserve the existing control wire version for additive commands with unchanged fields; publish a separate management schema version. Older daemons reject unsupported commands rather than implying success.

## P-005 — Desktop close behavior and local preferences

Default to an explicit close choice. A remembered preference is per-user and per-node, stored unprivileged with atomic replacement and private permissions. Closing with pause requires a successful live daemon acknowledgement and snapshot; unavailable service or denied authorization leaves the app open. A service restart can clear the live pause, which Settings explains. Closing an active inference window always explains cancellation. Background mode leaves the existing daemon state unchanged and does not enable sharing or start a service. System uninstall preserves per-user preferences. Tray integration is still pending: an absent notification area must never hide the only management controls (GTK guidance: https://docs.gtk.org/gtk3/class.StatusIcon.html).

## P-006 — Runtime setup is a separate local installation authority

The public-production request continues to authorize local installer/onboarding engineering. Keep credits non-monetary; no public servers or independent operators have been supplied. The rollout constraint and infrastructure inventory were requested while this independent work proceeds. No permissionless validator admission or financial mechanism is selected by default.

Installing pinned Python dependencies requires a distinct Polkit action from ongoing node management. Use a fixed systemd-managed installer, with user confirmation bound to the installed lock digest; no arbitrary executable/path/source input. Closing the GUI leaves installation running to avoid interrupting the package manager. Installer phase/status and durable completion are separate; a progress label cannot establish success. Exact network download size remains an explicit catalog dependency. This does not pass the public settlement or exposure gates.

## P-007 — Useful service credits and first contribution

The owner explicitly confirmed the proposed economics on 2026-09-13: reward
verified useful work at agreed prices, not watts, uptime or advertised resources;
joining and offering work require no balance; first earnings follow a funded
contribution. An optional capped sponsored allowance is separate from earned
credits. Bootstrap peers are replaceable introductions with no settlement or
scheduling authority. [CREDIT_POLICY.md](CREDIT_POLICY.md) defines the accepted
principles and remaining parameters. It does not authorize monetary assets or
silently select validator admission, consensus, subsidy supply or dispute powers.

Implement accurate private-account inspection and spending disclosure in the
independent desktop foundation now. Public reward issuance remains disabled
until its documented dependencies pass. Existing POC grants and journals keep
their original IDs and semantics; no migration or economic reinterpretation.

## P-008 — Reviewed local job and peer actions

Activity and Peers use bounded snapshots and fixed identifiers, never editable
command text. Job cancellation and local peer bans require a dialog naming the
target and their effect. The client rechecks current state after confirmation;
terminal jobs retain their actual terminal state, and changed peer ban state
requires a refresh. The existing daemon remains authoritative for races after
that read. A failed refresh disables actions until a successful refresh; actions
are also disabled during another management operation. No automatic background
authorization prompts are introduced.

Add only `job-status` to the existing helper allowlist, with the same strict job
ID bound as cancellation. No signed network object, persistent ID or credit
semantics change. Unban removes only the local ban and cannot override network
admission. The table labels peer compute information as an advertisement and
zero latency as an unavailable measurement rather than demonstrated performance.

The installed real-model test found a cancellation handoff race: the daemon
acknowledged cancellation before the broker had stopped its worker and removed
scratch files, so an immediate new request failed with `runtime_busy`. The broker
now allows one authenticated pending admission to wait at most three seconds for
exclusive capacity. The old worker retains the permit throughout cleanup; no
second worker starts concurrently. Timeout still reports `runtime_busy`. This
is a bounded local handoff, not an automatic retry or an unbounded scheduler queue.

## P-009 — Owner selected open contribution with community-approved validators

The owner explicitly selected this model on 2026-09-13. Contributor registration
and resource offers are open; validator membership requires approval by an
independent community quorum. Automatic permissionless validator entry is not
required for this release. Do not re-request this resolved choice.

Implement governed membership replacement and locally verifiable authority;
bootstrap operators, relays, a website and the release publisher have no special
validator powers. Independence is a disclosed community admission assumption,
not something inferred from key/IP counts or compute credits. The trust draft
now records these requirements. P02 still needs coherent finality, verification,
dispute and lifecycle rules; public activation and P14–P18 remain gated on actual
implementation, independent operators and evidence.
## P-010 — Executable governance rules before public authority

The owner's renewed instruction authorizes continuing all public production work;
the open-contribution/community-approved-validator choice remains settled. Add a
bounded canonical signed governance application as an executable P02 design.
Current validators sponsor proposals; admission/replacement requires separately
domain-bound candidate consent. Equal operator votes, strict greater-than-two-
thirds quorum, immutable distinct votes, review and delayed activation are enforced.
Outgoing members cannot vote on their own removal/replacement and the full
committee remains the quorum denominator. Conflicting committee proposals cannot
merge approvals across epochs. Upgrade commitments cannot silently activate
unsupported application rules.

Use a separate private local replay journal with fixed-size roots, append-only
history, transactionally guarded heads, explicit genesis and bounded replay.
This is application ordering supplied by a caller, not a new consensus algorithm
or trusted checkpoint verifier. No daemon/network/profile uses it as authority.
Do not adopt a backend, change POC identity/content formats, migrate balances,
expose public participation, or mark P02/P13 accepted from these tests. Exact
public parameters, operators and finality proofs remain required. See
[the application specification](GOVERNANCE_APPLICATION.md).
## P-011 — Tray actions remain local, explicit and state-checked

The public contract permits independent desktop foundations while finality is
unfinished. Add a GTK3 indicator adapter using supported distro packages, with
normal window startup when source environments lack a library. Only a connected
watcher permits background hiding; a lost connection restores a hidden window.
Open, state-checked Pause/Resume and Quit use the existing unprivileged manager and
authorized helper. No tray polling launches authorization, and stale state
disables mutation. Public/profile/governance state remains unchanged. The separate
library replaces neither the Linux panel nor its human usability/accessibility
verification. Source checks, actual live-node GTK actions and installer tests on
the three baseline distributions are required for this candidate increment.

## P-012 — Test an upstream consensus adapter before enabling authority

The persistent P18 objective authorizes implementation and required local tests.
Use the upstream `tendermint-proto` 0.40.4 ABCI 0.38 definitions to connect the
draft governance state machine to a separately run CometBFT 0.38.25 engine in
isolated local tests. This is consensus integration development, without monetary
assets, public deployment or private-balance migration. The governance root
returned for H is anchored by the header at H+1; validator changes emitted at H
become consensus-active at H+2. Application membership and engine membership must
be distinguished during that interval.

The upstream Rust server's TCP/thread/frame limits are unsuitable for the local
trust boundary. Use an owner-only Unix socket, bounded frames/connections, durable
Commit after staged FinalizeBlock, strict genesis/committee agreement, and explicit
rejection of unsupported state sync and queries. ABCI trusts its local engine;
clients still need independently verified headers and application proofs. A local
engine or application root alone never becomes a public spending certificate.
The full public gate remains open pending integrated verification, settlement,
review and independent operational evidence.

## P-013 — Commit governance and credits in one application history

The combined experimental genesis commits both component configurations. Its
complete canonical hash derives both signing contexts, so reusing one committee
with different allocations cannot replay old governance or credit commands. The
combined journal uses a new database application ID and an atomic root over both
component roots and height; it never migrates the governance-only experiment or
private POC journals. Both modules advance once per ordered height. Within-module
command order is preserved; cross-module verification-policy mutation remains
unimplemented and disabled. An unsupported governance upgrade fails the whole
transition. `--combined` explicitly selects this experimental ABCI application;
it does not enable a public daemon or paid worker.

The initial real-engine credit test confirmed no hold authorization without
quorum and one surviving competing hold after recovery. Its first replay check
failed because the harness expected an ABCI rejection while Comet returned a
specific duplicate-cache RPC error. The harness now accepts exactly that error
or an explicit CheckTx rejection, and still asserts unchanged balances. It does
not treat arbitrary HTTP failures as successful replay protection. Actual 2/2
network isolation, earned payments from real verifier execution, policy rotation
and public authorization proofs remain separate required work.

## P-014 — Keep graphical test fixtures minimal

The first desktop14 Ubuntu 22.04 VM reached a healthy unprivileged installed
service, but its outer 600-second test deadline expired while APT fetched display
fixture dependencies, before GTK acceptance. The Xvfb fixture installation now
uses `--no-install-recommends`, retaining Xvfb and xauth while avoiding optional
Mesa/driver packages unrelated to these CPU-rendered GUI checks. Product install,
health, permission, upgrade, inference and failure bounds are unchanged. Preserve
the failed evidence and rerun the affected clean guest; matrix advancement is not
a passing result. Desktop13 artifacts were superseded before installer testing
because dependency notices needed regeneration; desktop14 includes the refreshed
notices and a lockfile-match packaging guard.

The display/lifecycle VM's outer provisioning allowance is 1,200 seconds after
this observed mirror-bound timeout; product health, GUI operation,
reservation and inference deadlines are unchanged. This bounds clean dependency
installation plus lifecycle checks within the existing 30-minute job budget. It
does not turn an incomplete download or failed GUI assertion into a pass.

The same initial run also exhausted the old 600-second Ubuntu 24.04 display
fixture and trained-runtime outer phases during slow downloads/setup. Each guest
phase now has a 1,200-second outer allowance, and the two-phase runtime workflow
has a 45-minute overall bound. Per-request runtime deadlines, the 260-second GUI
scenario bound, service health and assertion checks remain unchanged. The old run
had already loaded the previous timeouts; rerun the affected clean jobs with the
new harness and keep both sets of evidence.

## P-015 — Bind experimental work authority to governed membership

Combined genesis version 2 explicitly binds every initial work-verifier set to
the governance committee and follows its committed epochs before credit commands
at that application height. Version 1 retains its original static policy and
roots; existing journals are never migrated. Attestations sign the verifier epoch.
Removed keys, stale epochs and payer/payee votes cannot authorize new claims or
dispute resolutions. An already committed pending claim retains its challenge
window and payment schedule; membership changes do not rewrite history.

The authority setter is an in-process composition boundary, never a peer RPC.
Only the combined application supplies it from governance. State commitments
include authority, and gaps/rollback/same-epoch key changes fail atomically.
Rejection tombstones in version 2 ignore verification epoch and evidence packaging
so rotation cannot resurrect the same rejected result. This implements committee
rotation, not suite approval, actual work verification, independent operator
identity or public worker authorization. Consensus validator activation remains
H+2; application policy activation at H is committed by the prior consensus set.

## P-016 — Persist client trust without implicit reset

Add a separate owner-only client verification journal. Store the original externally
authenticated checkpoint and exact trust policy, bounded signed-header history and
local verification times. Reverify history on restart, require current freshness,
reject stale writers and return authorization roots only after durable commitment.
Two next-header inputs are checked against the same trusted predecessor. Valid
conflicting roots persist a safety latch; neither branch advances and reopening
does not clear the conflict. Invalid input alone does not permanently poison trust.
Transport identity and independently administered witnesses remain required beyond
this local API; duplicate data sources are not evidence of independence. Limits
are explicit and fail closed. An expired checkpoint requires separately reviewed
recovery rather than accepting a peer-selected reset. No existing node state or
private balance is migrated; no public execution is enabled by this module.

## P-017 — Partition actual engine communication without host network mutation

Use test-only bounded opaque TCP links bound to loopback. Every configured P2P
path goes through its per-pair link; PEX is disabled. Cutting cross-group streams
and rejecting reconnects leaves all engines alive but splits the four validators
2/2; the fifth observer adds no vote. Submit competing holds through opposite
partitions, assert neither can authorize a spend, heal the links and require one
ordered hold/refund and signed-state convergence. This is actual local engine
communication isolation, not independently operated Internet evidence. No host
firewall, routing table, installed service, production endpoint or key is changed.

## P-018 — Bind bounded account and hold proofs into a new experimental genesis

Combined genesis version 3 adds a committed SHA-256 RFC6962-style index over
canonical typed account/hold leaves and an explicit leaf count. It retains the
complete settlement root as well. Versions 1 and 2 retain their exact prior root
formats, and no existing journal, model content ID or node identity is migrated.
Proof consumers require the expected network identity, verified state height and
fresh consensus root; an RPC-supplied root is never accepted as trust. Include the
full application commitment, typed leaf and bounded sibling path. Absence proofs
and historical snapshot query services remain separate unfinished work. Reuse the
pinned upstream Tendermint Merkle hash implementation; test path reconstruction
against its tree roots, including odd leaf counts, tampering and wrong scope.
A proof of a hold's presence does not by itself authorize execution: cancellation,
expiry, payee/job scope and remaining budget still require worker-side checks.

## P-019 — Check fresh funded work and persist one-shot starts

Compose the existing durable verifier and combined-v3 hold proofs before an
experimental reference job is eligible to start. Require a witnessed successor
generated after a local check, exact job/quote/provider scope, unused single-line
funding and claim lead. Insert a durable business-work tombstone before returning;
retries/restarts cannot clear it. Add client journal v2 tables transactionally,
preserving all prior trust evidence. Pin the local work policy on first admission.
No consensus encoding, persisted model identity, installed node or private balance
changes. Limits and unsupported retry/pipeline behavior are explicit in
PAID_WORK_AUTHORIZATION.md. This provides a fail-closed integration boundary;
actual verification and guaranteed-payment/cancellation policy are not invented.

## P-020 — Consume exact admitted context through the existing isolated runtime

The experimental bridge consumes AdmittedWork by value and retains its immutable
provider/payer/intent/work ID, policy, roots, deadline and quoted cap. Wall-clock
and monotonic age checks limit delayed handoff. Reuse the daemon's local inference
IPC so owner pause, model permission, capacity, storage leases and the existing
systemd broker apply to every execution. Do not call the broker directly and
bypass daemon pause. Public ingress and public credit issuance remain disabled.

A bounded SmolLM2 transcript collector binds exact token IDs, text, input count,
finish reason and job commitment; run IDs and elapsed time do not affect its hash.
Actual independent recomputation invokes another isolated daemon job before a
match is returned; supplying a provider result twice cannot bypass execution.
This does not create a validator vote, demonstrate independent operators or solve
payment/cancellation fairness. Root-owned source/packaged-lock and derived active generation checks
reject observed mismatches/upgrades; they are not hardware attestation or a fully
immutable native execution image. Public suite/assignment/funding remain gates.

Review also found that successful work checks/admissions did not advance a durable
clock floor. Client journal v3 adds that floor transactionally, migrates the maximum
of existing header/admission times and rejects earlier reopen/query/advance times.
No prior trust or work history is erased. Signed timestamps bound recency; they do
not prove a header was causally produced after the local check when clocks differ.
An ordered start transaction is still needed for stronger ordering/cancellation
semantics. This changes no consensus/model identity or installed private balance.

## P021 — Normalize package code directory permissions

The first actual installed reference bridge rejected desktop14 before execution:
its package staging inherited umask 0002 and shipped root-owned code directories
with mode 0775. Existing installer tests checked service data ownership but not
code directories. Preserve the bridge's strict check. The package builder now
normalizes all staged directories to 0755 and control metadata to 0644. Fresh
installer and runtime guest tests assert root-owned, nonsymlink, non-group/world-
writable application code directories. Old candidate archives remain unchanged;
a new desktop15 candidate will carry the correction. No host installation changes.

A second desktop14 run containing the root-only marker fix was explicitly stopped
after this shared package defect was identified. Its interrupted log is retained;
it is not a passing or completed VM test. Source and real consensus workflows
passed; the new package still requires all three installer baselines and the
actual trained/funded execution run.

## P022 — Isolate ordered starts in standalone settlement v2

Implement the first ORDERED_WORK_START.md slice only in standalone settlement
genesis v2. Combined application versions 1–3 explicitly require settlement v1,
preserving their history and paid-work proof semantics. V2 supports one funded
line per hold. Its payee signs the exact line, hold, claim deadline and fresh nonce;
a committed start is required for a claim. Cancellation ordered first rejects
start. Cancellation after start retains its claim window until the deadline,
settled completion or existing bounded dispute/expiry rules. It creates no reward
without the existing verifier certificate and cannot increase the original cap.

This application consumes supplied order, not network finality. V2 cannot yet
authorize the runtime bridge: combined application versioning, nonce inclusion
proofs, durable client binding, governed verification and real engine tests remain
required. No deployed genesis, installed state, public authority or private balance
is changed. Synthetic signatures in unit tests do not prove useful work.

## P023 — Version the combined root before exposing start proofs

Combined genesis v4 pairs governance with settlement v2 and retains the governed
verifier epoch mechanism. Versions 1–3 continue to require settlement v1. A new
commitment field explicitly identifies ordered-start rules; legacy commitments
keep the field absent and their exact encoding. Older canonical decoders reject
the additional field instead of treating new cancellation semantics as old ones.
The legacy paid-work admission method explicitly requires the legacy rules marker.

Add authenticated exact-nonce/line/deadline proof checking without enabling public
workers. The provider's durable nonce generation, signing, submission and consumed
runtime grant still require the next client integration. Merely receiving a nonce
from a peer is not proof that the provider requested a causal start. New fixture
geneses are allowed for tests; no old genesis/root or installed state is rewritten.

## P024 — Persist local start preparation before exposing its nonce

The next client boundary generates its nonce from OS entropy and records the
exact start request, job commitment, trusted policy and preparation checkpoint
before returning a non-cloneable ticket for signing. Confirmation consumes that
ticket, requires a witnessed current v4 proof of the same nonce/line/deadline and
same durable history, then records the existing execution tombstone before any
CPU handoff. A cancellation after the exact committed start may retain its bounded
claim opportunity; cancellation before start cannot grant execution.

Client schema v4 adds append-only preparation records without deleting prior
identity/trust/policy/clock/start evidence. No plaintext prompt is persisted. A
crash before execution keeps its records and does not automatically retry work.
Recovery UI, governed profile/policy rotation, signing/submission transport and
funded verifier service remain separate tasks. This does not change installed
private node state or enable public ingress.

## P025 — Bind prepared-start signing to witnessed account state

Signing now requires the exact local preparation, provider identity, canonical
trusted combined genesis and current account/hold inclusion. Funded offers already
create a zero-balance provider account, so its sequence is provable without a
joining subsidy or unverified absence response. Reserve provider sequence and
business work ID durably before exposing the signed bytes. Retransmission may
return identical bytes only; another job or sequence cannot silently replace them.
Client schema v5 adds immutable signed-start records and preserves existing pins,
clock floors, preparations and executions. This is local signing infrastructure;
public transport, recovery, key custody and funded verification remain separate.
No installed node/private balances or consensus roots are migrated.

## P026 — Exercise a signed start during an actual quorum partition

Cut live loopback P2P links into two voting minorities after local preparation
and signing. A mempool submission must not commit a start, refund the hold or
authorize execution. Require the cached pre-start inclusion proof to reject for
its missing committed nonce, then heal connectivity and finish the same signed
request. Keep all engines alive; this is controlled network-failure evidence, not
residential connectivity or independent-operator proof.

## P027 — Require the Linux accessibility bus with the desktop package

Clean installations with recommended packages disabled omit at-spi2-core and
produce a real missing org.a11y.Bus warning. Include that dependency in desktop
packages and require an unprivileged session-bus GetAddress call during each
baseline installed-GTK test. This verifies accessibility infrastructure only;
screen-reader/keyboard/human usability acceptance remains an open public gate.
Preserve desktop15 and earlier archives, and test a new development candidate.

## P028 — Import bounded local chunks without network-sized disk flushes

An installed desktop15 model-activation run timed out before signing could run.
Inspection found local import sent each 32 KiB range through a separate IPC call
and disk synchronization. Add owner-only operation 18 to import one declared
chunk from an owner-selected local regular file. Stream within the existing chunk
and quota bounds, synchronize and verify before publication, and preserve the
network path's existing per-range durability/size semantics. Partial failed imports
remain unadvertised and resumable; full-partial crash recovery also synchronizes
before publication. Never acknowledge an unsynchronized complete chunk.

No manifest/content ID, private credit, wire-frame limit or network write permission
changes. The node remains unprivileged and remote requests reject this operation.
Reject symlinks, non-regular files, overflow, truncation and invalid ranges; opening
read sources nonblocking avoids FIFO hangs before checking their type. Required
validation includes corruption/resume/quota tests, actual local and peer transfers,
clean installed model activation and retry evidence. Preserve the timeout log;
this suspected I/O bottleneck is not a claimed measured root cause until verified.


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

## P030 — Verified offline APT archives

The owner-requested host installation on 2026-09-14 exposed APT's local-package
`--no-download` failure (`Pathname to install is not absolute`). Signature/hash
verification succeeded; APT failed before changing the package. The authorized
host install completed with dpkg after dependency preflight. Source installer now
stages the already-verified package in APT's explicitly selected archive cache,
retains `--no-download`, and preserves existing matching entries. Conflicting or
symlink entries fail without replacement; cleanup removes only its own inode.
No APT metadata refresh or dependency download occurs in offline mode. Existing
installer lifecycle tests now perform the upgrade offline. Desktop19 binaries
and signatures remain immutable; this is a newer installer source, not a rebuilt
or re-signed Desktop19 bundle. All three baseline VM lifecycle checks pass.

## P031 — Isolated atomic reference reservations

The next funded-verification boundary uses a new experimental signing domain and
reservation genesis. It does not change settlement v1/v2, combined v1–v4, installed
private balances, or daemon permissions. A finite allocation and exact assignment
snapshot are committed by the reservation genesis. Canonical signed payer terms
cover every compute, reviewer and recovery line in one bounded authorization.
Both committees contain 4–16 sorted unique keys, are disjoint, and exclude the
payer/provider. Review and adjudication quorum is strictly greater than two thirds.
Keys alone do not prove independence. The assignment must ultimately come from
governed state; supplying this library an Assignment is not that authentication.

Reservation-only rules version 1 supports ordered atomic funding and full unspent
expiry refunds. It has no execution start, certificate or payment transition, so
it cannot claim to issue earned credits. Account/hold limits, replay tombstones,
canonical framing and genesis binding apply. Ordered heights are caller-supplied,
not independently certified finality. Lifecycle, quorum-backed durable application
integration, emergency freeze/adjudication, earned fees and public activation remain
required. Future execution semantics need an explicit new rules marker; do not
silently apply unstarted-reservation refund semantics to running work. No launcher,
GUI, daemon or legacy consensus route exposes this experiment.

## P032 — Shared durable replay protections with separate reservation identity

Reuse the public application's bounded journal engine through a sealed state-machine
interface instead of implementing a second persistence algorithm. `Journal` retains
its original concrete application alias, SQLite application ID, schema and replay
semantics. `ReferenceReservationJournal` has a distinct SQLite application ID and
explicit reservation genesis; it cannot interpret a legacy journal as reservations.
The installed daemon and all existing combined application rules remain unchanged.

Both journals use owner-only files, no-follow opening, explicit genesis, WAL/FULL
synchronous commits, append-only rows and replay/root checks. Concurrent writers
must reopen on a stale durable head. Memory changes only after the SQLite commit.
The existing replay count/payload limits remain enforced; this does not provide
public finality, owner-rollback protection, or long-running authenticated snapshots.
Tests cover real SQLite restart, stale writers, single refund, foreign genesis,
corrupt roots, failed append and symlink rejection. Existing combined application
checks still pass. No public payment or execution capability is introduced.

## P033 — Quorum policy admission before reference funding

Governance schema v2 adds bounded work-policy approval/retirement. Commands require
v2 and the exact genesis/committee/epoch; v1 rejects the new action. Each policy
has a stable ID, consecutive revision, immutable specification root and enabled
flag. Approval and retirement use the existing review/vote/activation delays and
strict >2/3 quorum. Concurrent revisions are revalidated at activation. Retirement
must reference the active specification and cannot confiscate earlier work.
There are at most 64 retained policy IDs; history is not silently deleted.

A new experimental `reference::Application` combines governance v2 with reservation
rules v1. It derives component contexts from the entire combined genesis so votes
cannot be replayed across different allocations/assignments. New reservations
require an enabled governed policy whose specification root equals the exact
assignment ID, including model/runtime/suite and both committees. Governance
activation precedes all reservation admission at that height. Existing reservations
still advance to their original refund deadlines after retirement. A distinct
journal application ID persists this combined state.

Legacy combined application versions 1–4 explicitly require governance v1; their
roots and installed private state remain unchanged. New commitment domains are
not accepted by existing worker or finality clients. The new application remains
reservation-only: no earned payment, runtime start, immediate emergency freeze,
public proof transport, or arbitrary policy execution is implied. Independent
ownership of committee keys must still be evidenced outside these local rules.

## P034 — Explicit reference ABCI backend

The local consensus adapter now has an explicit `--reference` mode and
`reference_genesis` InitChain field. It opens only the governed-reference journal,
derives chain identity from the complete reference genesis and requires matching
initial validators and consensus limits. Governance/combined/reference modes are
mutually exclusive; existing modes retain their prior behavior.

The backend evaluates the combined governed-reservation state for transaction
admission, proposal processing and staged finalization. Durable state advances only
at Commit. Existing replay, conflicting-finalization and frame limits apply.
Reference state is never returned as a legacy combined application; old account/
hold proof endpoints fail closed because the new proof format/client is not ready.
No local adapter state is a quorum certificate. Live multi-node execution and
reference-specific authenticated proofs remain the next required checks.

## P035 — Live reference reservation evidence

Use a dedicated small live-engine fixture for the new reference namespace, sharing
existing configuration/wait helpers but retaining its own exact genesis/driver.
Four actual CometBFT validators approve policy, reserve a finite budget and recover
from minority loss and restart. Replay, over-budget funding and deadline refunds
are exercised without a runtime or fabricated work reward. Synthetic commitments
are explicitly labeled; earned payments and client verification are false in the
result. This does not substitute for residential NAT/relay tests, independent
operators, or a 30-day observation. Initial cached-replay HTTP behavior caused a
harness failure; recognize only the exact upstream cached-transaction error, never
arbitrary HTTP failures. Preserve the initial failure and successful evidence.

## P036 — Explicit reference proof version

Introduce reference genesis version 2 for the proof index; preserve version-1 roots
by omitting the new fields there. Keep reference reservation rules version 1: proofs
do not authorize execution or payments. Reuse the existing tree/path algorithm but
bind proofs to the separate reference commitment domain and exact genesis/height.
Expose typed bounded verification for accounts, reservations, policy and assignment.
Use explicit reference query paths, current committed state only, and reject old
backends/proof formats. Expected roots must come from separately authenticated
fresh consensus headers. Durable client integration and live reference-v2 proof
verification remain required; unit/adapter roots are not public finality evidence.

## P037 — Durable authenticated reference observations

Authenticate all four reference objects from the durable verifier's own verified
header root and state height, with locally selected expected identities and a
bounded freshness ceiling. Do not accept a caller/peer-supplied root as authority.
Bind funding payer/genesis/assignment and approved policy specification together.
Serialize successful reads with stale-head/conflict checking and the existing
persistent clock floor. No schema reset, pin replacement or resource/payment grant
is introduced. Synthetic-header checks cover stale readers and old-state proofs
after successor advancement; live reference-v2 client evidence remains required.

## P038 — Live reference-v2 client proof chain

Extend the existing live reference scenario with explicit `--client-proofs` and
`init-v2` modes. Obtain account/reservation/policy/assignment proofs at one height
and independently fetch header inputs from two local engine processes. Bind state
H to signed header H+1 through DurableVerifier, then verify the complete snapshot,
freshness rejection and durable reopen. Test inputs pin an explicit local checkpoint
and record capture time; the fixture consumer is not a production network client.
It removes its temporary trust DB and exports only public proof/header evidence.
The successful run authenticates state 34 with header 35; model execution, earned
payments and independent witnesses remain outside this evidence.

## P039 — Ordered role controls and ordinary retirement

Use an explicit reservation v2 operation envelope and reference application v3;
retain earlier genesis semantics. Domain-separated signed controls bind the full
reservation genesis, issuer sequence, intent, role work ID and start nonce. Start
eligibility, provider result binding, cancellation order and bounded equivocation
records are deterministic state transitions. Review/adjudication payments remain
disabled; adjudicator starts reject until a dispute lifecycle exists.

Retirement gates only new funding. Filtering all settlement traffic would strand
prior work and block cancellation. Canonically classify operations and preserve
per-transaction outcome mapping when funding and controls interleave. Original
expiry/refund terms remain. This is ordinary retirement, not an emergency compromise
freeze. Rules-1 proof verifiers reject rules-2 commitments until explicit support.

## P040 — Dormant production profile and pinned finality sources

Production is a distinct, explicitly enabled configuration/profile/P2P mode, not
an alias for permissionless testnet. Its canonical profile binds two to eight
distinct HTTPS finality/query sources in addition to the existing network ID,
application genesis, checkpoint, protocol, bootstrap/relay set and registry policy.
Endpoints never discover trust roots. This source capability cannot mark the
network ready, import testnet balances or bypass P14–P18 evidence and release gates.

## P041 — Daemon-signed, participant-scoped settlement delivery

The public artifact CLI never reads or exports the node key. The daemon validates
the canonical inner artifact, fresh finalized parent, local role and funded target
before creating the outer transport envelope. The sender durably reuses the exact
envelope for bounded retries, preserving one sequence, nonce and inbox item, while
a changed signed payload remains visible for conflict handling. The additive
outbox cache changes no existing identity, receipt or balance. Peer acknowledgment means durable inbox admission
only; governed recomputation, quorum aggregation and witnessed finality remain
separate transitions.

## P042 — Canonical inline evidence and restart-stable local votes

Use evidence-reference version 2 for automated reference verification: it binds
the exact prompt, output-token ceiling, canonical provider event bytes, transcript
digest and provider result within the existing bounded signed artifact. Pointer-only
version 1 remains decodable but cannot trigger daemon recomputation. Authenticate
the provider envelope and finalized payer/intent/funding before treating the
bundle as input; conflicting provider bundles fail closed.

Only a finalized locally funded role start can invoke the installed pinned CPU
reference adapter. A durable one-shot tombstone precedes runtime handoff, so a
crash or adapter/setup failure signs nothing and does not auto-rerun, while a valid independent
result signs acceptance or a commitment-bound rejection. Store that one vote
before network delivery and require the same start nonce on every restart. Send
review votes to the review committee and adjudication votes to the adjudication
committee, with payer/provider visibility; ordinary aggregation still requires
the funded quorum. Committee members necessarily learn the prompt. This design
does not claim prompt confidentiality, independent operators, public deployment
or completed P02/P12 acceptance.

## P043 — Automatic provider evidence drain and desktop funding confirmation

The governed provider command owns the complete start/finality/runtime/result
sequence. It captures the exact canonical runtime events while producing the
result, constructs the inline evidence without an operator transcript-editing
step, stages those exact bytes durably, and submits the signed result. Evidence is
not sent merely because local execution completed: the daemon waits until fresh
witnessed reservation state contains the same unique result commitment. Reviewers
receive it only during review; adjudicators only after challenge. Acknowledged
peer deliveries survive restart, while unavailable recipients remain retryable.

The Linux desktop may import a bounded unsigned funding protobuf as ordinary user
data. The privileged helper accepts only its hex bytes, never a path. A read-only
preview checks fresh public state and complete v2 terms, then displays the exact
reserved amount, payer ceiling, role charges, verification level and disclosure
of prompt/transcript to funded participants. Submission requires explicit
confirmation bound to the previewed intent and maximum debit and revalidates
before the node key signs. This is funding integration, not proof of a deployed
network, a final balance, independent committees or external acceptance.
Preview admission binds the profile's reservation genesis and compares finalized
available balance to the exact role-cap sum that will be reserved. The separately
displayed `maximum_debit` is a signed ceiling, not an additional reservation; it
may exceed the exact sum without making an otherwise fundable request fail.

## P044 — One aggregation authority and an explicitly scoped process gate

Operator aggregation now delegates to the same funded-fragment validator used by
the daemon, including current-height phase/deadline checks, exact starts, distinct
committee members and Ed25519 verification. The command cannot create or replace
an output before quorum validation succeeds. A controlled source workflow uses
fresh keys and separate signer processes, then the shipped aggregation and
transaction commands, to cover accept, reject, challenge/adjudication, restart,
malformed/minority input and provider equivocation.

This gate does not execute the ML adapter and does not convert locally generated
identities into independent operators. It composes with the separate installed
runtime and daemon evidence checks, but P07-P18 still require their stated external
Internet, independence, review, time, custody, deployment and user evidence.
For candidate inspection, the harness can be pointed at a single explicit
extracted operator directory and requires executable regular files. That verifies
the package bytes used for aggregation and transaction construction, not systemd
installation or public-network operation.

## P045 — Peer-operated production topology with no mandatory central service

Production must not depend on a project-operated backend, coordinator, account
service, scheduler, registry API, payment service, telemetry collector or update
service. Bootstrap, relay, validator and finality-query functions are roles assumed
by independently operated DAINet peers. They do not gain authority merely by being
reachable or listed as routing hints. Existing peers continue after bootstrap loss;
relay use is a bounded connectivity fallback; clients verify consensus headers and
application proofs locally rather than trusting a query peer.

Monitoring is local to each operator. Sanitized aggregate evidence may be shared
for an explicitly bounded observation campaign, but participation and protocol
operation cannot require a central metrics endpoint. Cloud hosting is optional;
ordinary operator-controlled residential or public-reachable machines are valid
when they meet the role's availability and security requirements.

An open Internet P2P network still needs at least one known reachable peer for
initial discovery, reachable relay peers for NAT cases that cannot connect
directly, and a live independent validator quorum for finality. Those are peer
availability requirements, not central services. A profile cannot be generated
honestly until the actual operator-owned peer identities, addresses and genesis
policy are supplied.

## P046 — Production finality is a peer protocol

Supersede P040's HTTPS production-source requirement. Public profile schema 2
contains no finality URLs. It pins two to eight distinct validator/query node
identities, and each identity must match a bootstrap multiaddress pinned by the
same profile fingerprint. Production rejects schema 1 and rejects any URL source.
The query role is therefore reached through ordinary DAINet peer connections,
not a reverse proxy, project endpoint or mandatory central service.

Use a dedicated Noise-authenticated `/dainet/finality/1` request/response stream
with independent request, response, time, concurrency and rate bounds. Validators
assemble the response only from their numeric-loopback CometBFT RPC. Clients keep
the existing two-witness header agreement, durable light-client verification and
application-proof checks, so the transport identity is not a trust root. A peer
that withholds, corrupts or equivocates causes an unavailable/conflict state and
cannot create accepted finality without the validator signatures and matching
proofs.

The packaged HTTP finality helper remains a legacy non-production/operator
diagnostic tool. Its presence does not make it a production dependency. This
decision changes repository-controlled architecture; actual independent peers,
public addresses, genesis parameters, signing custody, deployment and acceptance
remain external P07–P18 evidence.

## P047 — Founder-operated peer seed is a candidate, not independent deployment

The repository may provision an initial four-validator Docker seed on one host
so new peers have concrete bootstrap, relay and peer-finality identities. Use the
current governed reference application rules, finite explicit allocations, an
activated work-policy approval, a three-of-four registry quorum and a trusted
checkpoint created only after activation. Four DAINet peers are bootstraps and
finality sources; the first two enable Circuit Relay v2. No web finality or
mandatory monitoring service is introduced.

All generated secrets live outside Git in a private create-new state directory.
The profile fingerprint is detached-signed by an exported founder profile key,
but that locally stored key is not production custody. The deployment ledger
must identify the four peers as one operator/fault domain and mark public ingress
unverified until tested externally. This seed can support engineering and early
joining; it cannot satisfy independent-operator, security-review, observation,
release-custody, Internet-reachability or production-acceptance gates.

The first signed profile remains immutable. Restarted validators reconstruct
older application proof states from their append-only journals, rather than
making onboarding depend on a 64-block memory cache. Existing clients must not
silently accept a newly generated profile fingerprint or reset durable light
client state. Authenticated descendant checkpoint/profile rotation remains a
separate protocol requirement.

## Peer submission integration — 2026-10-09

See retained ADR 0046 in ../DECISIONS.md. The peer acknowledgement is transport
evidence only; spending and runtime starts continue to require fresh verified
consensus/application proofs. Existing public acceptance gates remain pending.

## ADR 0047 — Locally sealed verifier restart checkpoints

The daemon may seal a previously verified descendant header with its existing
node identity to bound restart replay. This seal is local persistence evidence,
not a new network trust root or a public checkpoint endorsement. It binds the
unchanged original trust-pin/policy metadata, header bytes, historical verification
time and cumulative byte counter under a distinct signing domain. Only a live
verifier that has verified the adjacent chain and cross-checked witnesses may
create a seal. Reopening requires the same configured node key and original pin,
then validates consensus commit/validator shape and current trust freshness.
All original headers and conflict evidence remain append-only; sealing neither
changes their IDs nor deletes them. Conflict and clock rollback latches remain
authoritative. Legacy unsigned callers retain full replay and its limits. A
compromised local owner/key can forge local state, an existing local-compromise
boundary; peer signatures cannot create a local seal. Old expired histories
remain halted and require explicit independent recovery, never automatic reset.
Disk archival and application/work-history longevity are separate remaining work.

## P048 — Peer-only first join and public accounting boundaries (2026-10-09)

The owner reaffirmed no central authority and asked to learn from P2P/Bitcoin.
Use replaceable peers and locally verified consensus rather than a company
registry/scheduler or centrally downloaded trust. Retain the previously selected
community-governed validator model; Bitcoin mining proof is not proof of useful
AI computation and does not justify replacing funded verification. Primary
references: https://developer.bitcoin.org/devguide/p2p_network.html and
https://developer.bitcoin.org/devguide/block_chain.html.

First desktop join requires an explicit independently compared schema-2 profile
fingerprint and exact registry policy. Limit this increment to permissionless
testnet candidates, preserve existing identity/storage/config paths, reject
network trust replacement and retained public state, and keep contribution off.
Use available OS-selected listener ports to coexist with an installed node. A
matching pin authenticates selected bytes, not operator independence. Production
joining and release approval require the retained acceptance process.

Public mode must not use private provisional credits to authorize remote work.
Reject legacy private requester/provider/pipeline paid paths and private credit
imports/automatic grants, while preserving private POC operation and the
separate proof-finalized public reference lifecycle. Ordinary public requests
must be integrated into funded quote/hold/execution/result/refund semantics
before being enabled. No new profile, installed service or balance is deployed.

Select no automatic launch/newcomer subsidy for the source candidate. Useful
payments redistribute an explicitly funded requester's finite existing balance;
adding capacity or a key never mints credits or voting authority. A real initial
genesis supply/allocation still requires public independent review. No founder
may add issuance or activate a subsidy outside finalized community policy;
release custody/approval must likewise have no unilateral central authority.

## P051 — Funded first-contact discovery and peer settlement (2026-10-27)

ADR 0051 in ../DECISIONS.md governs this integration. Unknown dispatch/artifact
holds are queried transiently from the pinned sources and verified against the
local consensus head. Exact funded participation and prompt/role checks precede
durable watch admission. Refreshes and watch edits are serialized; 64 watches
fit within a bounded 16 KiB file. No new trust, issuance or payment rule is added.

Run settlement workers on ordinary public peers using peer transaction submission.
Persist successful vote deliveries through the existing job-journal receipt path.
An accepted mempool submission must remain retryable until the corresponding
decision appears in finalized state; an in-memory completed flag cannot stand in
for finality. Accepted transport artifacts retain their existing expiry and
capacity boundaries. Long-term artifact archival/recovery remains source work.
No installed host service, profile, private history or public gate is changed.

## P052/P053 — Quoted public requests and late result recovery (2026-10-29)

ADR 0052/0053 in ../DECISIONS.md govern the preserved in-progress quote/request
implementation and the result-delivery correction. Prices are explicit local
offers bound to the entire funded request; approval is separate from finality.
Durable request progress survives desktop disconnect and daemon restart. Explicit
cancellation requests an ordered stop, with charges/refunds determined by existing
settlement rules. No per-identity credits or private-balance import are introduced.

A paid result arriving after settlement must not be discarded merely because its
watch was retired. Permit only the original provider's exact verified result to
the original payer against the retained closed reservation. Keep provider delivery
pending until the payer acknowledges it, and attempt other recipients when one is
unavailable. Historical state authorizes neither new work nor financial changes.
Retention limits and finality freshness/conflict checks remain enforced. These are
candidate source corrections, not proof of public launch or independent operation.

## P054/P055 — Absence recovery and public gateway (2026-10-29)

ADR 0054/0055 govern authenticated zero accounts, expired-unfunded authorization
retirement, bearer-authenticated public HTTP requests and advisory local-first
selection. Existing state roots and inclusion endpoints retain their meaning.
Retirement preserves original signatures and fresh absence evidence in an additive
append-only verifier migration. It neither mints nor refunds credits. Replacement
spending requires a new exact approval and the current finalized account sequence.
Browser/desktop approval remains separate from quoting and finality. A lost approval
response must disclose uncertainty and preserve the intent for inspection. No
private balance is a fallback for unavailable public finality. Actual installed
paid ML, assignment changes, long-term archives and public acceptance remain open.

## P056 — Installed desktop web-session ownership (2026-10-29)

ADR 0056 fixes the installed root-helper/unprivileged-daemon ownership mismatch
found by the actual CPU VM check. Retrieve the launch URL over the existing
UID-authenticated control API. The daemon validates its own token with strict
owner/mode/length/link checks and nonblocking no-follow access. Do not weaken file
ownership or add an unauthenticated endpoint to make root-helper reads succeed.

## P057 — Confirmed governed-model retrieval (2026-10-29)

ADR 0057 adds a desktop preview and peer download of the fresh finalized model
assignment. Manifest signatures/content identity, exact size, pinned profile and
assignment are checked before confirmation and after transfer. Reviewed peers
are an upper bound on sources; advertisements confer no admission authority.
Downloading costs no credits and enables no execution or sharing. Existing
registry admission/revocation checks remain separate. Assignment/catalog rotation
and full public acceptance remain open.

## P058 — Verified range snapshot cache (2026-10-29)

ADR 0058 removes repeated whole-chunk hashing for each network range and the
verify/reopen race. At most four immutable hash-verified chunks are retained;
file replacement/change invalidates their cache entries. Network limits, content
identities, per-range disk synchronization and corruption quarantine remain.
This is an implementation optimization, not a protocol or durability relaxation.

## P059 — Current-head refresh and differing witness tips (2026-10-29)

ADR 0059 fixes intermittent finality failure observed before public quotation in
the installed ten-role campaign. Current-head refresh and the common witnessed
prefix preserve strict freshness, adjacency, proof binding and conflict handling.
A more advanced source does not authorize its unwitnessed suffix. No launch gate
is accepted by this liveness correction.

## P060 — Separate payer and observer proofs (2026-10-29)

ADR 0060 introduces finality bundle schema 3 after real installed paid dispatch
exposed a payer/observer proof mismatch. Both accounts remain independently
verified at the same root. Existing scope checks and all wire bounds remain;
old clients reject the new bundle and require a coordinated candidate upgrade.
The change neither resets pinned trust nor changes consensus/accounting rules.

## P061 — Observe provider starts after lost submission acknowledgment (2026-10-29)

ADR 0061 preserves the bounded finality wait after ambiguous start submission.
Only exact committed start proofs authorize execution; retries reuse the durable
signed bytes. No new nonce, sequence, ticket, execution or balance is inferred
from a transport response, and crash tombstones remain intact.

## P062 — Avoid repeated failed-peer delay within a chunk (2026-10-29)

ADR 0062 keeps the successful range source preferred for the rest of a chunk,
with bounded fallback inside the reviewed source set. Complete artifact checking
and all store/transport/admission limits remain unchanged.

## P063 — Durable exact provider-result retries (2026-10-29)

ADR 0063 stages the result transaction and evidence atomically and retries only
those bytes after fresh authorization checks. The worker performs at most one
five-second retry per tick and rotates watches. It never reruns inference or
creates a replacement signature. Conflicting completion pairs fail atomically;
local restart tests do not establish installed public acceptance of this path.

## P064 — Versioned governed assignment changes

ADR 0064 adds application v5 / reservation rules v4. The existing governance
quorum must first approve the exact replacement assignment hash after its review
and activation delay. A canonical kind-3 publication supplies those bytes and
advances the assignment epoch by one. New funding follows only the enabled current
assignment. Immutable assignment history keeps previously funded work attached to
its original roles, model/runtime/suite, deadlines and challenge period. History
proofs are for matching existing holds only. Earlier rule versions are unchanged;
no installed profile/genesis is replaced. End-to-end integration and production
acceptance remain separately tracked.

## P065 — Public client rule pinning and funded authority recovery

Profile schema 3 explicitly pins reservation rules 4 with peer-only discovery and
finality; older profile versions retain rules 3. ADR 0065 carries that choice
through payer/provider/role/cancellation signing and preserves per-hold assignment
identity during rotation and archival result delivery. Retirement disables new
spending without stranding existing funded settlement. Existing installed pins,
genesis, identities, balances and one-use execution tombstones are preserved.

## P066 — Governed registry descriptions and immutable policy history

ADR 0066 adds opt-in application v6/rules v5. Assignment approval binds the exact
registry policy ID; canonical kind-4 publication supplies its bytes. Historical
policies retain their original IDs and signatures, while new funding requires
the currently approved policy. Earlier application/profile rules remain intact.
Client/runtime integration and external acceptance are separate unfinished work.

## P067 — Registry proof projection and isolated policy records

ADR 0067 binds current registry bytes to fresh witnessed assignment proofs and
keeps replacement-policy votes in a separate append-only namespace. Original
records and local validation consent survive. Missing proof blocks new funding,
while original funded work can drain. Public profile activation follows complete
runtime/catalog integration; this foundation alone does not enable rules 5.

## P068 — Separate runtime-broker finality state

ADR 0068 keeps the broker's AF_UNIX-only and node-state isolation boundaries.
The daemon relays bounded proof batches; the broker independently verifies pinned
consensus and current registry authority in its own durable root-owned state.
Freshness/conflict guards remain, and proof synchronization does not launch work.
Profile activation follows historical funded/runtime and catalog integration.

## P069 — Resumable broker registry courier

Date: 2026-10-30. ADR 0069 defines the daemon relay of bounded paired peer headers
and exact current proofs to the independently verifying runtime broker. Restart
and partial verification resume from the broker's durable head; source identity
diversity does not establish operator independence. Rules-5 profile activation
remains pending historical funded runtime and dynamic catalog/admission integration.

## P070 — Original funded registry and runtime scope

Date: 2026-10-30. ADR 0070 binds historical runtime observations to a fresh live
reservation, original assignment/registry, exact funded executor/role/start and
job/model/runtime/suite. This permits ordinary retirement draining without
turning old authority into new admission. Execution, certificates, owner consent
and one-shot state remain separate mandatory checks before profile activation.

## P071 — Broker-bound funded execution

Date: 2026-10-30. ADR 0071 introduces local purpose-4 funded request scope, original
model-certificate checks and append-only per-funded-line execution tombstones in
the independently pinned broker verifier. Existing profiles do not activate it.
Fixed executable identity, owner consent and daemon role signatures stay separate
requirements; setup failure after admission does not permit automatic rerunning.

## P072 — Funded provider/decision handoff

Date: 2026-10-30. ADR 0072 carries metadata-only local hints through fresh funded
verification, exact historical certificate lookup and serialized broker proof
synchronization/handoff. This does not activate rules 5 or replace either daemon
or broker one-shot admission with caller-supplied proof authority.

## P073 — Fresh registry admission and scoped peer history

Date: 2026-10-30. ADR 0073 makes daemon current admission resolve fresh finalized
registry authority, preserves owner validation consent, and provides local current
policy selection plus exact-digest peer history for CLI signing/sync. History
reads remain advisory and cannot select authority. Rules-5 profile activation and
paid-work certificate recovery remain separate required source work.

## P074 — Historical paid certificate recovery

Date: 2026-10-30. ADR 0074 binds bounded peer certificate recovery to the original
registry returned by fresh funded verification. Complete signed histories merge
atomically without changing current authority or dropping retained revocations.
Recovery shares the existing 45-second preparation limit; the broker independently
rechecks admission. Active profile and installed paid-rotation evidence remain open.

## P075 — Explicit governed-registry client profile

Date: 2026-10-30. ADR 0075 activates candidate source support for explicitly pinned
profile schema 4 / application 6 / reservation rules 5. Initial registry pinning,
peer-only transport, fresh current registry selection and independent broker trust
are required. First join preserves identity and disables contribution/validation.
Older profiles remain unchanged; no installed or production profile is upgraded.

## P076 — Management display of governed snapshots

Date: 2026-10-30. ADR 0076 repairs strict management decoding of the registry and
historical assignment fields emitted by finality verification. Canonical scope
checks remain required; inactive current policy does not hide finalized balances
or old holds. Display stays non-spendable. The installed public17 campaign exposed
the issue before any paid funding was submitted; its original state is preserved.

## P077 — Quote preparation and resumable courier load

Date: 2026-10-30. ADR 0077 uses an already fresh verified projection for advisory
quote preparation, retaining independent proof refresh at funding, and removes
repeated checkpoint downloads from the broker courier. Phase-only timings expose
remaining delays. Installed quote timeout diagnosis/paid completion remains open.

## P078 — Idempotent verdicts with different valid quorum subsets

Date: 2026-10-30. ADR 0078 introduces explicit rules 6 / application 7 to distinguish
verdict disagreement from different valid signer subsets of the exact same verdict.
First-certificate payouts and deadlines remain fixed, all signatures are validated,
and real disagreement still opens a conflict. Existing rules/history are unchanged;
new client/broker activation is separately versioned. The actual rules-5 installed
campaign exposed this defect; its held funding and journals remain preserved.

## P079 — Explicit authenticated desktop updates

Date: 2026-11-05. ADR 0079 binds a downloaded signed package to an independent,
administrator-owned release keyring and a reviewed plan. Separate Polkit approval
starts a fixed systemd installer; the general management helper cannot install
updates. Package/signature/hash/architecture/version checks precede package-manager
execution. Updates preserve configuration and previously stopped services. No key
is bundled as production authority and no package can choose its own trust root.
The source workflow and disposable-key installed checks do not establish release
custody, independent approval, migration acceptance or a production deployment.
Package configuration refreshes protected Python caches using source hashes so
reproducible timestamps cannot cause a signed update to execute stale bytecode.

## P080 — Bounded application replay and explicit archive recovery

Date: 2026-11-06. ADR 0080 preserves existing consensus roots while migrating the
governed local journal to two bounded replay segments and canonical checkpoints.
Streaming archive recovery requires an independently supplied expected root and a
new private destination; it verifies replay and audit continuity before publishing.
It does not establish finality, reset client trust or replace validator signing
state. Account/reservation and signed-work capacity remain separate requirements.

## P081 — Retire locally sealed raw headers without erasing work evidence

Date: 2026-11-06. ADR 0081 bounds raw client headers and local restart seals behind
verified local signatures while retaining the original pin, referenced header
hashes, conflicts and monotonic clocks. Expired trust still fails. No funding,
execution or signed-result tombstone is discarded by header compaction.

## P082 — Explicit terminal-state retirement

Date: 2026-11-06. ADR 0082 adds application 8 / reservation rules 7 with funding-v3
scope-derived identities and height-derived sequence floors for recreated empty
accounts. Profile schema 6 and quote version 2 select this behavior explicitly;
old profiles/rules are preserved. Current authority and retained obligations stay
available. Terminal records contribute to a cumulative audit commitment before
retirement. No monetary allocation or consensus authority changes implicitly.
Retired-hold absence does not mean never funded: expired-unfunded reconciliation
requires an included, unconsumed payer sequence or fails for historical recovery.
Client tombstone pruning and expired trust remain separate work.

## P083 — Proof-gated signed-work retirement and broker ancestry

Date: 2026-11-06. ADR 0083/schema 13 permits rules-7 scope retirement only after
fresh terminal inclusion or post-deadline absence. Atomically signed audit records
precede deletion; the original pin, clock floor and conflict latch remain. Keep
32 recent records with explicit CLI export and independent key/pin verification.
Broker markers are protected across profile changes by a durable global ancestor
and process lock. A signed cleanup outbox makes filesystem cleanup retryable after
the journal commits. Fetch hints are bounded and never authorization. Scheduler
archives and expired-trust recovery are separate remaining integrations.

## P084 — Bounded scheduler settlement archives

Date: 2026-11-06. ADR 0084/schema 2 separately archives rules-7 scheduler records.
The pinned network and local key enable write guards; an archived scope cannot be
re-registered behind the monotonic deadline floor. Recheck signed terminal proofs
before deletion, preserve unfinished requester outcomes and queued/running work,
retain the 256 newest terminal scopes and 32 signed archive records, and expose
explicit export/verification. Recent closed provider evidence remains retryable
with original assignment authority after consensus hold retirement. Absence never
determines a payment outcome. This does not change legacy/private history rules.

## P085 — Explicit expired-trust recovery and separate broker approval

Date: 2026-11-06. ADR 0085 adds schema 14 signed, resumable quarantine and a bounded
32-record recovery audit. The owner independently authenticates a fresh target;
configured peer identities only transport headers. Backward adjacent hash/commit/
validator checks must join the exact existing head. The protected broker requires
root Unix-peer approval of the exact old/new checkpoint, recorded with its own key,
and independently proves the application-wide execution floor, even when older
than its profile pin. Courier messages cannot choose or replace that approval.

The management/CLI/GTK flow shows old/new heights and hashes, checks the configuration
revision, requires confirmation, resumes in the daemon and exposes pending discard.
Discard never reverses completed recovery or clears a conflict. Missing/corrupt
journals, missing identities, unavailable historical headers and changed execution
floors fail closed; these are not delete-and-reinitialize workflows. Existing fresh
node trust can remain current while only its expired broker recovers. No profile,
accounting rule, initial allocation or production acceptance changes.

## P-086 — Separate CUDA onboarding and verified runtime downloads

2026-11-06, development. ADR 0086 introduces the separate pinned trained CUDA
adapter, explicit UUID-bound whole-device allocation, and independent CPU/CUDA
environments. Ordinary CPU runtime commitments remain byte-for-byte unchanged.
Setup reviews the selected lock/catalog hashes, exact wheel bytes and GPU resource
revision. Downloads resume into private cache files and require exact length/hash
before installation. Explicit device fields remain authoritative; an omitted device
selects the already authorized device for a CUDA model and CPU for a CPU model.
Neither allocation, installation nor local model activation enables sharing,
public model admission or paid CUDA authority. Existing driver compatibility and
worker isolation are checked separately from hardware inventory.

## P-087 — Separate bounded local activity from financial evidence

2026-11-06, development. ADR 0087/scheduler schema 3 retains 256 recent terminal
uncharged local jobs and up to 32 signed archive batches of 32 jobs. Only expired,
zero-budget/zero-unit local records without receipts can retire. Active/disputed
jobs and all private paid records remain. Admission bounds local and other jobs
separately, and the daemon uses its existing identity to sign archival transactions.
Local archive exports verify against an explicit owner key and never import state,
authorize work or alter credit balances. Configuration/creation checks reject clock
rollback; the existing public scope/height retention guards remain unchanged.

## P-088 — Preserve advisory terms across lost quote replies

2026-11-06, development. ADR 0088 permits three bounded attempts per role using
identical signed request bytes and a 30-second aggregate quote-phase deadline.
Persisted offers remain immutable; retry does not generate another intent or
reserve credits. Successful replies still require the exact role signer and full
specification binding. Original request expiry is rechecked on every attempt.
Existing transport/concurrency bounds and separate confirmed funding remain.
The change follows failed installed GTK attempts with actual persisted peer quotes;
it is not a claim that the revised installed lifecycle has passed.

## P-089 — New-profile bounded capability replay

2026-11-06, development. ADR 0089 introduces profile 7, DHT/identify/capability
namespace 7 and signed capability-envelope v2. Only discovery kind 1 can use the
new signature domain. A five-minute epoch bounds replay retention; envelopes
expire within 60 seconds and cannot cross its end. A separate owner-bound journal
retains the active epoch's nonce/sequence floors and 32 signed aggregate archives.
Clock rollback, stale writers, reused live nonces, altered archives and legacy
record mixing reject. The existing node/security journal and financial records
are preserved. `node capabilities-export`/`capabilities-verify` provide bounded
signed telemetry export with no import authority. Genesis-spec 6 retains ledger
application 8/rules 7 and selects transport profile 7 explicitly; old profile pins
cannot be automatically migrated. Current-epoch flooding can still exhaust bounded
capacity and remains a denial-of-service risk, not accepted Sybil resistance.

## P-090 — Typed useful-byte transfer evidence

2026-11-06, development. ADR 0090 separates transfer jobs from inference and
private receipts. Exact unique content bytes, paying destination, assignment and
finalized provider-start scope bind recipient acknowledgments. The local delivery
verifier hashes actual bytes before exposing a signable acknowledgment. Distinct
transfer runtime/suite identities require explicit governed integration; existing
inference authority does not widen. These read-only validators do not themselves
authorize execution or pay credits. Full peer/admission/settlement integration and
custody's periodic unpredictable challenge protocol remain pending.

P-090 integration: quote v3 and explicit owner transfer prices bind unique byte
units, content and recipient. Evidence v3 is a recipient attestation, not an
independent physical-delivery claim. Assigned committee checks use fresh original
funding/registry proofs and the existing one-use opportunity. The planned scoped
receipt journal and payer-only range session preserve restart and finite-payment
boundaries; peer execution and its focused integration checks remain in progress.

P090 continuation update: fresh original proofs may renew only the same live
transfer grant and exact durable admission. Header-age policy cannot grow; only
authenticated head-time progress extends its monotonic lease. Every range also
checks an absolute owner deadline and total sent bytes including retries. Expiry
or restart cannot create a replacement grant. Live generated-content and GTK
evidence is tracked separately from installed and independent acceptance.

## P091 — Funded custody source boundary

See ADR 0091 in `../DECISIONS.md`. Exact byte-seconds under a finite funded lease
require a separately governed service identity and three time-separated,
unpredictable full-chunk challenges by funded reviewers. A provider lease-offer
commitment alone earns nothing. Interrupted observation cannot be restarted as
a new opportunity; disputes require preserved historical transcripts. Distinct
keys and sampled delivery do not establish independent operators or continuous
physical possession. Typed evidence is being implemented before peer execution.

P091 implementation continuation: custody now has typed one-use provider and
private timed-review grants, original-proof renewal, retained revocation checks,
bounded provider samples, immutable historical observations and quorum-based
historical adjudication. Scheduler schema 5 retains exact observations/votes;
cache schema 2 protects exact leased chunks. Quote specification v4 and separate
byte-second prices do not reuse CPU or transfer consent. Peer operation 70/kind
24 carries custody requests; caller identities, original funding, owner limits
and signed evidence remain independently checked. Source integration is under
local verification and does not accept P11 or any external gate.


## P092 — Owner-approved public cache repair

ADR 0092 separates unpaid owner-local cache maintenance from private custody
rewards and separately funded public services. Fresh governed admission, explicit
root/storage/resource consent, bounded frames and all owner limits gate every
read. Donor claims are hints; failed donors rotate and successful donors remain
preferred. Management/GTK require revision-bound review and explicit restart
acceptance. No private ledger import, credit spending or minting occurs. This
follows frozen public27. Network-wide funded placement/renewal and independent
P11 acceptance remain open. See OWNER_CACHE_REPAIR.md for the implemented controls.


## P093 — Concurrent governed service assignments

ADR 0093 selects explicit application 9 / rules 8 for up to the existing 64
governance policy slots. Each current assignment has independent epoch and exact
quorum approval; original funded authority drains unchanged. Legacy profiles do
not opt in. The consensus/proof kernel precedes catalog/client/runtime/UI wiring
and does not alone complete the service catalog or paid validation/pipeline.

2026-11-06 ADR 0093 continuation: transfer/custody grants now carry explicit rules;
legacy wrappers remain fixed to rules 7. Catalog source routing may use bounded
unverified assignment hints only to fetch original-policy proofs, never as client
authority. See the root decision and threat model. Profile activation stays pending.

2026-11-07 P093 continuation: profile 8 now explicitly activates rules 8 while
retaining identify/7 capabilities. The broker independently verifies a complete
catalog; current model lookup rejects missing or ambiguous authority. Small
catalogs reuse fresh inline proofs queried with bounded cached routing IDs.
Accounts, historical reservations and the complete catalog publish atomically.
Two live peer failures are retained; the third actual GTK/peer run passes paid
nondefault-slot transfer, settlement/restart and selected retirement with the
other service preserved. Source development does not accept external gates.

## ADR 0094 — Finite owner-funded custody coordination (2026-11-07)

Implement a local coordinator over the existing scoped custody protocol, without
changing persisted job/runtime identities, application rules or public authority.
An authenticated owner reviews immutable terms: exact network/pin/assignment,
content root and chunk set, payer, eligible provider keys, slot target, finite
attempt count, expiry, lease/sample bounds, per-attempt and total debit ceilings.
Approval persists those exact terms. No demand report, advertisement, refund or
restart replenishes the ceiling. Each attempt consumes its full approved ceiling
atomically with insertion of the ordinary approved public request. Existing
proof, quote, sequence, one-use execution and settlement checks remain mandatory.
A stopped plan cannot create another attempt; stop also requests cancellation of
its unfinished requests, subject to existing finalized cancellation semantics.

Only explicitly consenting caches acquire content through ADR 0092. The manager
selects actual signed custody offers from those peers once they hold the selected
chunks. It does not authorize a third-party paid transfer or turn a hint into a
verified replica. Selecting a new willing provider repairs the funded placement;
finite repeat rounds renew sampled retention. No continuous coverage is promised
between settled rounds. Distinct keys are not independent operators. The UI must
show pending/failed attempts and historical outcomes separately from current
availability. No paid placement bandwidth or automatic unlimited global archival
mandate is claimed. Third-party paid placement remains a separate typed-service
extension if required beyond owner-consenting cache repair.

Persist policy ceilings and attempts in an additive work-journal migration with
bounded capacity and no deletion/reset shortcut. Network/pin/assignment changes
stop new work until a new owner review; old funding drains under its original
authority. Clock rollback fails closed using a retained high-water mark. Pause,
expiry, fresh admission and available-balance checks apply before every attempt.
Use focused atomic-budget, restart, replay, stop-race and scope tests, then actual
peer/desktop integration. These checks do not accept external P11/P18 gates.

ADR 0094 local campaign correction: the first actual rules-8 custody-renewal run
preserved requester approval through SIGKILL, but several witnesses missed the
unchanged timed-sample bounds. Provider logs show repeated proof synchronization
before answers; the proof renewal path redundantly fetched the same fresh head
while background synchronization already ran every second. Add a single bounded
in-process copy of the last successfully synchronized bundle, scoped to data
directory, pinned profile and account, reusable for at most two monotonic seconds.
Custody preparation must independently reverify its proofs against the original
journal's CURRENT durable head, freshness, clock and conflict guard. Missing
watches, advanced heads or failed verification fall back to normal synchronization.
This cache cannot authorize a different root, revive a grant, bypass a finalized
witness start or extend any sample/execution/finality deadline. It is lost on
restart; no protected journal or immutable candidate is changed. Preserve the
failed campaign and verify a fresh run before making any completion claim.

ADR 0094 consent-history continuation: remove lifetime exhaustion of the bounded
128-policy journal through signed, chained local audit batches. Preserve sixteen
recent policies and all unfinished requests. Only stopped, expired or exhausted
policies whose owner-review window is older than five minutes and whose attempts
all have terminal outcomes may retire. A global owner-bound monotonic clock floor
survives retirement; approval and attempt insertion check it, so old confirmations
cannot revive after their rows retire or after wall-clock rollback. Retire at most
sixteen policies per batch, retain thirty-two signed batches and a permanent head;
explicit export/verification preserves audit copies. This is local consent audit,
not public finality or permission to reset any funded request. Existing request
and settlement archives remain separate. Migrate additively to work schema 7 and
test retirement, stale confirmations, restart, tamper and unfinished preservation.

ADR 0094 additional custody batching: a third proof-source fixture increased
refresh traffic enough to hit bounded queues and timed-sample failures. Keep that
failure visible; no queue or deadline is widened. A prepared custody batch now
owns one durable verifier handle under the existing synchronization lock, reusing
it for renewal and the bounded sample set. Each operation retains its original
transactional freshness/conflict/one-use checks. This avoids repeated journal
opens and audit verification inside the same already-serialized proof batch.
The replacement fixture uses a separate thirteenth contributing peer with two
remote proof sources; proof-source/contributor overlap with three sources remains
an observed availability limitation, not a passing scalability claim.

ADR 0094 range-response correction: campaign f preserved crash identity, finalized
the first lease (charge 5/refund 5), repaired all replacement chunks under owner
consent and started the second lease after stopping the old provider. Two second
lease witnesses aborted on a transport's two-second timeout during chunk reads;
two completed, insufficient for quorum. A range read now retries the exact same
challenge/offset within its ORIGINAL sample deadline, with owner/freshness checks
before every retry. The provider's existing twice-the-chunk response-byte ceiling
counts every read, including lost replies. Do not re-admit, restart a sample,
extend deadlines or weaken quorum. Preserve f as incomplete renewal evidence and
verify a fresh campaign.

## ADR 0095 — Explicit funded model-validation work (development)

Use a separate typed validation job and service identity for the existing fixed
SmolLM2 CPU validation suite. Bind the exact signed proposal digest, proposer,
model, installed adapter identity, governed assignment, payer, provider and nonce.
One completed validation is one quoted provider unit; payment still requires the
existing funded role starts, independent recomputation and final decision quorum.
A proposer may fund validation but cannot execute or review its own proposal.
Reviewers/adjudicators must also be distinct from that proposer. This is not
payment for a favorable vote, a self-reported check or existing registry approval.

Do not require an admission certificate to validate a proposal: that would make
initial admission circular. The eventual separate broker purpose must require
the exact eligible signed proposal and fresh original funded scope, owner
validation opt-in and a durable one-use admission. Only the pinned existing
architecture/artifacts and fixed prompt/token suite may execute. Independent
registry votes remain separate and may only follow that validator's own actual
validation. A payment certificate must never manufacture model admission.

Preserve existing inference worker, runtime, suite, manifest and wire identities.
Additive job/quote/evidence versions reject cross-purpose use. This increment
starts with read-only bounded job/funding validation; it enables no execution,
funding route, admission or payment until broker, transport, requester and desktop
integration exists and has focused verification. Failed or unsupported validation
must remain explicit; successful-path fees cannot establish an arbitrary-model
claim or an independent security review.

ADR 0094 source-queue correction: campaign g still missed quorum, with a full
sample timeout and expired grant freshness. Inspection found that four admitted
P2P proof requests fed a single serial daemon RPC worker; expired callers could
leave obsolete work ahead of live requests. Serve at most the existing four
admitted requests concurrently, cancel construction when its reply receiver
closes, and retain a seven-second service ceiling matching the existing P2P
ceiling. Queue capacity, peer limits, frame limits, proof verification and trust
deadlines remain unchanged. Dropping the service aborts its bounded task set.
This is availability work, not a new source of proof authority. Preserve g and
require another actual run before claiming replacement success.

ADR 0095 integration constraints: an accepted paid-work decision means independent
executors agree on the bounded validation transcript and its derived verdict;
it does not mean the model is admitted. A completed negative validation can be
useful paid work. Unsupported artifacts and incomplete/failed runtime execution
produce no successful provider unit; existing review/decision fees and refunds
still follow the finalized reservation. Only separately eligible registry
validators may publish their own admission/rejection decisions after actual local
validation. A paid contributor need not possess political/model-approval rights.

Use a separate local broker purpose and typed envelope; enforce the fixed prompt,
token cap and installed adapter and bind the job to the canonical signed proposal.
The broker independently checks original funded registry/proposal authority and
consumes the ordinary durable work-line admission before launching its existing
isolated worker. Payment evidence must carry the typed job and complete bounded
transcript for independent recomputation. Until these paths exist, the new
settlement scope module is read-only and cannot authorize execution or payment.

ADR 0095 typed protocol continuation after public30: reserve validation evidence
version 5 and local broker purpose 6, with canonical bounded proposal/transcript
bytes and an exact funded job/intent/work-line/start nonce. Derive the model
verdict from the unchanged fixed event collector; a complete negative verdict
is distinct from an incomplete task. Bind canonical proposal bytes using
`dainet/funded-validation-proposal/v1`; consumers must independently verify the
signed registry record and original policy. Parsing alone enables no execution,
registry vote, funding or fee. Existing quote/dispatch/broker routes continue to
reject this service until their explicit integration is complete.

ADR 0094 capacity correction after public30: optimized campaign i copied every
replacement chunk, but its provider dispatch collided with volunteer cache work
on the single owner work permit. The already claimed dispatch was marked failed
before any custody start or one-use admission. Keep dispatch crash tombstones and
owner concurrency limits intact. A custody provider may wait at most 30 seconds
for that same permit before starting work, with immediate owner-pause cancellation.
Recheck owner policy and the pending funded scope after acquisition; existing
funding/sample deadlines and outer dispatch timeout remain unchanged. Background
cache repair still fails fast and cannot jump ahead of a queued permit waiter.
No failed or already admitted dispatch is reset or retried.

ADR 0095 broker integration after public30: purpose 6 now has an explicit local
proof-preparation route. Caller hints must name the local executor and contain
no proofs or model certificate. The daemon synchronizes the broker and its own
journal to the same independently verified head, verifies historical funding and
the exact eligible signed proposal, then forwards the typed envelope. The broker
repeats the original-scope/proposal checks, requires owner sharing and validation
opt-in, verifies the fixed manifest declaration and installed adapter, and consumes
the existing durable admission before isolated execution. It clears purpose and
proofs before worker handoff. Contribution does not confer registry voting rights.
Provider/quote/requester/decision/desktop integration is still required; this
local route is not an end-to-end paid-validation acceptance claim.

ADR 0095 service integration after public31: validation quote/dispatch carries a
bounded typed job and the exact signed proposal, using separate version 5 and
operation 71/envelope kind 25. Initial-proposal validation requires an eligible
proposal under the current governed registry, not prior model admission. Funded
execution and decisions retain the original registry and one-use scope. A quoted
provider unit is one completed fixed suite run. The provider evidence commits the
complete canonical transcript; independent workers compare normalized results,
not their distinct runtime job IDs or elapsed times. Matching recomputation binds
the exact provider evidence commitment; mismatch binds that provider commitment
and the independently computed result under a separate deterministic domain.
A negative model verdict with matching independent execution can receive payment.
No path publishes a registry admission vote merely because paid work settled.

ADR 0095 quote/desktop continuation after public31: version-5 specifications
permit at most 4,096 bytes, allowing the existing 2,048-byte proposal bound plus
its typed scope. Quote requests add at most 16 wrapper bytes; older specification
versions retain their 2,048-byte limit. The scoped-intent calculation now includes
version 5. Canonical parsing, exact signed specification hashes, participant
exclusions and one-suite provider units are unchanged. Validation prices and
owner execution consent are separate revision-bound settings; neither enables
sharing, changes resource allocation or grants registry votes. Desktop funding,
price and consent dialogs default to Cancel. Completed evidence is saved before
result publication and recovery signs only the preserved admitted result; it
never repeats execution. The controlled installed harness uses a separate payer/
proposer and provider, generates no prior model admission votes, and asserts that
successful paid validation leaves admission pending. This is a verification plan
until an actual run passes, not a claimed installed result.

ADR 0096 selects explicit application-v10/profile-v9 lifetime account totals after
public32. See the full decision in ../DECISIONS.md. Reservation rules remain 8;
legacy roots/profiles and journals retain their original semantics. New consensus
account records distinguish initial allocation, settled receipts/spending/refunds
and current reserve; fixed-width u128 lifetime counters are displayed as decimal
strings. Existing account proofs authenticate the records. Only authenticated
absence permits an all-zero record. No local-history-derived lifetime claim,
automatic balance migration or new monetary authority is introduced.

## ADR 0097 — Finite paid pipeline stages

After public33, implement public payment for the existing fixed two-stage CPU
pipeline under a separate runtime/suite and typed parent/stage commitment. Keep
existing model, worker and reference runtime identities unchanged. This adapter
supports only its declared two-layer GPT2 stage shape, vocabulary 16, embedding
32, two heads, context at most 64 and one to four generated tokens. It does not
claim SmolLM splitting, arbitrary-model support or useful trained-model quality
from the untrained fixture. Public execution requires exact governed admission.

An immutable owner-reviewed parent binds network/genesis/pin, assignment, model,
adapter, prompt, nonce, distinct stage providers, token cap, expiry, per-stage
ceilings and maximum total debit. Each paid stage consumes its full authorized
ceiling atomically with insertion of its ordinary funded request. Refunds do not
replenish authority; retries cannot silently create another attempt. Hybrid mode
executes stage one locally without payment and funds only the distinct remote
stage-two provider. All remote stage providers and the payer are excluded from
that parent's review and adjudication committee.

A typed stage job commits the exact parent, stage, generated-token prefix,
activation framing and previous normalized result commitment. Stage one produces
a finite bounded activation; stage two produces one bounded token/text delta.
Separate independently admitted CPU execution must recompute each paid stage.
Normalize local runtime job IDs and elapsed times while binding all semantic
inputs and outputs. Parsing a transcript or supplying a predecessor digest is
not execution, historical admission, parent consent or finality authority.

The requester advances only from its preserved independently verified preceding
result. A received activation is the explicit input purchased for stage-two work;
correct execution of that stage alone cannot certify the entire parent prompt.
Completed accepted stages may be charged even when a later stage fails, and the
approval must explain this. No same-intent computation is repeated after one-use
admission. Stop/pause/deadline prevents later allocation, preserving completed
charges and ordinary cancellation/refund handling. Recovery must preserve the
exact parent, consumed ceilings, dependencies and unfinished funded requests.

The first increment is a read-only scope/transcript kernel. Peer dispatch, broker
purpose, signer, quotes, durable coordination and desktop funding remain disabled
until their explicit integration is complete. Scope checks are not a claimed
paid pipeline implementation or an executed model result.

ADR 0097 protocol kernel: reserve purpose 7 and evidence version 6 for the fixed
stage service. Use specification version 6 with a 20 KiB bound for the exact
parent, up-to-4 KiB prompt and up-to-8 KiB activation; older service bounds remain
unchanged. Keep the 24 KiB complete signed-plan ceiling. The parent includes the
exact profile fingerprint, and the funding maximum debit equals its per-stage
ceiling. Parser/quote-library support alone enables no daemon quote or worker.
Runtime preparation and durable parent authorization must be integrated before
those routes are enabled.

ADR 0097 continuation: local purpose-7 execution now requires separate positive
pipeline prices, normal governed model admission and exact original funded
stage proofs in both daemon and broker. Typed provider start/result signing
uses the same fresh scope and durable exclusive sequence rules; result signing
requires an existing exact one-use runtime admission. These checks grant no
payment without independent stage recomputation and finalized decisions.

Work-journal schema 8 preserves all prior quote/dispatch rows while allowing
20 KiB pipeline specifications and 24 KiB dispatch storage. Versioned admission
retains 2 KiB legacy and 4 KiB validation specifications. Immutable parent
consent is bounded to 128 retained parents, each with at most eight stages.
Every allocation consumes the full stage ceiling atomically with the ordinary
request insertion; stop/restart/refund cannot reset it. The existing owner
consent clock floor also protects pipeline allocations. Exact successor inputs
are derived from preserved predecessor output; paid results advance only with
the journal's authenticated closed reservation, original assignment and exact
accepted evidence. Local hybrid stages reserve once before execution and never
receive payment. A crash before saved completion leaves an interrupted stage;
there is no silent same-parent rerun. History exhaustion fails closed pending
an explicit future consent-retention mechanism.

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

## ADR 0098 — Expired pipeline consent archives

After the immutable public34 freeze, remove the new finite-parent history lifetime
limit without resetting spending authority. Keep at most 128 active/recent
parents and retain at least 32 recent records. Retire only an expired parent with
no unfinished paid stage and no unresolved running local stage. Copy its complete
terms, stage identities, preserved transcripts and outcome summaries into a signed
local archive before removing active rows, in one transaction. Maintain at most
32 linked archive batches of at most two parents/2 MiB each. Export/verification
is audit only and can never restore consent, execution rights, balances or trust.

Advance the existing persistent owner consent clock to at least the retired
parent's expiry in the same transaction. Original bytes then fail approval's
expiry check forever, including after restart or cross-feature clock rollback.
Changed expiry/nonce/route requires a different explicitly approved parent.
Unfinished funding cannot retire; ordinary finalized financial evidence stays in
its existing authenticated settlement archive. Neither archive absence nor an
old signed export is permission to rerun work. Preserve the original signed
head/digest and reject stale concurrent retirement writers. No installed journal
or existing candidate is modified during source development.

This decision is separate from private paid-credit retention: private provisional
receipts still admit late contradictory evidence, so their conflict records and
balance projection cannot be deleted using an expiry-only consent rule.

## ADR 0099 — Public requester cancellation closeout

See full decision in ../DECISIONS.md. Cancellation persists intent only. No
terminal refund is recorded before authenticated final closure; deadline closure
without an accepted certificate returns the full reserved line amount, keeps the
request unaccepted and records the original cancellation flag. Charges plus
refunds cannot exceed the approved maximum, and unreserved headroom is not a
refund. This projection adds no authority to requester input.

## ADR 0100 — Windows and macOS desktop preview

See [the platform packaging decision](../DECISIONS.md#adr-0100--windows-and-macos-desktop-preview)
for the QEMU guest, platform targets and identity-preserving install lifecycle.
