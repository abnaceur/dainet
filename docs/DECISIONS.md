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
outbound requests, eight inbound workers, shared per-peer rate limiting and fixed
deadlines. A pinned query peer supplies bytes, not authority: the daemon still
requires at least two matching headers and verifies the consensus chain and all
application proofs against the profile-pinned checkpoint and genesis. Query
failure, disagreement, malformed frames and insufficient witnesses fail closed.

The inbound worker bound was raised from four to eight after the first
founder-operated public-flow exercise demonstrated deterministic starvation:
four validator refreshes could occupy every worker and prevent an explicit
authorization refresh. Eight matches the maximum number of profile-pinned
finality identities. The 1 MiB response bound, per-peer request rate, queue,
deadline, identity pinning, two-source agreement and proof verification are
unchanged; stale or unavailable finality still fails closed.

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

## ADR 0046 — Separate bounded peer transaction submission from finality

Complete the existing in-progress submission codec as `/dainet/submission/1`.
Ordinary nodes forward already signed transactions to replaceable profile-pinned
peers; only those peers may forward to their numeric loopback consensus RPC.
The response acknowledges mempool acceptance and binds the transaction hash,
never a final balance or execution authorization. Existing finality verification
remains mandatory. Reuse transport authentication, bans and shared rate limits;
keep requests, workers, queues and frames explicitly bounded. No consensus rules,
identities, model roots, release profile or installed service are changed.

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

## ADR 0048 — First peer-only candidate join and public payment isolation

Honor the owner's 2026-10-09 no-central-authority direction through replaceable
peers and local consensus verification. Keep the authorized community-governed
validator model; Bitcoin's mining proof does not verify an AI result. Select no
automatic newcomer/launch subsidy and no private balance import. Public genesis
allocations and production release authority require independent community review.

First join explicitly compares a peer-only candidate profile fingerprint and
binds the registry policy. Preserve identity/paths, require revision-bound
restart confirmation, keep contribution off, choose available listener ports
and reject any established trust or retained public state. No automatic profile
replacement, central profile service or production activation is introduced.

Close the audited public-mode bypass through legacy private work and credit
protocols. Public remote requests cannot spend provisional private balances;
they fail until integrated into the existing finalized funded reference path.
Private POC operation and separately labeled private history are preserved.
See public decision P048 and the strict launch requirements for remaining scope.

## ADR 0049 — Preserve dirty-source candidate provenance

Do not discard or automatically commit the owner's in-progress changes to make a
release appear clean. An unsigned review candidate records HEAD, the dirty flag,
the actual toolchain, lockfile hash and a canonical map of source-file SHA-256
hashes. Freeze those exact files into a separate source archive and verify every
entry against the package metadata. Compare packaged executables with the actual
release build and keep the private, contribution-disabled default configuration.
Hashes establish artifact consistency, not independent build/security assessment
or production authorization. Production approval/custody must remain distributed
and the documented launch gates stay pending.

## ADR 0050 — Durable dispatch of finalized funded reference jobs

Add authenticated peer operation 67 / signed-envelope kind 20 for the existing
reference workload. The payer selects the provider already named in the finalized
hold; no coordinator, reward source, pricing default or new consensus mechanism
is introduced. Verify the exact prompt commitment, current assignment and role
before durable admission. A missing hold explicitly rejects without writing a
watch; do not persist speculative unfunded prompts or let dispatch poison the
finality watch list. First-contact authenticated proof/watch negotiation remains
required source work before ordinary public requests are complete.

Persist an idempotent bounded queue in the existing owner-only job journal and
claim once before execution. Keep peer responses short while a separate worker
uses existing finalized one-use start and result machinery. Interruptions fail
closed across restart, with refunds controlled by existing consensus rules.
The shared settlement reader must reject profile/account mismatches, future or
stale observations and a later conflict/unavailable latch. This is source work
toward ordinary public inference, not completion of quotes, result UX, lifetime
archives or public acceptance.

## ADR 0051 — Authenticate first-contact holds through replaceable peers

For dispatch and settlement artifacts, a missing local reservation view triggers
a bounded query to the profile's existing finality sources, using a transient
watch. Authenticate the adjacent headers and application proofs with the existing
durable verifier, then require the exact funded provider/prompt or authorized
artifact sender/recipient before persisting the view or watch. An unfunded,
unrelated, mismatched or unavailable request creates no durable watch or job.
No transport response authorizes execution, payment or a new trust pin.

Serialize daemon refreshes and watch edits to preserve first-contact subscriptions;
use distinct atomic-write temporary files for concurrent snapshot/submission
writes. Run settlement workers on peer-connected public nodes as well as nodes
with a loopback consensus endpoint. All starts and payments still require fresh
finalized proofs; ordinary peers use the existing pinned peer-submission path.
This is a source integration correction, not new consensus/economic policy or
authorization to expose or deploy a public network.

Use the existing durable delivery receipts for committee votes. Do not treat a
mempool acknowledgement as completed settlement: retry the same aggregate on
bounded worker ticks until fresh finalized state ends that phase. Existing
transport expiry/capacity limits and the separate archival requirement remain.

## ADR 0052 — Explicit public quotes and requester lifecycle

Use additive signed quote request/response domains (21/22, peer operation 68)
for the existing reference workload. Each provider and assigned reviewer or
adjudicator sets an explicit local rational price; absent pricing disables new
quotes. There is no network-wide price, automatic issuance or free-work default.
Quotes bind the selected network/profile, payer/sequence, intent, exact job and
assignment, payee/role, unit bounds and block deadlines. The requester verifies
every quoted line and explicitly confirms the maximum debit before signing.

The daemon owns funding, durable request progress, dispatch, result validation
and cancellation. Mempool acceptance never authorizes a runtime or a payment.
Only a proof-finalized accepted decision and its matching provider transcript
may produce a successful paid response. Explicit cancellation requests the
existing consensus cancellation; the UI must not promise an immediate refund.
Desktop disconnect leaves approved requests running durably for later inspection.
Retain exact request/funding/result state across restart and never reuse a
consumed provider grant. Existing private operation and unconfigured defaults
are preserved. These additive source interfaces do not authorize deployment.

## ADR 0053 — Drain paid results after settlement

A closed reservation ends payment authority, not delivery of its already
committed result. Retain the provider's bounded finality watch until the payer
acknowledges the staged evidence. A failed recipient must not prevent delivery to
other participants. On the requester, allow late provider evidence against the
immutable, previously proof-verified closed reservation, with the current trust
and finality checks retained. Only the original payer may use this recovery path;
verify the complete transcript against its approved prompt and finalized accepted
decision before journal admission. No new runtime, signature, charge, refund or
committee work is authorized by historical state. Late evidence stays outside the
active settlement inbox and is idempotent. Existing retention caps still apply;
this correction does not complete archival or expired-trust recovery.

## ADR 0054 — Authenticated absence and expired funding reconciliation

Add bounded adjacent-leaf absence proofs over the existing reference application's
ordered Merkle index. Verify both neighbors against the same pinned genesis,
finalized height and root, with exact adjacent positions or authenticated edge
positions. Existing state roots, identities, consensus rules and inclusion proofs
are unchanged. An absent account projects zero balance and zero sequence; this
grants neither credits nor a role. New additive ABCI state-query paths may return
inclusion or absence while retained inclusion-only paths keep their semantics.

An absent reservation is not an unverified omission from a peer response. Only a
fresh authenticated absence after the exact signed funding's final deadline may
retire that local authorization. Preserve original signatures and the verified
retirement evidence append-only. Any replacement uses the current finalized account
sequence and an explicitly approved new quote; cross-role sequence exclusion still
applies. No reset, refund, work rerun or balance mutation is implied by retirement.
Existing funded holds continue through their original settlement rules.

## ADR 0055 — Public gateway approval and advisory local-first routing

Expose the existing public requester through the bearer-authenticated loopback
gateway. Keep quote, exact explicit approval, status/history and cancellation
separate; the legacy completion endpoint cannot implicitly authorize public work.
Reuse the daemon-owned durable lifecycle and original quote/prompt commitments.
Cancellation is a request for ordered settlement, never an immediate refund.
An interrupted approval response is ambiguous and must direct the user to the
saved intent before retrying. Public status must never display private provisional
credit as a public balance.

Automatic public requests first check local admission, verified artifacts, runtime
availability, concurrency and configured resource limits. A local choice costs no
public credit and still passes the normal execution checks. This is advisory:
capacity loss or failed execution cannot silently fall back to paid work. A remote
choice requires signed prices and the user's explicit maximum-debit confirmation.
The browser exposes durable history and polls finalized outcomes; page closure
does not cancel an approved request. These interfaces add no consensus authority.

## ADR 0056 — System desktop retrieves its web session through local control

The Polkit-authorized helper runs as root while the system daemon owns its private
API token. Comparing the file owner with the helper's UID broke installed Web AI
launch. Retrieve the URL through the existing UID-authenticated control socket;
the daemon validates its own regular, single-link, mode-0600 token and returns
only the bounded launch response. Reject symlinks, FIFOs, malformed tokens and
insecure permissions, using nonblocking/no-follow file access. Do not broaden
token-file ownership checks or add a direct-read fallback in the CLI. The GUI
keeps its existing loopback URL validation; no network-facing token endpoint exists.

