# Architecture decisions

## ADR-0001 — Preserve the implementation contract (accepted)

The user-supplied version 1.0 contract is authoritative. Markdown headings are presentation only; requirements remain unchanged. Milestones execute sequentially, starting with M0 and host packaging in M1. No production functionality is claimed by the initial skeleton.

## ADR-0002 — Reproducible M0 toolchain (accepted)

The host has no Rust installation. Use Rust 1.85.1, edition 2021, pinned in `rust-toolchain.toml`, with the official `rust:1.85.1-bookworm` development container as an alternative to a host toolchain. This is a known stable baseline, not a claim to use the newest Rust release. Record the pulled image digest in DEVELOPMENT.md. The development image explicitly installs rustfmt/Clippy, which are absent from the official base. Use host networking only during the image build to avoid the observed container-network download timeout. Review compatibility and security before introducing dependencies at M1; upgrade the toolchain deliberately when needed.

M0 has no third-party Rust dependencies. Cargo.lock is checked in. Only CLI and daemon crates exist initially; add remaining contract crates with their implementations at the appropriate milestones. Do not introduce nonfunctional libraries to imply completeness.

## ADR-0003 — Project license (pending owner decision)

M0 requires a license choice. The empty repository provides no existing license or copyright attribution. The owner has been asked to select Apache-2.0, MIT, or AGPL-3.0-only (or provide another choice). No license grant is presumed. Packages are marked `publish = false`. M0 remains unaccepted until the selected license text and metadata are installed.

## ADR-0004 — CI acceptance evidence (pending infrastructure)

Contract §28 requires milestone tests to pass in CI. A GitHub Actions skeleton runs the same checks as local development and separately requires LICENSE. No Git remote or CI run has been supplied. Local container success is recorded as local evidence only. No remote is created or public release published by this initialization.

## ADR-0005 — Resume with implementation defaults (accepted, 2026-09-12)

The owner instructed the agent to proceed end to end after being informed of the pending M0 choices. Select the previously suggested Apache-2.0 license as the implementation default; the owner did not explicitly name a license. This supersedes ADR-0003. No external publication occurs.

Use nektos/act 0.2.80 to execute the actual checked-in CI workflow locally, retaining run evidence. The contract requires CI but does not require hosted GitHub infrastructure. This supersedes the remote-only assumption in ADR-0004; a plain local check script is still not CI evidence. See https://nektosact.com/usage/index.html for runner usage. All required job checks execute; no acceptance check is skipped.

## ADR-0006 — M1 local control and packaging (accepted)

Use a permission-protected Unix socket with bounded length-prefixed Protobuf messages for local control. TOML is strict, versioned, and sharing remains disabled. Socket ownership is the service account; operators access system mode through sudo -u dainet. User mode uses XDG paths. M1 does not generate an Ed25519 identity ahead of M2.

Build Linux x86_64 binaries against musl so Ubuntu 22.04 is not bound to the Debian build host's newer glibc. Package upgrades preserve dpkg conffiles and application data. Ordinary removal and even direct dpkg purge preserve state/cache; the explicit uninstall helper confirms exact default data paths before removing them. Custom paths are never automatically purged.

Release signing requires a caller-supplied key and independently trusted verification keyring. Development signatures are labeled as such; they do not establish a public release authority.

Installer acceptance uses disposable full-system QEMU/KVM guests running systemd. Docker may contain the VM tooling, but the package must install in the guest OS, not just a process container. No host service or host package installation is required.

## ADR-0007 — M2 identities and local durable security state (accepted)

Use Ed25519-dalek strict verification and a 32-byte OS-random secret stored atomically as mode 0600. Node IDs are `ed25519:` plus lowercase public-key hex; later transport IDs must map to this same key rather than replace identity. Malformed existing keys fail closed and are never regenerated silently.

Signed envelopes use canonical Protobuf, explicit protocol/version/kind, issuer public key, per-kind positive sequence, 32-byte nonce, issue/expiry timestamps, BLAKE3 payload commitment and Ed25519 signature over a fixed domain prefix plus canonical body. M2 TTL is capped at 24 hours and future issue-time skew at 120 seconds. Decode/re-encode equality rejects unknown, duplicate and alternate encodings. Verification alone does not establish issuer authorization.

SQLite WAL transactions persist replay nonces and sequence high-water marks before action. Strict sequence order is per issuer and message kind in the M2 admission interface; future receipt reconciliation must use its own idempotent receipt store rather than incorrectly applying announcement ordering to historical receipts. The local audit journal has append-only triggers and bounded read APIs. Provisional credit settlement is not implemented by this journal.

Diagnostics are an allowlisted summary archive, not a copy of the data directory. Private keys, raw database files, message payloads and environment variables are never included. M2 does not enable untrusted peer execution.

## ADR-0008 — M3 private transport and discovery (accepted)

Use rust-libp2p 0.55 with Noise/TCP/Yamux and QUIC, Kademlia, identify, ping, AutoNAT and bounded connections. Network participation is opt-in in configuration; sharing stays disabled. A private allowlist binds transport peer IDs to the existing Ed25519 node keys. Normal default startup remains local-only. Records are canonical signed capability envelopes with short TTLs; neither bootstrap nor the DHT owns balances or scheduling.

Preserve the M2 node ID and seed format. Add a transport-key adapter that derives the libp2p keypair from the same seed. Durable outgoing sequence allocation and operator peer bans require a forward-only SQLite schema migration. Discovery tests use separate daemon processes with independent state and stop the introducing bootstrap process after peers have discovered one another.

