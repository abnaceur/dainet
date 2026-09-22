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