## ADR 0057 — Governed model download is separate from execution admission

The public desktop catalog projects only the currently enabled model assignment
from fresh independently witnessed finality. Connected peer advertisements select
bounded transfer candidates, never catalog authority. Before presenting a plan,
the CLI verifies the signed manifest against that exact content identity and
rechecks the assignment and profile. The user confirms the model, assignment,
profile fingerprint, exact artifact size and up to eight peer sources. Download
revalidates those bindings, uses only still-available reviewed sources, verifies
all chunks and synchronizes the existing registry records. A changed/revoked
assignment fails the operation; retained cache bytes grant no execution authority.
No automatic execution, contribution opt-in, spending or policy mutation follows.
Registry admission is reported separately and remains enforced by the runtime.
This increment supports the current governed model, not yet assignment rotation
or a general multi-model governance catalog. No content IDs or consensus rules change.

## ADR 0058 — Bounded verified snapshots for chunk range replies

A model transfer previously re-read and hashed a whole chunk for each 32 KiB
range, then reopened the file to return bytes. Keep at most four verified chunk
snapshots (16 MiB) per store. A reply is sliced only from bytes whose complete
existing chunk-domain hash matched the requested identity. File descriptor
metadata (device, inode, length, mtime and ctime) invalidates cached snapshots
when the stored file changes; missing/nonregular/symlink files still reject.
Even a metadata race cannot send bytes outside the verified immutable snapshot.
Failed verification retains the existing corruption quarantine behavior.
No wire sizes, content IDs, durable range acknowledgments, quotas, bandwidth
limits or custody/admission rules change. The cache is transient and confers no
proof that content remains durably stored. It also closes the former interval
between whole-file verification and reopening the returned range.

## ADR 0059 — Refresh the current witnessed head without waiting for another block

The installed paid-work campaign exposed a liveness bug: the client always asked
for head+1 and retried at head+1 again, reporting unavailable finality between
normal blocks. Warm refresh now includes the current durable head (cold start
still requests checkpoint+1). Its proofs must remain fresh under the existing
window; no cached display state becomes spending authority. Witness responses
may span different tips during a commit. Verify only their common contiguous
prefix, retain the existing valid-conflict latch, and use state proofs from a
source ending at exactly that common head. Extra headers confer no authority.
Earlier heads, mismatched overlap, invalid proofs and expired trust still reject.
No trust pin, header verification, quorum, state commitment or accounting rule changes.

## ADR 0060 — Distinct payer and observer account proofs in finality bundles

The installed funded run reached dispatch but correctly rejected provider startup
with an object-scope mismatch: the per-watch account proof authenticated the
observing provider, while execution requires the reservation's payer. Bundle
schema 3 adds an explicit payer_account_proof to each watched reservation and
retains the observer proof for local balance projection and role authorization.
The query service obtains both at the same witnessed state height, caching proofs
only within that bounded response. Missing payer proofs omit the affected view;
they never synthesize balances. Existing byte/header/watch limits remain enforced.
Consumers verify the exact payer identity, root, height and funding relationship
before using its proof. Legacy schema 2 can still project local state, but can
start work only if its account proof actually authenticates the expected payer.
Older consumers reject schema 3; candidate query services and clients must be
upgraded together. No trust reset, profile repinning, content identity, transaction,
accounting or consensus rule changes. Local observer balances must never become
payer balances merely to make authorization succeed.

## ADR 0061 — Provider start acknowledgment loss does not mean non-inclusion

The installed campaign found a provider start committed successfully at height
534 although peer submission returned no accepted acknowledgment. Aborting the
one-use dispatch on that transport error stranded the request. After signing and
durably recording a start, wait for its exact witnessed intent/work/nonce and
retry only those same signed bytes within the existing bounded start window.
A mempool acknowledgment or timeout never grants execution. Final admission still
requires fresh payer/provider proofs, a verified successor, exact start identity,
participant sequence and the durable one-use execution tombstone. A process crash
still fails closed; this change does not recreate consumed tickets or reset work.
Query nodes log bounded local error categories, without signed payloads/prompts,
to distinguish transport failure from ordered rejection. Consensus rules unchanged.

## ADR 0062 — Reuse a successful peer for the rest of a chunk

Inspection of the slow installed transfer found that its range loop can spend
repeated request deadlines on an unresponsive first source for every 32 KiB range. Once a range is durably accepted,
prefer that source for the rest of that chunk and fall back through only the
original reviewed peers on failure. Rotate the initial source at chunk boundaries
as before. This is request scheduling only: complete-chunk verification, atomic
publication, quotas, per-range fsync, bounded frames and approved sources remain
unchanged. A peer preference is neither trust nor proof of durable custody.

## ADR 0063 — Atomically retain provider completion for result resubmission

After actual paid execution passed, recovery review found that evidence was
retained but an unaccepted signed result had no automatic retry path. Atomically
stage the exact already-signed result transaction together with its validated
evidence before first submission. Both are immutable per intent; conflicts roll
back and the existing 1,024-evidence bound also caps result records. A fresh
finalized open hold with no result permits one bounded retry per settlement tick,
rotating across watches. Reuse the ordinary completion checks for provider
signature, exact funded scope, finalized work/nonce and matching transcript.
No model execution, new nonce, new sequence or replacement signature occurs.
Retry continues across restart and owner pause only as completion of already-run
work; missing/stale/conflicting state or elapsed provider deadlines stop it.
Public15's successful paid result is retained evidence, not validation of this
new path. Earlier evidence-only records remain readable but are not reconstructed
into newly signed results. No consensus, account or wire identity rule changes.

## ADR 0064 — Governed assignment replacement preserves funded authority

Reference application v5 / reservation rules v4 add canonical assignment
publication (application transaction kind 3). Publication is not a vote: it can
activate only the exact assignment hash already enabled through the existing
quorum/review/delay WorkPolicyApproval, for the same network and policy, at the
next assignment epoch. Governance activation precedes assignment publication and
new funding in each block. A changed policy hash immediately stops old-assignment
funding even if its replacement bytes have not arrived. Invalid publications
consume no authority or funds. Older application/rule versions retain their
existing semantics and reject the new route.

Retain each activated assignment by its immutable ID in the committed reservation
state. Existing holds use their funded assignment for controls, challenges,
review/adjudication quorums and challenge periods; replacement does not confiscate
holds or authorize new members to decide old work. New funds use only the current
assignment. Add authenticated history leaves keyed by assignment ID alongside the
current-assignment leaf. Historical proofs permit draining a matching funded hold,
never authorizing new funding. No model/runtime/content ID, balance, signature or
existing database is rewritten. Replay remains the migration mechanism for this
new opt-in genesis version; existing networks are not silently upgraded.

The initial assignment-history bound is 1,024, explicit and fail-closed. This
increment does not resolve the separately tracked lifetime retention requirement,
registry/workload reconfiguration, hardware support or production acceptance.
Source/client integration and exact focused evidence are tracked in the status
ledger; no new public exposure is enabled by adding these state transitions.

## ADR 0065 — Pinned rule selection and per-hold daemon authority

Profile schema 3 explicitly selects reference application v5/reservation rules 4
and retains schema 2's peer-only transport/pinning requirements. Schemas 1/2
continue selecting rules 3. A profile's fingerprint binds this selection; neither
a query server nor proof payload chooses interpretation. No installed profile or
genesis is automatically migrated. Legacy verifier signing methods retain rules
3; explicit versioned methods and non-cloneable start/admission capabilities
carry the selected rule through signing, execution, result and cancellation.

Finality projection authenticates both current authority and each hold's funded
assignment. A retired or not-yet-published replacement disables new quotes/funding
but permits fresh verification of previously funded obligations. Active and
archived holds retain their original assignment for evidence delivery and result
recovery; replacement committees cannot act for old holds. Store exact validated
assignment bytes durably with closed-hold evidence, atomically and immutably,
before removing its watch. Missing historical bytes fail closed instead of
substituting current authority. Existing private operation remains unchanged.

## ADR 0066 — Governed registry policy identity in a versioned assignment

Date: 2026-10-29. Status: candidate source development; not deployment approval.

Application v6/reservation rules v5 bind every assignment to an exact existing
registry policy content ID. A canonical, bounded protobuf description contains
the network, sorted proposer/validator keys and quorum; conversion preserves the
existing registry policy ID calculation and never grants local validation opt-in.
Genesis includes the initial description. Existing assignment/genesis encodings
omit the additive fields and retain their IDs, roots and rule behavior. Older
rules reject the new authority field rather than ignoring it.

The existing delayed WorkPolicyApproval quorum approves the whole assignment,
including registry policy ID. Kind-4 publication supplies only exact approved
policy bytes after assignment activation. No new publisher privilege or central
service is introduced. Missing policy bytes disable new funding, while original
funded holds drain. Immutable policy history is committed in inclusion kind 6,
keyed by its existing policy digest, with at most 1,024 policies. Network changes
and replacement of existing history reject. Proposals/votes from a previous
registry remain evidence for that policy only; they cannot admit a model under a
replacement policy. A registry vote still is not paid-work authorization.