Cargo's MSRV-aware fallback resolver is enabled locally to keep transitive dependencies compatible with the pinned Rust toolchain; Cargo.lock remains authoritative.

M3 dependency compatibility evidence: multibase 0.9.3 introduced base45 3.2.0, which uses slice::as_chunks unavailable on Rust 1.85 but did not supply usable MSRV metadata to the resolver. Pin multibase 0.9.1, an allowed version of multiaddr's dependency, instead of bypassing checks or patching cryptographic code. The lockfile and explicit constraint preserve this resolution.

## ADR-0009 — M4 immutable manifest and store boundary

The model ID hashes canonical Protobuf manifest bytes (including proposer public key, excluding its detached signature). Unlike expiring announcements, immutable manifest signatures have no wall-clock expiry. BLAKE3 domain tags distinguish chunks, Merkle leaves/nodes and manifests. Ordered file entries retain artifact hashes and ordered chunk references; no peer-supplied path is used as a storage pathname. Initial limits are 128 files, 16,384 chunks, 1 MiB canonical manifest, and configurable 4 KiB–64 MiB chunks. This permits large artifacts without loading them into daemon memory. Admission remains a separate M6 state; importing or fetching does not admit a model.

Store metadata uses a separate bounded SQLite database and private content directories. Verified bytes are atomically published before inventory; partial objects reserve their entire expected size against the quota. Protected manifests (pins and unexpired leases) retain their chunks. Offline objects remain unadmitted and cannot execute. Network transfer and inventory will be integrated after the local integrity primitives pass their required tests.

## ADR-0010 — Isolated reference runtime (M5 in progress)

The node daemon remains unprivileged. A separate local broker accepts bounded authenticated requests from its service UID and starts fixed-code workers as `dainet-worker` via transient systemd services. It does not accept commands, images or arbitrary code. Per-job read-only model materialization keeps node identity and peer state out of the worker mount namespace. systemd enforces CPU, memory, task count and wall-clock deadlines; the broker enforces aggregate reservations and owner policy. The first adapter is a narrowly bounded GPT-2 family backend with generated project-owned tiny weights.