Options rejected: editing the installed profile or registry database in place,
treating peer policy advertisements as authority, inheriting old approvals under
new validator sets, or silently extending older reservation rules. Client proof,
journal/runtime/catalog and installer integration must follow before profile
selection enables this version. Existing rules-3/4 client capabilities remain
restricted. No public gate, monetary mechanism, arbitrary code execution,
cryptographic identity, persisted content ID or installed state changes.

## ADR 0067 — Authenticated registry projection and policy-scoped history

Date: 2026-10-29. Candidate client integration, no deployment authorization.

Rules-5 current-state verification binds registry inclusion to the independently
verified current assignment and consensus height/root, never a peer-provided
registry name. An omitted registry proof disables new funding/admission; it does
not erase authenticated original funded obligations. Freshness, witness conflict,
durable clock floor and stale-writer checks remain. New funding requires actual
registry inclusion; historical work retains its funded assignment. Existing
rules-3/4 signing paths and profile pins remain unchanged.

Keep the installed initial registry records/metadata untouched. Add a separate
append-only table scoped by policy digest for replacement-policy records; old
records, signatures, conflicts and nonces stay in their original namespace.
Registry selection is an explicit caller action after fresh proof verification,
not an authority learned from records or persisted selection. Reopening starts
with the configured initial policy and must reauthenticate any replacement.
Quorum/member changes cannot reinterpret old votes. The existing total record
bound includes all policy namespaces; this is not the lifetime archive solution.
Owner-local validation opt-in is retained from initial configuration and cannot
be enabled by the governed description. No destructive migration, content-ID
change, implicit network switch or new public profile default is introduced.

This phase supplies peer proofs, durable verification and journal isolation.
Public profile activation requires subsequent runtime/catalog/desktop integration
so a fixed registry in the runtime broker cannot disagree with daemon authority.

## ADR 0068 — Independent runtime-broker registry trust

Date: 2026-10-30. Candidate source; public activation remains gated by integration.

The privileged broker must not accept a daemon-supplied registry policy or read
node keys/state. It independently verifies the pinned consensus checkpoint,
adjacent primary/witness headers and current assignment/registry proofs with its
own durable verifier. The daemon is a proof courier; duplicated/omitted witness
information cannot forge quorum signatures, and no independent-operator claim
follows from this local handoff. Valid observed conflicts latch durably.

Keep AF_UNIX-only networking and InaccessiblePaths=/var/lib/dainet. Store broker
trust under a separate root-owned 0700 /var/lib/dainet-runtime, namespaced by the
explicitly pinned profile fingerprint, without altering old node state. Bounded
local control requests synchronize proofs or return the existing verified height;
they never launch a worker. Ordinary inference retains the 64-KiB request bound.
Proof frames have a separate 2-MiB bound and at most 32 adjacent header pairs,
serialized through the existing one-slot broker capacity. Cache only verified
current proof bytes; recheck against durable head/freshness before every use.
Missing, stale, mismatched, retired or conflicting authority fails closed. Cached
proof write failure may deny work but cannot restore old authority.

Owner configuration remains the source of resource/validation consent. Registry
updates cannot enable contribution, mint credits, choose executable code, widen
network exposure or reset trust. Preserve model admission certificates, bounded
runtime support and resource enforcement. Current-policy broker integration is
followed by explicit historical funded authority and daemon/CLI/catalog selection
before a new public profile may activate rules 5. Installed checks remain pending.

ADR 0068 persistence detail: the broker creates a separate local restart-seal key
in its private profile directory and uses the existing sealed verifier reopening
path. This key has no network identity, vote or spending role and replaces no
existing key. Missing/tampered seals fail the existing journal checks rather than
resetting the checkpoint. It lets verified recent descendants survive restart
after the original checkpoint ages, within the existing trust rules.

## ADR 0069 — Resumable daemon courier for broker registry trust

Date: 2026-10-30. Candidate source; no public profile activation.

Relay existing authenticated peer-finality bundles from two distinct configured
remote peer identities to the isolated broker. The broker's returned height is
only a fetch hint; every header and authority proof still passes its independent
durable verifier. Use the common header prefix and the proofs from the source
ending at that prefix. Never pre-filter conflicting signed hashes before the
broker can persist its conflict latch. A background task has bounded frame sizes,
peer batches and timeouts, and is aborted at daemon shutdown.

A stale intermediate batch may advance verified headers without installing usable
authority. The next cycle queries the durable height and continues; failures never
reset trust or grant permission. Distinct peer identities are not proof of operator
independence. Preserve the one-slot broker limit and ordinary 64-KiB worker frame
bound; only strictly separated control requests may use the 2-MiB proof limit.

This courier is selected only by explicit rules 5, still unavailable in profiles.
Historical funded runtime authorization and dynamic admission remain prerequisites
for enabling that profile. Existing profile behavior and host state are unchanged.

## ADR 0070 — Historical funded runtime authority

Date: 2026-10-30. Candidate source; rules-5 activation remains disabled.

A funded runtime request must authenticate its original assignment and exact
registry policy at the same fresh finalized root as the live reservation. Add a
funded-registry proof query keyed by reservation intent; the application selects
the retained assignment and registry digest. The peer bundle carries that proof
per watched reservation, independently of the current registry proof. Legacy
applications omit this additive field. A missing historical proof denies use.

Verify the exact executor, funded line, role, work ID, job commitment and finalized
start nonce, with role-specific deadlines and lifecycle conditions. Preserve
ordinary retirement draining: the current policy's enabled flag is not authority
for a historical funded job. Conversely, historical authority cannot authorize
new funding or arbitrary model/runtime/suite identities. Provider work rejects
cancellation or an existing result; review/adjudication retain their documented
post-result lifecycle and exact original committee membership.

The result is an authenticated observation, not a one-use execution or payment
grant. Runtime integration must still bind the prompt to the job commitment, check
installed executable/model identities and the original registry certificate,
enforce owner resource/validation consent, and preserve local one-shot tombstones.
No daemon-supplied registry name, historical approval alone or peer-supplied
assignment can override those checks. The broker reuses its independent pinned
verifier; no node key access, new external authority or public exposure is added.

## ADR 0071 — Broker-bound funded request and execution tombstone

Date: 2026-10-30. Candidate source; explicit rules-5 profile activation is pending.

Local runtime purpose 4 carries bounded canonical funded evidence in the existing
certificate slot. Bind the actual plain prompt, token cap, model, fixed CPU runtime
and suite to the funded job; forbid stage data, assistant prefixes, remote routing
and budget fields. Verify historical registry authority against the broker's own
fresh durable head and require its original model certificate. Owner sharing and
resource consent remain mandatory; this path cannot enable registry voting.

Before spawning a worker, reverify funded scope and atomically append a durable
execution tombstone under the broker's verifier. Key it by reservation intent and
work ID, independently of caller-chosen job ID or nonce. The additive schema keeps
all prior rows/pins/seals, forbids tombstone updates/deletes, and fails closed at
4096 admissions until authenticated retention is implemented. Failed setup after
admission or restart never auto-reruns the same funded line. This is execution
replay protection, not a payment certificate or permission to sign another node's
role. Daemon identity/role signatures remain separately mandatory.

Keep the ordinary 64-KiB request bound and strip all funded evidence before the
worker handoff. Check installed fixed runtime generation before and after work
without reading node identity keys. Reload root-owned owner configuration for
each runtime request so proof controls and execution use the same current pin.
The daemon courier/provider/decision handoff must be integrated before activation;
no network exposure, new production profile or host-service change is authorized
by this source increment.

ADR 0071 cross-profile persistence: a different owner-pinned checkpoint/profile
for the same application genesis must not reset funded execution. In addition to
the per-verifier tombstone, create and fsync an exclusive intent/work-ID marker in
a shared private application namespace before launching. It stores commitments,
not prompts. Bound it to 64 applications and 4096 lines each, with no implicit
pruning. Marker failure consumes the local admission and denies work. Different
local job IDs, nonces and same-application profile fingerprints cannot rerun it.

## ADR 0072 — Funded daemon handoff and original certificate selection

Date: 2026-10-30. Candidate source; rules-5 profile activation remains pending.

Provider and decision execution send a metadata-only funded hint to the local
daemon. The daemon rejects supplied proofs/certificates in that hint, requires
the local executor identity, obtains fresh paired peer proofs, authenticates the
exact original funded role/job, and reads its certificate from the exact governed
registry namespace without changing the registry's currently selected policy.

Serialize background broker proof updates with funded synchronization/handoff.
The daemon's own verified head is the target; the broker must reach that exact
head using bounded paired adjacent headers. Hold the broker-update lock until
the first worker response or request failure, preventing an ordinary background
update from invalidating the prepared proofs before admission. The broker still
independently verifies everything and durably consumes the funded line. No source
response, progress height or local registry record selects trust by itself.

Both original daemon one-shot tombstones and broker admission remain required.
Preparation/capacity/network failures never permit implicit rerunning after a
consumed start. Public profile activation and installed paid rotation remain
separate work; existing profile schemas and ordinary inference are preserved.

## ADR 0073 — Fresh current registry authority and exact history transport

Date: 2026-10-30. Candidate source; explicit rules-5 profile activation remains pending.

Install a trusted fresh-authority reader on the shared daemon registry for rules 5.
Every current policy, admission, sequence, record and ingestion operation resolves
that reader; stale, retired, absent or foreign-network authority fails closed with
no startup-policy fallback. Resolve policy and records together for certificate
construction. Keep local validation consent from owner configuration and preserve
the immutable initial journal namespace. New scoped writes register the exact
canonical description before appending signed records. Stored history never picks
current authority. Private and earlier public profiles retain configured policy.

Local store operation 23 returns the current policy for CLI signing and sync.
It is local-only and accepts an empty ID, payload and path with offset zero.
Operation 4 accepts an optional 32-byte policy digest to read exact retained public
history, including after retirement; an empty digest requests fresh current
history. An unknown digest fails unless it is the current empty namespace. This
lookup does not authorize validation, execution, funding or historical ingestion.
The CLI uses the daemon's policy and exact digest for all pages; concurrent rotation
can reject its later ingestion, never silently reinterpret its signature.

Focused real signatures/journals verify rotation, restart, local consent, foreign
network and unavailable authority. A two-daemon private-loopback test verifies CLI
signing and exact-scope P2P sync with deliberately different CLI startup policy.
Neither test activates governed public profiles or demonstrates paid ML. Historical
certificate recovery and integrated profile/installed lifecycle remain necessary.

## ADR 0074 — Bounded historical certificate recovery and atomic import

Date: 2026-10-30. Candidate source; rules-5 profile activation remains pending.

After fresh funded proof verification returns the exact original registry
policy, use its local certificate if admitted. Otherwise query at most eight
connected authenticated fresh peers by that exact digest. Bound each page to
three seconds/eight records, each history to eight pages/64 records/49,152 encoded
bytes, and proof preparation plus recovery to the existing 45-second deadline.
Require stable totals, exact root, canonical bundle, progressing offsets and no
duplicates. Failed/incomplete page sequences are discarded. A peer description or
lookup digest never selects authority; the description comes only from the fresh
funded verifier result. The independent broker still rechecks all funded evidence
and the original certificate before consuming its one-shot execution admission.

Verify a complete fetched history against the original policy and manifest, then
merge its records in one immediate durable transaction. Capacity/nonce constraints
or bad signatures cannot leave a partially admitted batch. Canonical scope
registration may persist even if record insertion fails; it grants no authority.
Historical import never switches current policy and is not exposed through a
remote or ordinary local registry-write RPC. Existing revocations stay in the
merged journal when a peer omits them. Signatures and bounded transport do not
prove that an untrusted peer supplied every unknown historical decision; no such
completeness or operator-independence claim is made.

Focused real signature/journal tests cover a valid-signature nonce collision on
an otherwise admitted batch, rollback, corruption/substitution, duplicate import,
revocation preservation and restart. Parser checks cover altered totals/scope,
stalls, duplicates, noncanonical data and size limits. The real private-loopback
CLI/P2P routing check passes after rebuilding. Active funded network recovery and
installed rotated paid ML remain unrun until explicit profile integration.

## ADR 0075 — Explicit governed-registry profile schema

Date: 2026-10-30. Candidate source integration, not public acceptance.

Add explicit NetworkProfile schema 4 selecting reference reservation rules 5 and
application version 6. Require a pinned initial registry policy and peer-only
finality sources. The initial policy remains the immutable local journal namespace
and first-join trust parameter; fresh finalized assignments select current policy.
Do not change serialized older profiles, fingerprints, configured defaults or
installed state. Schema selection is covered by the independently supplied profile
fingerprint, never inferred from a peer proof or application response.

Allow schema 4 through existing bounded peer queries/submissions and permissionless
candidate first join. Preserve exact pin checks, unchanged private identity paths,
disabled initial sharing/storage/compute, owner-local validation consent and the
production-enabled gate. Bootstrap specification 3 now identifies schema 4 client
source integration; it does not report a deployment/acceptance gate as passed.
Validate the integrated rules-5 projections and funded/current separation before
calling any live lifecycle successful. Installed paid ML and external gates remain
independently tracked.

## ADR 0076 — Governed finality projection in management

Date: 2026-10-30. The public17 installed schema-4 campaign exposed management
snapshot decoding that omitted the registry description and historical assignment
fields already persisted by the verifier. It also incorrectly required an enabled
current policy merely to display finalized balances and existing funded holds.

Keep strict unknown-field rejection; explicitly accept the bounded canonical
registry and historical-assignment fields. Validate current assignment/registry
against the profile and each historical assignment against its funded reservation.
Retirement still disables new admission, while the management view can report
finalized balances and old holds with policy_enabled=false and spendable=false.
Do not reclassify missing/stale/conflicted finality as spendable or relax the
transaction/runtime authorization paths. Regression checks consume actual
verify_and_persist output across legacy, rotation, rules-5 and retirement cases.

## ADR 0077 — Advisory quote freshness and broker checkpoint reuse

Date: 2026-10-30. The preserved public18 VM upgrade verified identity/config/journal
retention and repaired finalized-account display, then timed out preparing a quote
before any funding. Source inspection found an unconditional quote synchronization
behind the finality lock and repeated full checkpoint-range downloads by the broker
courier. The exact installed delay still requires phase diagnostics.

Allow advisory quote preparation to use the existing protected fresh finalized
projection, as quote recipients already do. If it is unavailable, attempt a bounded
six-second refresh and fail closed on failure. Each payee must still sign the exact
assignment/specification; the preview rechecks current scope, and approved funding
still requires mandatory independent proof refresh and payer authorization. No
cached display state grants spending or execution rights. Log phase/duration only,
never prompt, model, account, intent or signed payload, to diagnose remaining stalls.

Retain only the immutable pinned checkpoint in the courier task after the broker
accepts its status query. Each cycle still asks the broker's durable head and fetches
fresh paired headers/current proofs from that point. Cache neither a progress height
nor an authority snapshot. Restart/profile changes create a new task/cache; broker
pin, conflict, freshness and one-shot checks remain unchanged. A rejected checkpoint
is never cached. Existing protocol limits and service concurrency are preserved.

## ADR 0078 — Decision identity across valid certificate signer subsets

Date: 2026-10-30. The installed public19 campaign finalized two review certificates
with byte-identical accepted decisions, first with three voters and then four.
Rules 5 compared complete certificates and opened a false conflict; adjudication
also became conflicted. Funding remains held on the preserved original chain.

Introduce reservation rules 6 / governed application 7. After fully validating a
certificate's quorum, signatures, funding, starts, phase and deadlines, compare its
complete Decision message with the first committed Decision. An identical decision
is idempotent regardless of its valid signer subset. Preserve the first certificate,
payout recipients and settlement height; later signers cannot add payment or extend
the challenge window. A different decision retains the existing conflict path.
Malformed or unauthorized alternate certificates still fail validation.

Do not change rules 1–5 replay, rewrite existing holds, repin installed profiles or
reset execution admissions. Application 7 has distinct genesis/rules commitments;
client activation requires a separately explicit profile version and independent
broker/verifier selection. The existing candidate chain remains rules 5, with its
failed outcome and eventual timeout refund tracked honestly. No automatic upgrade
of consensus rules or destructive migration is introduced. Native tools suffice;
independent review and public acceptance remain pending.

## ADR 0079 — Explicit authenticated desktop package updates

Date: 2026-11-05. Complete the source update path independently of production
signing custody. The desktop imports a downloaded package and its detached signed
checksum into its own private cache. A separately authorized helper snapshots
those bounded files without following links, verifies them against the fixed
administrator-owned `/etc/dainet/release-keyring.gpg`, and presents the exact
package version, digest, signing fingerprint and installed version. No key supplied
with a download becomes trusted. Candidates ship no production release key.

Installation requires confirmation of the complete plan digest and a separate
Polkit action. Reverification rejects changed packages, keys and installed versions,
including equal versions and downgrades. A fixed systemd service owns installation
after the window disconnects. Only a verified `dainet` amd64 package may reach APT;
existing configuration is preserved with `--force-confold`. Distribution dependency
downloads are explicit in the review. Previously stopped services are restored to
stopped state. Package failure is visible and does not reset node trust or journals.

This does not establish production release approval, key rotation ceremonies,
automatic discovery of releases, or independent installer acceptance. Those gates
remain open. No host installation or release authority is changed by development.

Reproducible package timestamps can leave an old timestamp/size Python cache valid
after a same-size source update. Package configuration therefore validates the
root-owned fixed code/cache directories, removes only validated generated `.pyc`
files, and compiles checked-hash caches before restarting services. Unknown cache
entries and symlinks fail configuration. A real interpreter regression reproduces
the old-code execution and verifies replacement and subsequent hash invalidation.

## ADR 0080 — Bounded local application replay checkpoints

Date: 2026-11-05. Continue source development without waiting for peer-owned
acceptance. The governed application journal's lifetime block/byte caps can halt
an otherwise healthy chain. Add versioned local checkpoints of the exact existing
state, preserving every account sequence, used-work identifier, reservation,
conflict, governance proposal and historical assignment/registry. Existing
consensus commitments and rules remain byte-identical. Legacy combined journals
retain their existing behavior.