The Python runtime is isolated in a separately installed, pinned virtual environment; system Python is unchanged. Reference APIs: [PyTorch previous versions](https://docs.pytorch.org/get-started/previous-versions/), [Hugging Face model loading](https://huggingface.co/docs/transformers/main_classes/model), and [GPT-2](https://huggingface.co/docs/transformers/main/model_doc/gpt2). Model loading uses local files, safetensors and a fixed adapter, with remote code disabled. This decision does not enable public community execution.

## ADR 0011 — Controlled model admission with durable signed history

M6 uses an explicit local trust policy containing eligible proposer and validator public keys, a network name and quorum of at least two independent validators. Its canonical hash binds every registry object; changing a persisted policy requires an explicit migration. Owner-enabled validation is a separate local execution purpose for the fixed GPT-2 reference adapter. Ordinary model selection under a registry policy requires a locally verified admission certificate. A proposer cannot count as its own validator. The reference suite is deliberately the project-owned tiny GPT-2 fixture with fixed greedy token IDs; this is not arbitrary-model validation. Decisions are immutable signed Protobuf records with bounded append-only history, sequence numbers and nonces. Rejection and vote revocation remain auditable. Transport announcements retain TTLs; durable decisions do not expire merely because a node was offline. Policy and runtime interfaces remain separate from content IDs and future governance.

## ADR 0012 — Direct signed offers and completed-work receipts

M7 uses private peer request/response operations for offer solicitation, reservation, token polling, cancellation and receipt acknowledgment. The requester selects a route; the node daemon supervises only its own resources. The existing signed envelope domain uses kinds 3–8 for typed work objects; live messages enforce expiry, while retained receipts verify the same signature and envelope constraints at their signed issue time. This does not supply a trusted global timestamp. Inbound work nonces and per-kind sequence uniqueness are durable and tolerate out-of-order delivery of distinct valid messages. Completed token units are priced at one provisional unit each; no partial work is billed. Signed receipt agreement precedes balance projection in M9. Provider disappearance may produce explicit bounded failure, as authorized by contract §17. Local generation continues to use the same isolated worker.

## ADR 0013 — M8 fixed two-stage reference pipeline

Use a new immutable `gpt2-pipeline-v1` manifest with stage boundaries [1,2], fixed two-block GPT-2, separate stage safetensors, and shared config/tokenizer. Existing content IDs remain unchanged. Whole execution of this format reconstructs the reference state; stage execution materializes only its selected artifacts. Stage 1 owns embeddings and block 0; stage 2 owns block 1, final normalization and output projection. Only the selected stage's modules and weights are loaded.

For the controlled POC, each stage call recomputes full context without KV cache, runs in the established isolated worker, and completes a signed one-unit stage receipt. The requester routes two distinct providers (or its local first stage plus one remote provider in hybrid mode), carries bounded float32 activations and generated token IDs, and sequences greedy generation. Limit pipeline output to four tokens and context to 64 tokens, with a total owner deadline. Cold worker startup is expensive and measured; this adapter establishes correctness and actual sharding, not interactive performance. A failed stage terminates the parent stream explicitly. Completed acknowledged stages remain useful billable units; failed stages produce none. No arbitrary remote code or public-network exposure is introduced.

## ADR 0014 — M9 controlled provisional accounting and reputation

Use a bounded local append-only evidence store with a deterministic set-union reconciliation interface, not a blockchain or central balance server. Pricing version 2 work receipts transfer non-monetary units between the requester and provider; old pricing-1 M7/M8 receipts remain audit evidence and do not automatically become spendable assets. An admission certificate for actual independent reference validation authorizes eight provisional units per approving validator per immutable model, deduplicated by model and validator. Genesis policy already authorizes this validation work. No online-time reward or arbitrary faucet exists. At most 4096 accounting evidence objects are accepted per local POC store.

Reserve local budgets before work. Pipeline parents reserve their maximum remote stage cost and allocate it to child jobs, so child work cannot spend that budget twice. Reconcile signed evidence directly with peers, including model-bound validation certificates. Missing history is visible; conflicting receipts are retained as disputes. A deficit or conflict freezes spending in the affected local ledger view rather than guessing an ordering or last-write-wins result. These rules do not prevent cloned identities or colluding peers from creating global conflicting history; they detect divergence after exchange. The configured private validator set remains a trust boundary, and validation rewards are not Sybil-resistant global issuance.

Reputation derives separate dimensions from admissible receipts, independent validation certificates and bounded direct observations. Evidence decays toward uncertainty and is deduplicated. Availability loss does not imply incorrect computation. Role thresholds are configurable policy and cannot replace independent model quorum or mint credits. Scheduling can prefer observed completion reliability while retaining local resource and admission checks.

## ADR 0015 — Controlled autonomous custody repair (M10)

Each opted-in node independently tracks configured admitted roots, probes signed short-lived custody leases, and repairs missing complete copies through existing verified chunk transfers. Candidate ordering derives from root/node hashes with jitter and repeated health checks; no elected repair leader exists. All local limits and pause override repair. Whole-copy custodians complement existing stage-only compute peers. Target replicas are capped and grow with distinct recently observed signed requesters; region labels are operator assertions, reported as unverified diversity.

Configured independent validators challenge a random chunk range after a minimum lease age. A signed lease, unpredictable signed challenge, signed byte answer and validator acknowledgment form bounded custody evidence. One base unit plus at most two scarcity units per root/custodian/hour is eligible, deduplicated across validators. This shares the POC's configured-validator trust boundary and is not proof of independent physical copies or globally final issuance. Lease signatures and model IDs remain distinct; manifests and existing identities are unchanged. New protocol kinds and versioned custody messages are additive, with a private-network version bump.

## ADR 0016 — Dependency review and restricted ML config

Upgrade the compatible direct Rust soundness fixes and setuptools. Preserve the pinned narrow ML backend while rejecting executable model configuration before constructing GPT2Config. General Torch/Transformers advisories remain recorded with exact exposed-path analysis, not suppressed. The release remains a private reference POC; enabling new architectures, conversion/training, DNS or date parsing requires reassessment. Use a current separate audit tool without changing the application toolchain solely for auditing.

## ADR 0017 — Avoid compiling unused ML modules during installation

The final four-VM setup twice exceeded its six-minute installer budget; isolated dependency resolution succeeds. Pip eagerly compiles every Python module in the general ML distributions, including the many model families this adapter never imports. Install wheels with `--no-compile`; Python compiles imported modules when needed, and the existing actual-runtime import/inference gates remain mandatory. This preserves hash verification, dependency resolution and worker isolation. Network job deadlines are unchanged. Timeout diagnostics now retain bounded setup output.

## ADR 0018 — Preserve private accounting while specifying public economics

The owner's confirmed useful-service pricing and contribution-first onboarding
are recorded in public/CREDIT_POLICY.md and public/DECISIONS.md P-007. Add bounded,
authenticated account inspection to the independent desktop foundation. Reuse
the existing journal's inclusion/dispute rules and label its grants and balances
private/provisional. No journal migration, identity change, public faucet or
settlement engine is introduced. Public supply and validator authority remain
separate unresolved gates rather than new discretionary operator privileges.

## ADR 0019 — Pinned trained CPU model for local onboarding

Continue the independent desktop/runtime foundation with the previously proposed
SmolLM2-135M-Instruct candidate at publisher revision
12fd25f77366fa6b3b4b768ec3050bf629380bac. The new adapter accepts exactly the pinned
config, tokenizer and safetensors hashes; constructs LlamaConfig from selected
primitives; forces eager CPU execution; and implements the publisher's one-user
chat format without executing a downloaded template. Limit context to 512 tokens,
output to 32 tokens, and require a 2 GiB worker memory allowance. GPU and sharded
execution for this adapter remain rejected pending separate validation.

Existing model IDs, GPT-2 pipelines, validator policies and journals are unchanged.
The catalog downloader verifies fixed upstream bytes with bounded resumable HTTPS
transfers and retained publisher metadata. A local owner-authorized model is not
network-admitted. The original fixture validation suite remains strict. Enabling
this trained model through a registry requires a separately specified independent
validation suite; the local path cannot silently substitute for it.

The larger model exposes separate cache and temporary-job filesystems. Check the
selected artifact size plus the owner's disk reserve on the actual materialization
disk-backed scratch filesystem. Keep large copies out of `/run` tmpfs, whose memory is charged to the small broker cgroup. Preserve systemd process/memory/deadline isolation.
Actual CPU reference comparison and clean installed-system inference are required
before packaging this adapter as a verified candidate.


## ADR 0020 — Retry discovered peers and bound trained-model scratch storage

The first trained-candidate source workflow passed build/unit/lint checks but
failed its TCP discovery scenario; a direct rerun passed. Inspection found no
periodic retry for failed application dials: reconnect depended on a fresh
routing update, and signed capability addresses were not retained for dialing.
Retain validated capability/configured bootstrap addresses in the existing bounded
journal and retry disconnected, allowed, unbanned peers every five seconds at
most. Signature/replay checks precede address persistence. No public ingress,
allowlist bypass, signing domain or network protocol version changes.

A trained model's 259 MiB materialized weights cannot reside in `/run` tmpfs
under the 128 MiB broker cgroup. Use root-private `/var/cache/dainet-runtime/jobs`
for disposable disk-backed copies, checking actual free space plus the owner's
reserve. The broker's existing memory limit remains unchanged. On restart, stop
only matching DAInet scratch-job units and remove verified-name scratch directories;
unexpected entries fail closed for inspection. No identity, model-store or journal
migration occurs. Normal uninstall preserves this cache; explicit purge displays
and removes its exact path. Installed broker-crash recovery must verify cleanup.

## ADR 0021 — Read-only catalog handoff to the identity owner

The first real Polkit/GTK activation exposed an intended privilege drop: model
import/signing runs as the node account, not root. Keep the root helper's verified
snapshot root-owned, with group `dainet`, files 0440 and directory 0750 only after
all hashes verify. The node can read/sign/import but cannot change snapshot bytes.
No private key enters the GUI or the catalog helper. Add the distro SVG loader
needed to render GTK state indicators on otherwise minimal Linux installations.
## ADR 0022 — Isolated draft governance application and durable replay

Continue authorized public P02 design through `dainet-governance`, with bounded
canonical Protobuf commands, real Ed25519 checks, committee/epoch binding,
candidate consent, explicit quorum/review/activation rules and deterministic
upgrade handling. Its separate SQLite journal accepts caller-ordered blocks and
verifies replay, never finality. No consensus engine, production profile or public
reward is enabled; no released identity, model or accounting format changes.
Details and remaining authority boundaries are in
`docs/public/GOVERNANCE_APPLICATION.md` and public decision P-010.

Public increment P-019 adds experimental fresh-hold/one-shot work admission and
an additive client-trust schema v2 migration. See docs/public/DECISIONS.md and
docs/public/PAID_WORK_AUTHORIZATION.md. It does not enable installed public work,
change existing private balances or replace the pending work-verification gate.

The required storage-resume fixture exposed a CLI/daemon race during this increment.
Stopping the CLI did not cancel an in-flight daemon append, which could atomically
rename the partial chunk before the test's snapshot. The fixture now freezes the owned daemon,
records a nonempty incomplete chunk, kills it, and verifies real restart/resume and
corrupt-provider fallback. No product deadline or test acceptance assertion was
weakened; the failing source run and focused passing rerun are retained.

A subsequent source run reached resume but failed the fetch after requester restart.
The fixture's original connection predicate could pass on an empty peer list and
was never repeated after restart. It now requires both named providers to have
fresh authenticated connections within the existing 30-second bound before fetch,
and reports bounded CLI stderr on failures. The second failed source log is also
retained; corruption, two-provider contribution and byte-exact resume still apply.

## Experimental reference execution and clock floor

See [public P020](public/DECISIONS.md) for the consumed execution context, existing
daemon/broker handoff, real reference rerun and additive client journal v3 clock
floor. Public cancellation fairness, governed suites and validator funding remain
unaccepted. The installed private package and balances are preserved.

See public decisions P021/P022 for package permission normalization and isolated
standalone settlement v2 start/cancel ordering. Desktop15's installed reference
execution and all three installer baselines pass locally. New start rules remain
excluded from combined v1–v3 and installed public authorization.

Public P023 records combined genesis v4 and an explicit ordered-start commitment
marker. The focused/source/four-engine checks pass; durable local nonce generation
and v4 consumed runtime grants are still the next boundary. Legacy histories and
desktop15's immutable private package remain unchanged.

## ADR 0023 — Production profiles are a separate, explicitly enabled trust domain

Add `production` as a distinct profile, top-level configuration and P2P mode; do
not reinterpret `permissionless-testnet` as production. A production configuration
must set `production_enabled = true`, use the production P2P enum, pin the exact
profile fingerprint, and supply at least two distinct HTTPS finality/query sources.
Private and testnet modes reject the production switch. Finality sources are part
of the canonical profile fingerprint but never supply the checkpoint or genesis.
This is dormant code capability only: it does not set a readiness flag, migrate
testnet/private balances, or satisfy P16–P18 release and deployment gates.

## ADR 0024 — Pin complete finality initialization parameters in the profile

The checkpoint hash alone cannot initialize a light client without trusting a
query source for its chain, height or freshness policy. Bind the derived chain ID,
positive checkpoint height, bounded trust period and maximum accepted header age
inside the same canonical network profile and fingerprint. Query sources may
supply the matching light-block bytes and proofs, but cannot choose these values.
Changing any value creates a different profile fingerprint; no automatic profile
or balance migration is introduced.

## ADR 0025 — Daemon-owned bounded finality synchronization

Run public finality synchronization inside `dainetd` rather than requiring users
to move light-block and proof files. The daemon initializes only from the pinned
profile checkpoint, queries every configured source over the profile-validated
transport, disables redirects, bounds time and response bytes, and requires at
least two sources to return the identical candidate header. It advances the
existing durable verifier and verifies account, reservation, assignment and
policy proofs against its authenticated application root before an atomic
owner-only snapshot becomes visible to management clients. Any disagreement is
an explicit conflict; insufficient sources are unavailable. Cached snapshots
remain display-only and cannot authorize a spend. Transaction signing requires a
separate fresh-finality authorization boundary before public spending is enabled.

## ADR 0026 — Loopback-only finality query source

Provide a small validator-side query service instead of exposing CometBFT RPC or
ABCI. It binds numeric loopback, queries numeric loopback RPC with strict time and
byte bounds, assembles a complete signed light block from commit/current/next
validator responses, and returns the committed account inclusion proof. A reviewed
HTTPS reverse proxy exposes only the finality route. The daemon requests explicit
successor heights and recovers its cursor from the durable verifier, preventing a
missed block or restart from silently skipping the adjacent-header checks. Query
operators remain untrusted witnesses and gain no consensus or governance power.

## ADR 0027 — Durable fresh-finality funding authorization

Pin the reservation-book genesis and governed work-policy ID in the network
profile because neither may be selected by a query source. Public funding signing
re-fetches independent finality, verifies the local account, assignment and active
policy against that root, requires the next finalized account sequence and enough
available balance, then validates the complete existing rules-v3 funding envelope.
The verifier atomically records `(payer, sequence, intent, signed bytes)` before
returning the signature. Exact retries return the same bytes; another intent at
that sequence, stale finality, policy mismatch or insufficient balance fails.
Disk/UI snapshots remain display-only. The local CLI is a diagnostic/automation
surface; desktop construction of funding terms remains separate work.

## ADR 0028 — Restricted submission and finalized lifecycle observation

Submit an authorized funding transaction only through an explicitly configured
numeric loopback CometBFT RPC endpoint. The client bounds transaction/request and
response bytes, applies one deadline to connect/write/read, rejects chunked or
non-success responses, requires successful check and execution codes, and verifies
the returned transaction hash against the exact submitted bytes. Persist the
transition through `submitted` and consensus-reported `included`, but never call
either final. A later daemon finality cycle marks it `finalized` only after the
same reservation intent has a valid application proof under witnessed durable
finality. Query-source restarts may temporarily lack old application proofs; they
may return the signed light block alone so the durable verifier catches up one
adjacent height at a time, while authorization remains unavailable until proofs
are again present. This does not expose CometBFT RPC or equate inclusion with
finality.

## ADR 0029 — Bounded point-to-point settlement artifact transport

Carry the seven required settlement artifact classes over the existing bounded
libp2p request-response transport, not gossip. Operations 60–66 map one-to-one to
signed-envelope kinds 13–19 for provider result, evidence reference, reviewer
vote, review certificate, challenge, adjudicator vote and adjudication certificate.
Every canonical artifact binds the network ID, pinned profile fingerprint and
reservation intent. The authenticated libp2p peer must match the envelope signer.
All size, signature, expiry and context checks happen before the durable replay
journal and bounded 1,024-item inbox are atomically changed. This increment is a
transport/inbox boundary only; it does not fabricate votes or declare daemon
review/adjudication orchestration complete.

## ADR 0030 — Aggregate only finalized, funded decision fragments

Move decision-fragment aggregation into the settlement library so daemon and
diagnostic paths share exact checks. Aggregation requires a fresh finalized
reservation and assignment, an active phase/deadline, independently funded exact
role starts, distinct authorized committee keys, valid vote signatures, identical
verdicts and the existing two-thirds-plus-one quorum. The daemon worker reads the
bounded durable inbox, aggregates only review/adjudication vote operations and
submits the resulting existing application operation over loopback consensus.
Failed recomputation is never converted into a rejection here; vote creation still
belongs to the independent execution path. The ordered application revalidates
the complete certificate and finality remains a later observation.

Validate each single-vote fragment independently before quorum selection. Exact
retries from one voter are deduplicated, malformed or unfunded extras are ignored,
and only votes over one byte-exact decision are aggregated. If two distinct valid
decision groups both reach quorum, submit neither and report the conflict. Thus an
extra Byzantine message cannot poison an otherwise valid quorum, while the daemon
also does not choose silently between conflicting quorums.

Completed reservations are removed from the daemon's bounded finality watch list
only after a valid finalized proof reports zero remaining funds. Missing views,
source failure or unfinalized inclusion never prune an intent. The management
snapshot exposes the bounded settlement-inbox count for operational visibility.

## ADR 0031 — Bind reservation watches to payer and intent

Reviewer and adjudicator nodes are not the payer, so an intent-only watch cannot
construct reservation query context without guessing authority. Every signed
settlement artifact now carries the payer as well as intent, network and profile.
The daemon persists bounded `(payer, intent)` watches. The source returns that
payer only as query context; the existing proof verifier must still prove the
reservation under the finalized root. The separate top-level account proof remains
for the local role identity. Legacy intent-only watches migrate using that actual
local identity.

## ADR 0032 — Daemon-owned finalized role starts

When contribution is enabled and the daemon is not paused, a locally assigned
reviewer or adjudicator may start only from a fresh independently witnessed
reservation snapshot. Reuse the existing durable finality role-start signer: it
checks committee membership, funded line, exact work ID, active phase/deadline,
local finalized account sequence and absence of an earlier start, then reserves
the sequence and random nonce before exposing signed bytes. Submit the resulting
application transaction only over the loopback consensus bridge and wait for a
later finalized reservation proof before any recomputation. Disabled/paused
contribution never starts role work.

## ADR 0033 — Role-scoped public settlement artifact egress

Keep node-key transport signing inside the daemon. The owner-only CLI may supply
one canonical artifact and target peer, but the daemon sends it only when a fresh
finalized reservation binds the artifact payer/intent, the local identity is the
provider/reviewer/adjudicator/challenger allowed for that artifact kind, and the
target is a funded participant. Validate the embedded authority signature before
advancing the transport sequence and require the remote durable-inbox envelope ID
as the acknowledgment. Cache the exact signed envelope durably for its bounded
lifetime so retries reuse one sequence, nonce and inbox entry; do not suppress
new wrappers at the receiver and thereby lose sequence-reuse evidence. Distinct
payloads remain separate evidence. Delivery is not a vote decision,
consensus inclusion, finality or payment.
The outbox table is an additive cache in the existing job journal; it does not
rewrite jobs, receipts, inbox evidence, identities or private/public balances.

## ADR 0034 — Inline provider evidence and daemon-owned committee votes

Version the evidence-reference payload instead of changing the seven artifact
operations. Version 1 remains a content pointer for compatibility but cannot
drive automatic work. Version 2 carries the exact UTF-8 prompt, 1–32 token bound
and canonical length-delimited provider event stream inside the existing 49,152
byte artifact ceiling. Domain-separated commitments bind the raw transcript and
the complete bundle. A reviewer reconstructs the funded `ReferenceJob`, runs the
existing fail-closed transcript collector, and requires its result commitment to
equal the unique finalized provider result before local execution begins.

After an exact finalized funded reviewer/adjudicator start, the daemon may invoke
only the pinned installed reference adapter through its existing isolated local
runtime path. Record a one-shot execution tombstone after validating provider
evidence and before runtime handoff; a crash or runtime/configuration failure
produces no vote and does not cause an automatic rerun. A completed run that
differs from the authenticated provider transcript produces the protocol's signed
rejection; exact agreement produces acceptance. Persist the resulting artifact by
`(intent, phase, work_id)` before delivery, bind it to the finalized start nonce,
and reject any conflicting rewrite. Restarts reuse the vote rather than purchasing
or executing the funded role twice. Delivery targets only the relevant funded
committee plus payer/provider and still conveys inbox admission rather than
quorum, inclusion, finality or payment.

The prompt must be disclosed to independently assigned reviewers and, after a
challenge, adjudicators so they can reproduce this fixed workload. Transport
encryption protects it in transit from nonparticipants, not from those operators
or their local storage. Evidence egress permits reviewer destinations only while
initial review is active and adjudicator destinations only after a challenge;
payer/provider access does not add disclosure because they already supplied or
executed the prompt. This limitation must be visible before public spending;
the scheme is verification, not confidential inference.

## ADR 0035 — Finality-gated provider completion and reviewed desktop funding

Make governed provider completion one daemon-owned sequence: authenticate the
funded payer/intent and job commitment from fresh witnessed state, durably prepare
and sign the provider start, wait for its exact nonce in finalized state, consume
the one-use runtime admission, capture the canonical bounded event stream, and
sign the resulting commitment from a refreshed proof. Stage the matching evidence
artifact before submitting the result. The settlement worker may disclose that
artifact only after finalized state contains the same unique result. Successful
participant deliveries are journaled by operation, intent, peer and artifact hash,
so restart retries missing peers without republishing acknowledged evidence.
Pausing prevents new provider execution but does not strand evidence for already
finalized work. The manual completion command remains a recovery/operator path;
it must satisfy the same signed-result, funded-start and evidence checks.

Desktop funding uses a read-only daemon preview over the authenticated local
management boundary. The preview validates the complete unsigned v2 assignment,
role, deadline and charge structure against fresh finalized sequence/balance and
shows maximum debit, exact reserved amount, verification and prompt-disclosure
terms. Confirmation binds intent and maximum debit, then the daemon repeats the
preview before the existing fresh-proof signer runs. A cached desktop balance or
preview never authorizes spending, and cancellation sends no funding request.
The profile-pinned reservation genesis is part of preview validation. Available
balance is compared with the exact sum of funded role caps, which is what the
atomic ledger reserves; `maximum_debit` remains the signed upper ceiling and may
legitimately exceed that sum. The final signer and application independently
enforce the same genesis, exact reservation and ceiling relationships.

## ADR 0036 — Authoritative operator aggregation and controlled process workflow

The packaged aggregation commands call the same settlement-library validator as
the daemon and require an explicit authenticated state height. They read bounded
canonical regular files without following a final-component symlink, require
exact funded role starts, verify every signature and deadline, and create a new
mode-0600 output only after a byte-identical quorum exists. The compatibility
adjudication entry point shares this implementation instead of source-including a
second binary. Transaction construction remains separate from submission and
finality.

Keep the controlled process workflow as a source gate. Fresh committee identities
sign in distinct child processes, and the shipped aggregators/transaction builders
drive accepted review, rejected review, challenged adjudication, malformed and
minority rejection, provider equivocation, and durable journal reopen. This proves
the cryptographic/application orchestration boundary only. It does not replace the
installed pinned-runtime check or any independent, Internet, security-review,
release-custody, observation, deployment, or end-user acceptance evidence.
The same harness may select an explicit operator directory solely to verify the
exact binaries extracted from a candidate package; regular files with executable
mode are required. This does not turn package extraction into host installation.

## ADR 0037 — Authenticated peer finality transport for production

Supersede ADR 0023/0026 only for production finality transport. Production
profiles use schema 2, forbid HTTP(S) finality sources, and pin two to eight
distinct Ed25519 node identities. Every pinned finality identity must also have
an explicit bootstrap multiaddress in the same fingerprinted profile, so initial
proof retrieval does not depend on an undisclosed service or eventual discovery.
Schema-1 URL profiles remain a non-production compatibility format and cannot be
enabled as production.

Carry finality queries over the authenticated libp2p Noise session using the
separate `/dainet/finality/1` request/response protocol. Keep its 16 KiB query and
1 MiB proof-bundle limits separate from the 64 KiB store protocol, with eight
outbound requests, four inbound workers, shared per-peer rate limiting and fixed
deadlines. A pinned query peer supplies bytes, not authority: the daemon still
requires at least two matching headers and verifies the consensus chain and all
application proofs against the profile-pinned checkpoint and genesis. Query
failure, disagreement, malformed frames and insufficient witnesses fail closed.

A node serves the protocol only when its own identity is a pinned finality peer
and it has loopback-only CometBFT RPC configured. The peer-facing response does
not expose upstream errors. The old loopback HTTP helper remains available for
non-production compatibility and diagnostics, but a production client neither
configures nor calls it. This change supplies source capability only; it is not
evidence of independent operators, Internet reachability, validator quorum,
security review, observation, release signing or deployment.

## ADR 0038 — Reproducible founder seed without false operator independence

Provide a one-shot Docker deployment for the first peer-only network: four
equal-power CometBFT validators, four bootstrap/finality peers and two relay
peers. Four validators are required by the governed application's minimum
committee and strict greater-than-two-thirds verifier. Consensus RPC remains on
distinct numeric loopback ports; public proof queries use only authenticated
libp2p. The generated schema-2 profile binds a real application genesis, an
activated work policy, a post-activation checkpoint and a three-of-four registry
policy. The local installed identity receives an explicit finite genesis
allocation; private balances are not migrated.

Keep validator, governance, transport, adjudicator and founder profile-signing
keys in a private ignored deployment directory. Provisioning is create-new and
refuses existing state or occupied ports. The profile fingerprint receives a
detached signature by a generated founder key, whose public half is exported.
This establishes artifact integrity for an initial seed, not production signing
custody: same-host key storage has no separation of duties and cannot close P16.

The four containers intentionally count as one operator, one host and one fault
domain. Their public addresses are declared only as ingress targets and remain
unverified until firewall/NAT/VPN forwarding is tested from an independent
Internet host. Record those limitations in the generated deployment report and
leave P07 and P14–P18 pending. Independent operators replace or join the founder
set through the governed process; local multiplicity must never be reported as
independence or sustained production evidence.

Keep the initial signed profile immutable. A new checkpoint changes its
fingerprint and existing durable verifiers correctly reject an automatic reset.
Historical application proofs are reconstructed from the append-only validator
journal so a new client can advance from the signed checkpoint without relying
on a validator's in-memory retention window. A future profile/checkpoint rotation
requires an explicitly authenticated descendant-migration protocol; replacing a
configured fingerprint and deleting or resetting trust state is forbidden.

## ADR 0039 — Preserve signed ingress identity when VPN forwarding is insufficient

Do not rewrite the immutable founder profile, reset durable trust, or claim
public reachability merely because a VPN client displays a forwarded port. The
2026-09-22 Astrill check retained the owner-required always-on WireGuard tunnel,
confirmed egress through the profile-pinned `5.42.206.34`, enabled the single
shared-IP forwarded port `51173`, reconnected, bound a temporary listener, and
then observed zero reachable ports in an external full-range TCP scan. The
temporary listener was removed after the check.

Keep the founder seed and installed node running locally and leave the public
ingress gates pending. Astrill documents forwarding through OpenVPN, but the
installed Linux client offers OpenWeb, StealthVPN and WireGuard, and the owner
requires the current VPN connection not be disabled. A future protocol change
therefore requires an explicitly authorized maintenance window and fresh
external evidence. If it changes the public address or usable port, create a
reviewed descendant profile/network migration rather than mutating the signed
profile in place. A forwarding-capable dedicated/private address or a separately
reachable peer-to-peer relay/bootstrap is the preferred no-central-service path.

## ADR 0040 — Automatic direct-path discovery with peer relay fallback

Make public-mode connectivity adaptive without binding a node identity to its
current IP address. On startup the node listens on configured TCP/QUIC sockets,
attempts bounded UPnP router mappings, uses AutoNAT to learn externally confirmed
addresses, reserves circuits on the profile's peer-operated relays and enables
DCUtR direct upgrades. Recreate a lost relay listener on the existing bounded
five-second maintenance tick. Publish at most four signed, 60-second capability
addresses, reserving room for both confirmed direct and active relay paths.

Expose AutoNAT, UPnP and relay state and each connection's direct/relay path in
local control protocol v10. These fields are operational observations, not trust
roots. Keep private mode free of UPnP and public relay behavior. Preserve the
Ed25519-derived PeerId, profile fingerprint, settlement identity and durable
trust across VPN, interface and public-address changes.

This design removes manual port-forwarding as a requirement when UPnP, hole
punching or a peer relay succeeds; it cannot manufacture reachability when all
three are unavailable. A new node still needs one reachable bootstrap or relay,
as a trackerless BitTorrent client needs an initial DHT contact. Bootstrap and
relay peers remain replaceable transport infrastructure and gain no scheduling,
registry, governance, finality or accounting authority.

## ADR 0041 — Distinct deterministic admission for the pinned trained model

Do not treat local catalog activation of SmolLM2-135M-Instruct as network
admission. A network candidate must declare the separate
`smollm2-pinned-greedy-v1` validation suite and obtain the existing independent
registry quorum. Each validator verifies the signed content-addressed manifest,
the fixed Llama architecture/whole-model declaration, exact artifact list and
sizes, available 2 GiB memory allowance, and the worker's independently pinned
publisher SHA-256 hashes. It then performs bounded CPU greedy inference for the
fixed prompt `What is the capital of France?` and approves only the exact token
sequence `504,3575,282,4649,314,7042,30,2`, including EOS. The signed registry
evidence names that suite and exact sequence; all other approval evidence remains
invalid.

Keep the original `local-owner-smollm2-v1` manifest local-only so installing or
downloading the catalog model cannot silently opt it into community execution.
The suite does not enable GPU or SmolLM sharding. Whole-model community execution
requires one provider to hold all fixed artifacts. Cross-peer partial execution
continues to require an explicitly authored and independently admitted pipeline
model with fixed stage boundaries. Controlled host/VM validation is engineering
evidence only; it does not establish validator independence, production signing
custody, public reachability, security review, or production acceptance.

## ADR 0042 — Serve browser inference from the authenticated loopback node

Provide the richer Use AI workspace as dependency-free HTML, CSS and JavaScript
compiled into `dainetd`, rather than introducing a hosted web service. Bind it to
the already validated loopback gateway. Keep static assets unauthenticated and
all node data and actions bearer-authenticated. Ship no external scripts, fonts,
analytics or cloud account dependency. This preserves the peer-to-peer execution
architecture: the browser is a local client, while model work remains on the
owner's node or authenticated peers.

Allow the fixed desktop management helper to return only the configured loopback
launch URL after strict token-file checks. Carry the token in the URL fragment,
remove it immediately, never persist it, and independently validate the URL in
the desktop before giving it to the default browser. Use restrictive response
headers and text-only DOM insertion. Treat the local browser profile and its
extensions as trusted for this candidate; token isolation from a compromised
same-user browser is not claimed.

Require an explicit browser review before community or automatic execution. The
review states processing-peer prompt visibility and the maximum provisional
charge, but remains advisory: daemon admission, accounting and resource controls
are authoritative. Enable the loopback gateway for new packages; upgrades retain
existing operator conffiles. This is a public-testing source feature and does not
close public reachability, operator-independence, signing-custody, security-review
or observation gates.

## ADR 0043 — Compose longer Web AI responses from bounded jobs

Keep the established 32-token per-job protocol, runtime, evidence and accounting
limit. Do not raise it only at the browser boundary or make a longer response
look like one peer job. Instead, let Web AI plan an explicitly bounded response
of at most 128 tokens as one to four sequential jobs. Continue only when the
gateway reports `finish_reason=length`; stop when the model reports its natural
end, the user cancels, a job fails, or the reviewed total limit is exhausted.

For every continuation, submit the original prompt plus the received response as
an explicit assistant prefix. The runtime reconstructs the same bounded chat
prefix and generates only subsequent tokens; it does not ask the small model to
interpret a natural-language continuation instruction. Bind that prefix into a
distinct signed input-commitment domain and the authenticated provider acceptance.
Render newly received text as one response, but show continuation progress and
report when the overall limit was reached. Each job remains capped at 32 tokens
and receives no more budget than its own token cap. Community and automatic
review discloses the maximum number of jobs, total token/credit exposure and that
processing peers can read continuation context. Partial output remains visible
after cancellation/failure; it is not represented as a completed answer.

## ADR 0044 — Preserve stale trust and start a new candidate genesis

Do not turn a signed checkpoint update into an implicit light-client reset. The
first Internet-peer deployment exposed that the founder verifier journals had
reached their 4,096-header bound at height 4,438 from an immutable height-343
pin. Their one-day trust period subsequently expired. Replacing the configured
profile with a freshly signed height-31,000 checkpoint correctly failed with
`trust pin or policy mismatch; no automatic reset`; deleting the verifier
database or relabeling that replacement as a rotation would discard the only
locally retained trust chain.

Preserve the old founder state as failed operational evidence and create a new,
distinct candidate genesis for the controlled Internet proof. The initial
genesis/profile may include a previously created public peer identity, its
finite allocation and its reachable bootstrap/relay multiaddress. This is not a
balance import, independent operator, production migration or acceptance event.
It avoids a post-genesis profile mutation and lets every participant initialize
from the same immutable signed checkpoint. A future long-lived network still
requires an authenticated descendant migration/compaction design before the
header bound or trust period is approached.

Make the founder provisioner accept bounded, explicit extra bootstrap addresses
and finite allocations at genesis, and allow the installed node to use a fresh
network-specific subdirectory beneath `/var/lib/dainet` while preserving its
identity. Make the profile application helper reject any changed fingerprint;
it may safely reapply the same profile but cannot claim to perform the missing
descendant migration. The VPN remains enabled and unchanged throughout.

The first create-new attempt also remains abandoned: it signed height 22 while
the newly activated policy first had an inclusion proof at state height 23.
Having an account proof at the checkpoint is insufficient. Before signing any
new seed, the provisioner must now obtain non-empty committed inclusion proofs
for the activated work policy, governed assignment and every finite genesis
account at the exact checkpoint height. A failure cannot be repaired by swapping
the profile after clients have initialized.

## ADR 0045 — Bind the reference workload before signing genesis

A peer that advertises CPU capacity is not yet an executable public workload.
The governed assignment commits to one exact model, runtime and verification
suite, and the execution boundary rejects any different bytes. Random placeholder
commitments are acceptable only for settlement/protocol exercises; they cannot
support the requested reference inference test. The create-new provisioner may
therefore accept all three reviewed 32-byte roots together, never a partial set,
and binds them into genesis before policy activation and checkpoint signing.

For this controlled test the roots are the existing content-addressed
SmolLM2-135M-Instruct manifest plus the compiled reference CPU runtime and suite.
Every provider must still hold the verified model and approved isolated runtime,
opt in to bounded resources and pass funded finality admission. Pre-enrolling a
founder-controlled provider and copying model bytes does not establish public
catalog admission, independent validation, honest computation or P10/P12
acceptance. The earlier transport/finality-only POC2 seed remains valid evidence
for those narrower properties but is not relabeled as an AI workload network.