Migrate the governed journal only after its original history has replayed and
verified. Compact old replay payloads atomically with a checkpoint and cumulative
audit commitment; retain a bounded recent replay window and the immediately
preceding complete segment with its starting checkpoint for proof serving. Enforce
the same writer-head comparison across compaction. A corrupt checkpoint, wrong
genesis or stale writer fails closed. Local checkpoints are owner-controlled
persistence, not finality certificates, peer state-sync authority or permission to
replace client trust. Older exact transaction payloads require an independently
retained archive; an audit digest is not a substitute for those bytes.

The local retention window defaults to 100,000 blocks and the existing byte budget;
an explicit 64–100,000-block operator setting enables smaller windows. Two replay
segments plus two bounded checkpoints are retained; unavailable older heights fail
explicitly. Physical SQLite pages are reused. This first slice removes the
replay-log lifetime ceiling only. Reservation/account capacity,
client signed-work retention and authenticated
offline recovery still need their own implementation and verification. Do not
erase their caps or silently change the rules of existing funded work.

The 2026-11-06 extension adds streaming archive export, verification and recovery
into a new journal against a separately supplied genesis and terminal height/root.
Replay checks both retained segments, canonical snapshots and audit continuity.
A digest detects stream corruption but supplies no consensus authority. Recovery
never overwrites an existing file, flushes the SQLite WAL, and verifies a fresh
reopen before atomic publication. No client trust, validator signing state or
installed service is replaced. See public/APPLICATION_ARCHIVES.md for operation
and the distinction between application recovery and expired client trust.

## ADR 0081 — Bounded locally sealed client header archives

Date: 2026-11-06. Client schema 12 keeps the original pin header, at most 4,096
recent header records within the 64 MiB payload window, and the two latest local
restart seals. Pruning occurs only behind an authenticated local seal, inside the
same transaction as verified advancement or a fresh verified reopen. Preserve the
immutable header hashes referenced by existing preparations/admissions, bounded
by their existing work-table caps, so pruning cannot invalidate durable tickets.
Conflicts, clock floors, original trust parameters and authorization tombstones
are never cleared. The prepared-work lookups accept exactly one consistent hash
from active or retained history. Unsigned callers keep bounded full replay.

No trust interval is extended, no new peer checkpoint is trusted, and no spent
sequence becomes reusable. Closed-work retention and expired-trust recovery remain
separate work. Signed anchors protect against data corruption and untrusted peers,
not against the local key owner replacing its own database.

## ADR 0082 — Explicit replay-safe retirement rules (development)

Date: 2026-11-06. Existing arbitrary intent/work IDs require lifetime tombstones;
deleting them would permit old work identities to be reused. Develop a separately
selected reservation rules 7 / funding envelope 3 and application 8. Existing
rules 1–6 and profiles remain byte-for-byte unchanged. No chain is upgraded or
repinned by this decision. Public activation requires explicit client/broker
integration and independent review; implementing the core does not activate it.

Under the new rules, the funding intent is derived from its network/reservation
genesis, payer sequence, assignment, job, provider, maximum debit and deadlines.
Each role work ID is derived from that intent, role and payee. This makes old work
scope non-reusable after its payer sequence has advanced; an expired unfunded
proposal can change deadlines at the same unconsumed sequence. The domain includes
funding version 3. Arbitrary IDs and funding v1/v2 are rejected under rules 7.
The signature still covers every price, role and budget term.

After a zero-remaining hold's final deadline plus 64 blocks, retire its full state
into a cumulative audit commitment. Keep exact payloads through the replay/archive
window for operator archival; a digest alone is not exact historical evidence.
Only unreferenced zero-balance accounts may retire, at a block boundary. A newly
created payee account starts at sequence 128 times its creation height. At most
64 transactions can advance any account in one block, so a retired incarnation
created before the current height cannot have reached the new sequence floor,
even with one not-yet-committed signed successor. Positive balances and retained
obligations are never removed. Bound heights so sequence floors remain in the
durable signed-integer range. Initial genesis allocations keep sequence zero.

Retain current assignment/registry authority and any authority referenced by a
retained obligation. Resource caps remain caps on live/recent state, rather than
lifetime activity. No new credits, fees, penalties, privileged recipients or
identity rules are introduced. Conservation, replay rejection, fresh authority,
terminal conflict audit and exact restart must be checked before client activation.
Client signed-work pruning and independently authenticated expired-trust recovery
remain separate integrations; they cannot be inferred from application retirement.

## ADR 0083 — Proof-gated local signed-work retirement (development)

Date: 2026-11-06. Extend identity-aware client storage without changing the
original pin, clock floor or conflicting-header latch. Remember exact funding-v3
scopes when authorizing funding or observing a funded hold under explicitly pinned
rules 7. Retire local authorization records only against the current fresh
authenticated application root: either the exact funded hold is terminal with
zero remaining budget, or its scope is absent after its final deadline. The
latter proves only that the scope cannot authorize new work, not its past charge.
Legacy arbitrary-identity work must never use this retirement path.

Retirement must atomically archive the removed records with their proof and a
local signature/audit chain, then remove only rows belonging to that scope. Keep
a bounded recent archive and support explicit export; exact older history requires
operator archival. A stale writer, wrong scope, invalid proof, expired head or
conflict rejects before deletion. Referenced header hashes may retire only when
no remaining preparation/admission references them. Retained prepared capabilities
must become unusable after their backing records retire. Schema migration alone
must not delete any work or permit a new execution.

The daemon and broker maintain independent journals and verify retirement proofs
independently. Broker progress may supply bounded fetch hints for its own pending
scopes; the node remains an untrusted courier. Missing proofs preserve history and
fail at capacity. This is source development, not expired-trust recovery or public
acceptance. Do not remove these limits without the proof/archive integration.

Broker markers also survive profile changes outside the per-profile verifier.
Their retirement requires a durable application-wide header anchor. Before any
new admission, the profile must authenticate that anchor as its own ancestor;
an unrelated or later initial pin cannot implicitly bypass it. Each verifier may
retain one locally signed ancestor record so ordinary raw-header pruning does not
lose an already verified connection. Publish/fsync the global anchor before
removing terminal markers, with a cross-process application lock. A durable
cleanup outbox preserves interrupted marker cleanup after the authorization
journal transaction commits. Explicit recovery of a profile that cannot prove
the retained ancestor remains a separate required flow.

## ADR 0084 — Bounded scheduler settlement archives (development)

Date: 2026-11-06. Rules-7 verifier retirement alone does not remove the scheduler's
lifetime limits on provider evidence, decisions, deliveries, closed reservations
and completed requester records. Add a separate locally signed archive for these
records. Only an exact authenticated terminal reservation with scoped funding v3
may become eligible; capture its proof and original assignment before retiring
active rows. Preserve unfinished requester outcomes and pending execution until
resolved. Never infer a result or refund from an absent hold.

Keep a bounded recent history for ordinary GUI use and bounded recent signed
archive batches, with explicit export for longer retention. Retain a persistent
application/height floor so subsequent local writes cannot recreate retired work
from stale authorization. Old rules and private POC history retain their existing
semantics. Transactional archive-before-delete, stale-writer rejection, crash
recovery and replay after cleanup require focused checks before activation.

Implementation uses scheduler schema 2, explicitly enabled with the pinned
application genesis and configured node key. Registered scopes guard every
public settlement write. Archive only after the final deadline plus 64 blocks,
retaining the 256 newest terminal scopes and all unfinished requester outcomes or
queued/running dispatches. Retain 32 signed archive records, each bounded to 8 MiB,
with explicit CLI export; longer exact history requires operator exports. The
oldest eligible scopes retire in batches of at most 32. Terminal proof signatures
and inclusion/absence commitments are rechecked before deletion. A monotonic
deadline floor prevents re-registration of removed scopes, including through a
stale connection. An absent hold alone never completes a requester outcome.

Keep provider delivery retry material in the recent terminal history and retry
with its original assignment after the hold leaves live consensus state. Stop
polling an absent scope after the grace period only if a closed outcome is
retained or no requester still needs its accounting outcome. Retention eventually
ends automatic delivery of the oldest archived records; exact longer recovery
requires the exported audit. Legacy/private histories retain existing semantics.

## ADR 0085 — Explicit expired-trust recovery with authenticated ancestry (development)

Date: 2026-11-06. An expired validator trust window cannot be repaired by treating
peer responses as new trust. Preserve the original profile pin, clock floor,
signed work, scheduler records and conflict latch. Add an explicit owner-approved
fresh checkpoint, independently authenticated outside the peer transport. Verify
its full commit/validator set and current freshness, then verify a bounded,
resumable backward chain of header hashes from that checkpoint to the exact old
locally verified head. No authorization advances until the complete chain joins.

This follows the separation between externally trusted initialization and backward
hash verification in the pinned upstream [CometBFT light-client specification](https://raw.githubusercontent.com/cometbft/cometbft/v0.38.25/spec/light-client/verification/README.md).
It does not pretend that historical signatures were observed within their original
trust windows. Recovery requires adjacent hash links, height/time monotonicity,
validator continuity and bounded signed headers. The new checkpoint is the explicit
new trust input; transporting it from two peers alone is not independent approval.

Keep resumable progress quarantined and locally signed, bound to the original pin,
old head, approved target, owner key and clock. Final activation atomically records
the recovery audit and a local restart seal. Any changed old head, wrong target,
clock rollback, stale target, broken link or previous finality conflict rejects.
No conflict-clear or delete-and-reinitialize command is introduced. Broker recovery
must separately verify its history and application-wide execution ancestor; a node
recovery receipt cannot authorize the broker. Management/GUI preview must show the
exact old/new checkpoint and require explicit confirmation before mutation.


ADR 0085 implementation detail (2026-11-06): broker root approval is a separately
signed protected file bound to profile, old/new checkpoints and the application
execution floor. Kernel Unix-peer credentials gate approval/discard. Unprivileged
couriers can supply only bounded target/ancestry headers for that approval. The
header-only peer query has no application proof dependency and permits historical
height 1. Quarantine resumption, separate node/broker progress and exact pending-ID
discard are exposed through management/GTK. A missing journal or identity remains
an explicit recovery error; no synthetic earlier verification time is introduced.

## ADR 0086 — Separate trained CUDA adapter and explicit whole-device allocation (development)

Date: 2026-11-06. Complete the useful-model GPU source without changing the exact
CPU worker/adapter bytes that define existing public funded runtime commitments.
Use a separate `smollm2-135m-instruct-cuda-v1` model/runtime declaration, CUDA
worker entrypoint and dependency environment. Retain the pinned SmolLM2 artifacts,
strict configuration/weights, context/output bounds and disabled remote code.
CUDA local execution is not authority for the separately pinned paid CPU roles.

The desktop must preview the exact selected NVIDIA device identity, total VRAM,
thermal ceiling and restart implications. Only whole-device VRAM authorization is
supported; do not advertise a fractional hard VRAM limit. Bind the saved allocation
to the GPU UUID and reject device-index replacement. The broker checks current
identity/capacity/temperature and serializes its own work on that device. Workers
retain system RAM/CPU/deadline limits and a closed device cgroup for the selected
GPU/control nodes. Other host applications remain outside DAInet's allocation;
resource exhaustion is an explicit job failure, not an isolation guarantee over
unrelated processes.

CPU and CUDA environments coexist with separate managed links. CUDA setup neither
installs a driver nor silently replaces the paid CPU environment. Runtime downloads
must remain hash-pinned and gain exact selected-artifact size/progress, interruption
and retry verification. Installation, device allocation and model activation each
require their appropriate existing owner/administrator confirmation. No host service
is changed during development; actual hardware checks use an isolated development
environment. Installed isolation evidence remains separate from direct GPU inference.

Upstream references: [PyTorch 2.8 installation versions](https://docs.pytorch.org/get-started/previous-versions/)
and [NVIDIA CUDA 12.8 Turing compatibility](https://docs.nvidia.com/cuda/archive/12.8.1/pdf/Turing_Compatibility_Guide.pdf).
The PyTorch allocator fraction API is not treated as a device-wide hard limit.

## ADR 0087 — Bounded uncharged local job history (development)

Date: 2026-11-06. Local Use AI currently shares a lifetime 4,096-row job limit
with private paid work. Separate the admission bounds and archive only terminal,
expired, zero-budget local jobs with zero provisional units and no receipt. Keep
256 recent terminal local jobs, all active jobs, and 32 locally signed archive
batches. Each archive captures the exact specification, outcome and event history
before transactional deletion. Bind the archive chain to the existing node key;
retain a monotonic wall-clock floor and reject stale writers/clock rollback.
Expose bounded export/verification for longer retention. Archive records are local
activity evidence, never payment or public-finality authority. Private financial
receipts, holds and disputed accounting remain untouched and require their own
accounting-preserving retention design.

## ADR 0088 — Retry exact advisory quotes after ambiguous transport loss

Date: 2026-11-06. Installed public23 GTK checks exposed a two-second peer
transport timeout after role peers had persisted their issued quotes. Retrying
the whole UI operation would generate another intent and consume bounded quote
capacity. Retry the identical signed request at most three times per role, with
250 ms between attempts and a 30-second total peer-quote bound. Revalidate the
original request lifetime on each attempt. Keep the existing transport limits,
role signatures, immutable saved offers, fresh funding checks and explicit owner
approval. Invalid successful replies fail verification immediately. This changes
client availability behavior only; no consensus rule or spending authority changes.

## ADR 0089 — Explicit bounded replay epochs for discovery capabilities

Date: 2026-11-06, development. Legacy capability sequence floors have a lifetime
4,096-issuer bound. Do not prune them or silently relax their replay semantics.
Introduce opt-in profile 7 with identify/capability namespace 7 and a distinct
signed capability-envelope v2 domain. Only kind 1 may use v2. Its authenticated
issued time selects a five-minute epoch; its expiry is at most 60 seconds and
cannot cross that epoch's end. Acceptance requires the receiver's current epoch,
a persistent monotonic clock floor, nonce uniqueness and increasing per-issuer
sequence within that epoch. A previous epoch is unusable before its state retires.
Clock skew at an epoch boundary may temporarily delay discovery; it cannot restore
old authorization. Capabilities remain untrusted discovery hints, never work or
payment authority. Existing profiles and all financial envelopes remain unchanged.

Use a separate protected replay journal rather than deleting legacy security or
financial history. Bound active sequence/nonce rows and retain 32 node-signed
aggregate epoch archives with a chained digest/count and monotonic head. Aggregates
are not complete per-announcement histories. Retain exact replay checks within the
current epoch, atomic rollover and stale-writer/clock/key rejection. Identity
flooding can still deny current bounded capacity until the epoch ends; this does
not claim Sybil resistance or relax peer/rate/concurrency limits. Genesis-spec 6
selects profile 7 while retaining application 8/reservation rules 7: transport
versioning must not silently introduce a new ledger rule or migrate an old pin.

## ADR 0090 — Typed funded transfer evidence (development, integration pending)

Date: 2026-11-06. Add a separate typed transfer job and exact recipient receipt,
without interpreting inference prompts as service commands or importing private
receipts into public balances. A job commits to the network/reservation genesis,
governed assignment, admitted manifest, distinct provider and paying recipient,
request nonce and sorted unique content chunks. Bound each job to 64 chunks,
64 MiB per chunk and 4 GiB total; accepted units are exact unique content bytes.
Retries, wire overhead and duplicated chunks never increase those units.

Use distinct fixed transfer runtime/suite identities and a distinct job/signature
domain. Existing inference assignments cannot authorize transfer. Reuse existing
rules-7 funded caps and ordered provider starts only after fresh authenticated
proofs, exact admitted content and local consent are supplied by integration.
Recipient code streams each chunk through its existing content-ID hash before
producing an acknowledgment bound to the exact intent, work ID and start nonce.
A signature proves recipient provenance; it does not prove routing, unique humans,
independent operators or resistance to payer/provider collusion. Existing funded
review/adjudication and finite payer funds remain mandatory for any payment.

This increment defines and checks evidence only. Governance/admission, durable
one-use service execution, public peer dispatch and settlement integration remain
required before enabling it. It adds no public endpoint/default/profile or runtime
authority. Custody requires a separate lease-period challenge design and must not
be represented by a transfer receipt or an end-only storage sample.

ADR 0090 authorization implementation: a separate typed start-signing entrypoint
uses the existing durable sequence exclusion and immutable signed-start table.
The legacy reviewer/adjudicator entrypoint continues to reject provider role 1.
Admission verifies fresh rules-7 funding, original registry authority and the exact
signed manifest, merges certificate records into preserved local registry history,
then consumes the existing runtime-admission tombstone. Previously observed
revocations cannot disappear through an older certificate. A non-cloneable grant
expires at the authenticated header-age bound and also uses a monotonic deadline.
Result signing derives the commitment from the recipient receipt, requires the
exact durable admission and saves immutable signed bytes before publication.
No caller-supplied result hash is accepted by this typed path. This is library
integration; daemon owner-policy enforcement, peer dispatch, durable receipt
recovery and complete public service lifecycle are still required.

ADR 0090 daemon integration design, 2026-11-06: quote specification v3 carries a
canonical typed transfer job, prices exact unique content bytes, and has no token
allowance. A separate opt-in owner price policy defaults to absent; inference
prices cannot authorize transfer offers. Advisory provider inventory checks only
bounded file metadata. Actual execution verifies content hashes. The desktop
reviews the separate byte and committee rates with cancel as the default.

Evidence v3 carries the recipient-signed content receipt. Committee execution is
a fixed recipient-attestation check against fresh original funding and registry
proofs, followed by the existing one-use admission and signed decision protocol.
It does not claim independent observation of physical delivery. No rejected or
missing receipt earns a provider result. Existing finite holds, quorum, challenge,
adjudication and timeout/refund rules remain mandatory.

Planned daemon delivery uses an explicit typed dispatch and authenticated bounded
range session for its payer only. An in-memory grant expires with finality and is
never recreated from a receipt or after interruption. A separate immutable scoped
receipt row is written before acknowledgment; restart may drain an existing
receipt into a saved result, but cannot re-execute the transfer. Scheduler schema
4 adds these rows to the existing authenticated terminal archive/retirement
boundary. Owner sharing/storage, pause and transport bandwidth limits remain
mandatory. No public exposure or production acceptance follows from this change.

ADR 0090 continuation: large content transfers may refresh only an existing live,
non-cloneable grant using fresh original funding/start/registry proofs and the
exact immutable admission record. This does not consume another opportunity,
recreate a grant after restart, or revive an expired grant. Header-age policy
cannot increase during continuation. Wall and monotonic deadlines remain checked
on every range; an independent owner execution deadline caps the entire session.
Transient start submission retries reuse immutable signed bytes. Proof failures
before committee admission remain retryable; consumed opportunities do not.

ADR 0090 live revocation boundary: a grant retains the authenticated original
registry description and manifest. Each range must re-evaluate preserved records
under that original authority, so an observed revocation stops delivery even
before the next proof refresh. Registry replacement does not silently substitute
new authority for an existing funded scope. Session and registry locks use a
consistent order, and network preparation acquires neither session nor registry
locks. This tightening follows the transfer baseline; focused authorization, strict lint
and actual GTK/live settlement/restart checks pass.

## ADR 0091 — Funded sampled custody (source implementation in progress)

A custody job binds a separately governed runtime/suite, original funding scope,
payer, distinct provider, admitted manifest, sorted unique leased chunks, exact
byte-seconds and a bounded lease duration. Reuse finite rules-7 holds; no issuance,
private receipt import, automatic subsidy or protocol-pin migration. Quote review
must state the sampling and operator-independence assumptions.

A provider's initial result is explicitly a lease offer commitment, not a claim
of completed custody. This enables the existing finalized reviewer-start ordering.
Each funded reviewer must consume a durable one-use execution admission before
its bounded observation session, generate unpredictable nonces during that session
and verify complete sampled chunk bytes in three time-separated rounds. Only a
completed duration and all successful rounds permit its acceptance vote and exact
byte-seconds. A final quorum, normal challenge window and existing adjudication
rules remain necessary for payment. A single end-of-lease sample is insufficient.

Provider data is protected by an expiring local store lease while serving funded
challenges. Fresh original funding/registry proofs, retained revocations, owner
pause/allocation, deadline, concurrency and bandwidth checks remain mandatory.
Interruption cannot recreate an execution grant. Only saved signed evidence may
drain after restart. Adjudication must inspect preserved signed observation
transcripts; current samples cannot establish past storage.

Distinct assigned signing keys do not prove separate operators, continuous
physical possession between samples, or resistance to outsourced responses.
Those assumptions and independent deployment evidence remain explicit. Finite
payer funds bound demand manipulation; no claim of general proof-of-storage or
public-production acceptance follows. This increment begins with typed evidence;
no peer custody execution is enabled until all authorization and owner boundaries
are integrated. Existing transfer and inference identities remain unchanged.

ADR 0091 bounds: initial custody samples are complete chunks up to 4 MiB (the
pinned trained catalog's chunk size), with a quoted 15–60 second response bound.
The lease is 30–300 seconds and at least twice that response bound, keeping the
three observation rounds distinct. Providers and witnesses still enforce their
owner's overall time and bandwidth limits; slow/unavailable samples cannot be
claimed as success. Larger manifests can lease bounded subsets. These are
explicit candidate limits, not a claimed network latency or arbitrary-model SLA.

ADR 0091 cache boundary: first use of exact chunk leases upgrades only the local
store schema from 1 to 2, preserving files, pins, root leases and existing records.
Old binaries reject schema 2. Stores that do not use chunk leases remain schema 1.
At most 64 leases of 64 existing complete manifest chunks protect exactly the
requested existing content for at most 600 seconds; they confer no execution or
financial authority. Same-ID retries must match root, content and original expiry.
GC and lease creation serialize in an immediate transaction, preventing a new
lease from racing deletion of already selected files. Expiry/release permits
normal cache cleanup; interruption does not recreate a funded execution grant.

ADR 0091 history boundary: scheduler schema 5 retains canonical custody witness
observations and their exact matching decision fragment in an immutable bounded
journal (4,096 rows, 20,000 bytes each, at most 16 per intent). The existing
registered-scope and authenticated terminal-retirement/archive rules apply.
Migration preserves earlier transfer receipts, requests, votes and archives; old
binaries reject version 5. Historical adjudication requires the original funded
reviewer quorum's complete signed observations, not new samples or an offer alone.
Missing history yields no vote. These attestations retain the declared quorum and
physical-independence assumptions; they confer no fresh observation authority.

ADR 0091 quote integration finding: selecting the full assignment lifetime from
one payer head caused a peer one block behind to correctly reject the quote's
final deadline. All public quote builders now reserve up to 32 blocks (10% of
the bounded lifetime) for ordinary peer height skew. Each signer still validates
its own fresh authenticated height and exact deadline; no freshness, maximum
lifetime, consent or signed price is relaxed. Larger skew remains a bounded
quote failure. This is a conservative deadline selection, not a block-time SLA.

ADR 0091 live integration findings: the original sampling handler performed
network finality refresh inside the one-second peer work response budget. The
provider now queues at most one exact signed challenge per assigned witness
(maximum 16), with ordered rounds and immutable same-round retries. Its existing
live session worker prepares fresh original proofs and verifies the finalized
witness start before answering. Polling returns an empty pending response until
that exact answer exists; it cannot extend the original signed response deadline,
restore an execution grant, or reserve additional paid units. Stale/unavailable
proofs yield no sample answer. Owner/resource/registry checks remain on every
request and every live worker iteration. Reviewer scheduling anchors its later
rounds after creating the first actual challenge, avoiding premature rounding.

A lost provider offer submission response is also ambiguous: after exact durable
staging the still-live provider session continues renewing while the existing
result courier retries those identical bytes. The session is never recreated
from the offer or after restart. Initial campaigns a–c failed and remain retained;
these corrections are development work, not passed network acceptance.

ADR 0091 handler isolation: public operations 60–70 no longer share one serial
network-refresh handler. Four bounded tasks, each with an eight-second maximum,
serve these independent typed operations; private mutable compute sessions retain
their serial path. Closed response channels are discarded before work starts.
This is request preparation concurrency, not execution concurrency or relaxed
transport limits. The original durable verifier and job-store locks still
serialize authorizing mutations. Completed live witness observations also retry
transient final proof preparation while their original grant remains fresh;
expiry/revocation still prevents a vote, and restart cannot recreate an observer.

ADR 0091 sampling scheduling: reviewer network refresh runs between finite
samples; the byte/answer path rechecks the existing grant, registry revocations
and owner limits without awaiting a redundant network refresh. Authority expiry
still fails closed, even if a quoted response maximum is longer. Pending provider
samples trigger a refresh no more often than once per second, while idle renewal
retains the five-second interval. Exact sample timestamps and first preparation
errors are logged without content or challenge secrets. The first passing local
quorum used three real observations; one unavailable witness did not vote.

## ADR 0092 — Explicit owner public cache repair (2026-11-06, development)

The private replication loop's leases, demand ledger and reward evidence are not
public payment authority. Public mode must not call that local private path or
emit/import its reward messages. The existing operation-50–52 network rejection
remains. An explicit owner setting may maintain selected local admitted model
copies using the existing read-only verified content transport, without spending
credits, creating work receipts or claiming independent network replicas.

Public cache repair requires current fresh governed registry admission on every
bounded fetch step, explicit sharing/storage/resource allocation, configured root
consent, owner pause/schedule/battery/idle/RAM/disk/time/bandwidth limits and one
content-capacity slot. Each cycle is limited by the configured byte/time budget,
retains verified resumable partials, and reports unavailable donors honestly.
Signed inventory/capability claims are discovery hints, not proof of current
possession or physical independence. Every selected root requests a local copy;
remote claims cannot suppress owner-requested local repair. A short local lease
protects that copy only while the owner keeps repair enabled. No arbitrary peer
request may add a root or enlarge these limits.

Management and desktop must expose revision-bound preview/default-Cancel review,
explicit restart acceptance and the absence of automatic earnings/spending. Paid
custody continues through the separate finite-funded quote/confirmation path.
Network-wide funded lease renewal/placement, independent churn evidence and P11
acceptance remain separate unfinished work. This follows frozen public27 and
cannot be attributed to that package. No new protocol or consensus version is
selected by this owner-local repair increment.

ADR 0092 implementation findings: some peers advertise a manifest without its
content. A bounded cycle that always tries the same first peer cannot recover.
Keep a per-selected-root donor cursor, advance it before each attempted read, and
prefer the donor that returned valid data on the next cycle. Reserve the entire
65,540-byte codec response allowance before every attempt, including failures;
partial or corrupt replies cannot exceed the owner's cycle budget. Root selection
is capped at 16, so cursor memory is bounded. Current admission and owner limits
are rechecked after network awaits before accepting bytes. Actual same-host donor
loss/pause/resume passes with unchanged public credits; independent replica
placement is not implied. The first authorization fixture also lacked required
bootstrap pins/allowlisting; those fixture failures are retained.

## ADR 0093 — Concurrent governed service assignments (development)

Date: 2026-11-06. The current chain has one active assignment, so enabling a
storage service displaces inference even though governance already supports 64
policy identities. Add explicit application 9 / reservation rules 8; legacy
application versions retain their exact roots, single-assignment behavior and
funding semantics. No existing chain, profile or client opts in implicitly.

Rules 8 retain a current assignment for each of the existing bounded 64 governance
policy slots. The genesis policy remains the default selector for legacy-shaped
inspection; publishing another slot does not change it. A new slot starts at epoch
1; replacing its assignment advances exactly one epoch. Retired policies keep
that slot's latest assignment/epoch so old authority cannot revive. Slots are
reusable through governed replacement; the existing 64-policy identity capacity
is not removed or represented as unlimited model capacity.

Every publication requires the existing delayed exact-quorum governance approval
of its complete assignment hash. New funding selects an exact current assignment
and requires that slot's current enabled approval and matching registry bytes.
The payer cannot select historical authority for new work. Every funded hold
continues to reference its original immutable assignment/registry and all original
role/start/decision boundaries; disabling or replacing one slot does not affect
unrelated slots or strand draining work. Rules-7 scoped intents, sequence floors,
finite conservation and terminal retirement remain intact. Current slots and
funded history protect referenced assignments/registries from retirement.

Canonical checkpoints commit the bounded policy-to-assignment map. Current
policy/assignment proofs remain keyed by policy, historical proofs by assignment
hash; callers must select rules 8 explicitly. Registry publication may satisfy any
current exact-approved slot, but never a historical or unapproved assignment.
Bounded catalog discovery, daemon/broker authorization, owner model/service
selection, explicit profile activation and paid validation/pipeline integration
remain later required wiring, not completion implied by the consensus kernel.

Focused development checks must cover two independently governed service slots,
concurrent finite funding, replacement/retirement isolation, old-hold draining,
proof substitution, replay after state retirement and exact checkpoint recovery.
This work starts after frozen public28; its earlier evidence cannot cover it.

ADR 0093 discovery boundary: a new kind-7 proof commits the complete sorted
current-slot index (at most 64 policy/assignment pointers). The index includes
disabled slots to preserve epoch history; it confers neither enabled-policy nor
model/runtime authority. Fresh pinned-header verification also enforces the durable
clock floor. Peer discovery requests explicitly supply the 32-byte application
genesis in optional finality-query tag 7; absence preserves legacy wire bytes.
Catalog responses use explicit bundle schema 5. Recovery header-only requests
cannot request catalog state, and legacy consumers reject unsupported requests
or bundle versions. Selected slots still require independent current assignment,
policy and registry proofs at the same authenticated root before any work.

ADR 0093 authorization continuation: rules 8 must be explicitly selected at each
fresh funding/start/result/runtime/cancellation boundary. The payer sequence
exclusion remains shared across all policy slots. Scoped retirement gains an
explicit rules selector; legacy entry points remain fixed to rules 7, and rules-8
archives record the selected rules alongside the unchanged signed terminal proof.
No missing reservation may be labeled never-funded after sequence consumption.
Service-specific grants and daemon/broker profile activation remain separately
required before a public rules-8 client can execute paid work.

ADR 0093 service continuation: typed transfer/custody admission explicitly selects
rules 7 or 8 and stores that selector inside each private non-cloneable grant.
Renewal, sample opening and review completion reject a changed selector. Provider
starts and transfer results gain explicit-rule methods while old methods stay
fixed to rules 7. Custody offers use their original private grant. Daemon service
contexts and terminal archives carry the pinned profile rules; profile 8 remains
unavailable until catalog/runtime integration is complete.

For catalog-enabled proof transport, a source may decode the bounded assignment
leaf solely to choose the policy proof to fetch for each watched reservation.
This unverified hint grants no authority: the consumer must verify the actual
funded assignment, reservation, policy and registry at one authenticated root.
Legacy queries retain their default-policy behavior. No caller-supplied policy
is added to durable watches and no current assignment substitutes for old work.

ADR 0093 catalog paging: optional finality query tag 8 requests at most eight
sorted unique policy IDs and requires the explicit catalog genesis selector.
Recovery-only and legacy queries cannot request pages. Every returned slot has
separate current-assignment, policy and optional registry proofs at the exact
catalog/header root; its assignment ID must equal the complete index entry.
Clients must not combine pages from different roots or publish partial pages as
a complete catalog. Existing response and query byte limits remain unchanged.

ADR 0093 local runtime scope: optional FundedExecution tag 17 carries the exact
policy selected by the approved funded job. Rules 8 require a nonzero 32-byte
selector; older profiles require the field empty and retain their pinned default.
The daemon retrieves the original funded proofs, and the isolated broker verifies
them independently before its durable one-use admission. The selector is a query
hint, never a replacement for the assignment, reservation or policy proof.

ADR 0093 current model records: model-specific registry reads resolve authority
from enabled current slots for the exact canonical content root. If several such
slots disagree on registry authority, generic current-model operations fail closed;
exact funded operations keep their separately authenticated original authority.
Absent, disabled or stale catalog entries never fall back to startup/default
registry authority. Private operation and legacy default-policy readers remain.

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

ADR 0093 profile integration: candidate schema 8 explicitly selects rules 8 and
application 9 while retaining identify/7 epoch capability announcements and the
existing finality/1 bounded additive query protocol. Schema 7 and all older pins
retain their original rules and bytes. Genesis specification schema 7 creates
application 9; this is an explicit new candidate profile, never an automatic
migration or production default. First-join/recovery still requires owner-reviewed
pins and the existing trust boundary.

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

## ADR 0096 — Consensus-committed lifetime account totals

After public32, add an explicit application-v10/profile-v9 candidate for durable
account totals. Keep reservation authorization rules 8 and its catalog, work,
quorum and retirement semantics unchanged. New genesis selection initializes
an optional account-totals record committed by the existing account proof. Legacy
application versions omit that field and preserve their exact state roots; no
running journal or private balance is migrated automatically. Existing account
and reservation genesis identities remain bound to the selected application
identity.

Separate initial allocations, actual settled service receipts, settled spending,
refunds and currently reserved funds. Reserve is not spending; refunds are not
earnings. Update totals only in the same ordered state transition as balances,
never from local receipt caches or a provider claim. Keep lifetime receipt,
spending and refund counters as bounded fixed-width unsigned 128-bit integers;
serialize their decimal strings for display without floating-point rounding.
Require per-account and network conservation, canonical counter encoding and
exact account coverage during checkpoint restore. Totals survive terminal hold
and local-history retirement. Authenticated absence means no economic history: the new application only
retires zero-balance accounts whose allocation/receipt/spending/refund/reserve
totals are all zero. Economically used accounts remain within the existing
4,096-account bound; this does not claim unlimited identity churn.

Existing account proof transport carries the optional record. A profile-v9 client
requires totals for a present account and validates their arithmetic against the
proven balance; it may synthesize only all-zero totals after authenticated account
absence. Older profiles explicitly report unavailable totals rather than deriving
lifetime figures from their bounded recent reservations. Totals confer no new
spending authority and do not broaden execution or membership permissions. This
is candidate source implementation, not a deployed network upgrade.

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

A cancellation request is durable intent, not a refund certificate. The requester
must continue to authenticate the funded reservation and wait for ordered final
closure before persisting a terminal charge/refund. A cancelled request cannot
start more work; work already finalized remains payable under its original
certificate. At the final deadline without an accepted decision, the entire
reserved line amount is refunded and the result remains unaccepted. The persisted
projection binds the original intent, approved maximum, finalized height and
cancellation flag, and rejects any charge/refund total above that maximum.

The same finalized-outcome function is used for accepted work, ordinary closure
and cancellation. Unreserved headroom under the approved maximum is not counted
as either a charge or a refund. This is a local outcome projection over an
already-authenticated closed reservation; it adds no authority to daemon input.

## 2026-11-22 — Public operator enrollment and first join

Each validator keeps its CometBFT and DAInet identities on its own host. Genesis assembly consumes public enrollments and the reviewed specification. Profile generation checks the independently pinned Tendermint header hash and authenticates the active policy, assignment and registry at the height committed by that header. The invited-node roster is part of the profile fingerprint. Joining requires explicit local approval of that fingerprint and keeps resource sharing disabled.

Desktop update-key enrollment requires an explicit installer option and uses the exact public keyring that verified the package. A conflicting installed keyring requires separate administrator action.

## 2026-11-22 — Open testnet release

The default network profile for a new testnet admits previously unknown peer identities. Validator governance and node-owner resource consent retain their separate authorization. The public client download and the expiring network checkpoint can be distributed separately.

The first publicly hosted preview uses four validators under one operator. Checkpoint publication compares all four local consensus commits. A joining client whose witness uses an older checkpoint requests exactly one historical light block from that witness. It verifies the height, chain ID and hash against the owner-approved profile and still requires ordinary quorum verification. The public release signer delegates only checkpoint publication to the server key.

## ADR 0100 — Windows and macOS desktop preview

The platform packages launch the Public40 amd64 Linux desktop in a per-user
QEMU guest. This keeps the existing systemd services, Polkit authorization,
filesystem permissions and signed package installer together. A host-native
daemon would require separate implementations and validation of those controls.
The Windows installer targets x64. The Mac bundle includes Intel and Apple
silicon launchers. Apple silicon emulates the x86-64 guest.

The launcher verifies a pinned Debian image before creating a writable disk.
The seed embeds the pinned Public40 release and checks its preview signature.
First boot requires an owner-selected password. Guest networking uses outbound
QEMU user networking with no host port forwards or shared folders. Joining a
network remains an owner action. Uninstalling the host launcher preserves the
guest disk. Reusing a disk preserves its identity. Host package signing,
notarization and installation checks on actual target hosts remain separate
release work.
