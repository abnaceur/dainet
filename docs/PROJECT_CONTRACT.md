# Decentralized AI Network
Linux-First Technical Implementation Specification and Agent Execution Contract

Document status: Implementation contract
Version: 1.0
Target: A working, installable Linux-first proof of concept that can evolve into a fully decentralized, model-agnostic AI execution network
Primary artifact inside the implementation repository: docs/PROJECT_CONTRACT.md

## 1. Contract purpose
This document is the binding implementation contract for the coding agent. The agent shall use it as the authoritative source for scope, sequence, architecture, quality gates, testing, documentation, and completion criteria.

The target is not a centralized GPU marketplace and not merely a remote inference proxy. It is a peer-to-peer network in which independent nodes can contribute storage and compute, discover each other, store cryptographically verifiable model fragments, form temporary execution groups, recover from node loss, produce signed work receipts, build reputation, earn compute credits, and spend those credits on network workloads.

The first release must be honest about its maturity. It is a Linux-installable POC and protocol foundation. It must prove the essential mechanisms locally and across a controlled multi-host Linux network. It must not claim production security, global permissionlessness, arbitrary-model support, privacy against compute providers, or trustless economic finality unless those properties have been independently demonstrated.

## 2. Agent operating rules
Before writing feature code, the agent shall:

Create or identify the repository root.

Copy this contract without weakening it to docs/PROJECT_CONTRACT.md.

Create docs/IMPLEMENTATION_STATUS.md containing every milestone and acceptance criterion as unchecked items.

Create docs/DECISIONS.md for architecture decision records.

Create docs/THREAT_MODEL.md before enabling execution from an untrusted peer.

Inspect the existing repository, licenses, uncommitted changes, supported toolchain, and applicable AGENTS.md files.

Record the detected environment and chosen versions in docs/DEVELOPMENT.md.

Execute milestones in the order defined here. A later milestone may start only after the preceding milestone's required tests and acceptance gate pass.

The agent shall never silently alter scope. If a required decision is missing and materially changes protocol compatibility, security, economics, or data persistence, it shall document options and stop for a human decision.

The agent shall preserve user changes, avoid destructive Git operations, keep commits logically separated, and update the status document after each verified milestone. It shall not mark a task complete based only on compilation or mocked behavior.

### 2.1 Required agent skills
The implementing agent must demonstrate these working capabilities, whether supplied as explicit agent skills or handled through its native tools:

Linux systems engineering: systemd, user/group permissions, XDG paths, signals, process lifecycle, package installation, journald, firewall documentation, NVIDIA/AMD detection.

Rust engineering for the node daemon, protocol types, secure concurrency, deterministic serialization, resource accounting, and CLI tooling.

Python ML runtime integration for Hugging Face-compatible inference workers and a narrow reference execution backend.

Peer-to-peer networking: libp2p, Kademlia DHT, Noise-encrypted transports, signed announcements, NAT awareness, relay concepts, connection limits, and peer scoring.

Cryptography: Ed25519 identities, hashes, Merkle trees, nonces, signatures, replay prevention, canonical encoding, key-file permissions, and domain separation.

Distributed systems: eventual consistency, leases, heartbeats, idempotency, retries, timeouts, quorum boundaries, partitions, failover, reconciliation, and clock-skew tolerance.

AI inference: model manifests, tokenizer compatibility, quantization metadata, whole-model execution, pipeline-stage execution, sampling parameters, KV-cache implications, and device placement.

Storage systems: content-addressed chunks, atomic writes, corruption detection, quotas, garbage collection, replication health, and resumable transfer.

Security engineering: threat modeling, sandboxing, supply-chain controls, malicious peer handling, workload limits, log redaction, and safe defaults.

Installer/release engineering: architecture-specific release artifacts, checksums, signatures, offline-friendly packages, uninstall/upgrade paths, and CI release workflows.

API and schema design: Protobuf or equivalent versioned messages, OpenAI-compatible inference subset, stable errors, observability, and backwards-compatible migrations.

Documentation and testing: minimal high-value automated tests, reproducible multi-node scenarios, operator runbooks, and evidence-based milestone reports.

If the agent lacks a required capability or tool, it shall record the blocker instead of substituting an insecure or centralized shortcut.

## 3. Product principles
No mandatory central runtime dependency. After bootstrap, normal peer discovery, model inventory discovery, job negotiation, execution, and receipt exchange must continue without a project-operated API.

Local-first. A request uses the user's node when feasible; community resources are used only when requested or required.

Model data is content-addressed. Identity derives from canonical manifests and hashes, not filenames or mutable URLs.

Every peer is disposable. Availability comes from replication, leases, retries, checkpoints, and replacement—not assumptions about permanent nodes.

Contribution is rewarded only when useful and verifiable. Being online alone must not create spendable credits.

Reputation and balance are separate. Wealth cannot directly purchase trust.

Proposing is not approving. A reputable node may propose a model; independent validation is required for admission.

Protocol before UI. The CLI and daemon must expose complete functionality before a desktop GUI is considered.

Secure by default. Sharing is opt-in; resource limits are enforced locally; received artifacts are never trusted solely because a peer is reputable.

No premature blockchain. The POC uses a pluggable signed accounting state and deterministic reconciliation. A production ledger is a later design decision.

## 4. Release boundaries
### 4.1 POC release required scope
The POC must include:

Linux installer and uninstaller for x86_64; arm64 when the build environment supports it.

dainet CLI and dainetd daemon, with names configurable before public release.

Local cryptographic node identity.

Bootstrap-assisted libp2p entry followed by DHT peer discovery.

Signed capability, inventory, availability, and pricing announcements with TTLs.

Resource policy configuration for CPU, GPU, RAM, storage, bandwidth, schedule, temperature, battery/power state where observable, and pause/resume.

Content-addressed model manifests, chunks, Merkle verification, resumable transfer, quotas, pinning, and garbage collection.

Model proposal and a controlled validator quorum for POC admission.

Whole-model execution on one node.

One narrow distributed execution demonstration using a supported transformer family split into pipeline stages across two or more trusted test nodes.

Distributed job advertisement, bid/offer selection, reservation leases, direct encrypted peer sessions, cancellation, timeouts, retry, and failover.

Signed work receipts, provisional balances, replay protection, dispute state, deterministic reconciliation, and an auditable local journal.

Multidimensional reputation calculated from observed, signed events.

LOCAL, COMMUNITY, and HYBRID request policies. HYBRID may use local preprocessing or a local stage plus community stages; its limitations must be explicit.

OpenAI-compatible subset for model listing and chat/text completion streaming.

Health, metrics, structured logs, diagnostics bundle, and reproducible multi-node demo.

Documentation necessary to install, join, operate, upgrade, troubleshoot, and uninstall.

### 4.2 Explicitly excluded from POC
A transferable cryptocurrency, exchange listing, token sale, wallets holding monetary assets, or financial claims.

Production-grade Byzantine consensus or an assertion that provisional credits are globally final.

Anonymous arbitrary container execution.

Distributed training, fine-tuning, video generation, robotics, or general scientific jobs.

Trustless verification of arbitrary GPU computation.

Confidential inference on untrusted peers without a separately validated TEE or cryptographic privacy design.

Cross-region token-by-token tensor parallelism as a supported performance feature.

Desktop, mobile, or web administration UI.

Windows or macOS installers.

Automatic execution of model-supplied remote code.

Proprietary or license-incompatible model redistribution.

These are post-POC roadmap items, not unfinished POC requirements.

## 5. Success definition
On clean supported Linux machines, an operator can install the software using one documented command or a downloaded package, initialize a node, configure resource limits, join a test network, contribute storage or compute, retrieve an admitted model by content hash, serve or request inference, see signed receipts and provisional credits, stop a participating node during a workload, observe bounded recovery, restart nodes without state corruption, and uninstall cleanly.

The demo must run without a central coordinator after bootstrap peers have introduced participants. Bootstrap nodes may help peers find the network but must not own scheduling, balances, model inventory, or inference routing.

## 6. Recommended implementation stack
The default stack is:

Rust stable: daemon, CLI, protocol, peer networking, storage control plane, scheduler negotiation, accounting journal, reputation, installer helpers.

Tokio: asynchronous runtime.

rust-libp2p: TCP and QUIC transports, Noise security, Yamux, Kademlia, identify, ping, relay and AutoNAT where stable.

Protobuf with deterministic/canonical signing envelope: wire schemas. JSON is allowed only for human configuration and exported diagnostics.

SQLite in WAL mode: local durable metadata, journals, peer observations, jobs, receipts, balances, and migrations. Model chunks remain filesystem objects.

BLAKE3: chunk hashing and Merkle construction unless interoperability demands SHA-256. Manifest identifiers must specify the algorithm.

Ed25519: node signing identity.

Python 3 isolated runtime worker: narrow Hugging Face/PyTorch backend accessed through a versioned local Unix socket or localhost gRPC interface. Model code execution remains disabled.

Safetensors: required weight format in POC.

OpenTelemetry-compatible metrics/traces and JSON logs: with Prometheus exposition as the baseline.

systemd: production Linux service lifecycle.

Any deviation must be justified in docs/DECISIONS.md before implementation.

## 7. Repository structure
The repository shall converge on this logical organization:

docs/ — contract, architecture, protocol, threat model, operations, development, status, decisions, demo instructions.

crates/cli/ — user commands and human-readable output.

crates/daemon/ — process lifecycle and subsystem composition.

crates/protocol/ — message types, canonical signing, versions, errors.

crates/identity/ — keys, node ID, signing, verification.

crates/p2p/ — transports, discovery, announcements, request/response protocols.

crates/store/ — chunk store, manifests, inventory, leases, GC.

crates/scheduler/ — requirements, offers, route construction, reservations, failover.

crates/accounting/ — receipts, journals, balance projections, reconciliation.

crates/reputation/ — evidence and dimension scoring.

crates/api/ — local control API and OpenAI-compatible gateway.

crates/resource-agent/ — detection, quotas, throttling, pause conditions.

runtime/python/ — pinned ML worker and supported backend adapter.

proto/ — versioned schema definitions.

config/ — documented examples, bootstrap test configuration.

packaging/ — install scripts, systemd unit, deb/rpm metadata when implemented.

scripts/ — demo orchestration and developer utilities.

tests/ — only cross-component and scenario tests not colocated with units.

.github/workflows/ or equivalent — lint, required tests, artifact build, SBOM, release.

## 8. Node architecture
Each node contains independently testable subsystems:

Identity manager: creates/loads a private key, derives node ID, signs envelopes, rotates transport certificates if used, and protects key files with owner-only permissions.

Resource agent: inventories hardware and enforces the owner's local sharing policy.

Peer service: manages authenticated connections, DHT records, peer limits, bans, backoff, and observed addresses.

Model store: manages manifests, chunks, verification, pins, reservations, leases, and garbage collection.

Registry view: maintains locally verified model proposals and validation decisions learned from peers.

Scheduler: publishes availability, evaluates job requirements, exchanges signed offers, reserves capacity, and builds execution routes.

Runtime supervisor: starts a restricted inference worker, applies deadlines/resource limits, and terminates it safely.

Accounting engine: creates and verifies receipts, journals events, detects replay/double-use locally, reconciles with selected peers, and calculates provisional balance.

Reputation engine: derives dimension scores only from admissible evidence.

Gateway: exposes loopback control APIs and the documented OpenAI-compatible subset.

Observability service: health, metrics, structured logs, audit events, and redacted diagnostics.

No subsystem may rely on mutable global state hosted by the project operator.

## 9. Identity and trust
On initialization, a node generates an Ed25519 keypair using the OS cryptographic random source. The node ID is derived from its public key. The private key is stored outside the model cache, mode 0600, owned by the service account, and never printed or included in diagnostics.

Every protocol object that can affect inventory, reservations, accounting, reputation, validation, or governance must include:

protocol name and version;

message type and domain-separation tag;

issuer node ID;

monotonic local sequence or unique nonce;

issued time and expiry time where relevant;

payload hash;

signature.

Receivers enforce size limits, signature verification, expiry, replay protection, and schema version compatibility before persistence or action.

The POC trust modes are:

private: explicit peer allowlist; default for the first multi-host demonstration.

community-test: public discovery with restricted model validation and capped workloads.

open-experimental: disabled by default and visibly marked unsafe.

## 10. Networking and discovery
Bootstrap nodes provide initial peer addresses only. At least two independently operated bootstrap addresses must be configurable. The node must continue functioning with already-discovered peers when all bootstrap nodes are stopped.

The DHT stores short-lived signed provider records and pointers, not private keys, large manifests, model bytes, balances, or unbounded telemetry. Provider records cover node capabilities, model manifests, individual chunk providers, admitted-model validation summaries, and job-market topics.

Announcements have TTLs and are refreshed before expiry. Stale records must not be treated as live capacity. Nodes independently measure reachability, latency, and transfer throughput; self-reported performance is advisory only.

Direct protocols shall cover manifest retrieval, chunk transfer, job negotiation, execution-stream setup, receipt exchange, challenge/verification, and reconciliation. Each protocol has a semantic version, maximum message/frame size, timeout, concurrency limit, and explicit error codes.

NAT traversal begins with direct TCP/QUIC, AutoNAT, hole punching where supported, and optional community relays. Relay dependence and bandwidth accounting must be visible. A relay is transport infrastructure, never an authoritative scheduler.

## 11. Resource policy and safety
The owner configures absolute limits rather than hints:

maximum CPU percentage and core count;

maximum system RAM and reserved free RAM;

selected GPU devices and maximum VRAM per device;

storage quota and cache path;

ingress/egress bandwidth caps;

maximum concurrent jobs;

sharing schedule;

idle-only mode;

pause on battery when detectable;

pause at configured GPU temperature when supported;

minimum disk space;

allowlisted workload/runtime types;

maximum job duration and output size.

The daemon must reject reservations exceeding current enforceable limits. Resource changes cause announcements to be refreshed and conflicting offers to expire. A local pause takes precedence over network obligations; graceful cancellation receipts are emitted when possible.

## 12. Model format and content-addressed storage
A canonical model manifest includes:

manifest schema version;

model name, version, source, author and license declaration;

architecture and supported task;

immutable tokenizer/config/artifact hashes;

weight format and quantization;

chunking algorithm, chunk size, ordered chunk list and Merkle root;

total size;

minimum runtime adapter/version;

supported execution strategies;

stage boundaries for the one supported distributed pipeline;

hardware requirements and tested compatibility;

safety flags, remote-code requirement (must be false in POC), and validation suite reference;

proposer signature.

Chunks are written to a temporary path, verified, fsynced where appropriate, and atomically renamed into the content store. Corrupt partial data never becomes advertised inventory. Transfers support ranges or resumable chunk boundaries, multiple providers, bounded parallelism, and per-peer rate limits.

Garbage collection never deletes pinned chunks, chunks reserved by an accepted job, chunks within a replication lease, or artifacts required by an admitted manifest unless policy explicitly permits archival eviction. GC produces audit events.

## 13. Model proposal and admission
POC admission is decentralized in mechanics but intentionally narrow in governance.

An eligible proposer signs and publishes a complete manifest.

Validators independently fetch all required artifacts from content-addressed sources.

Validators verify hashes, license declaration presence, supported architecture, safetensors format, remote-code prohibition, tokenizer load, deterministic smoke inference, memory claim tolerance, and reference-output tolerances.

Each validator publishes a signed decision bound to the exact manifest root.

A model becomes admitted in a node's local registry view when its configured quorum policy is satisfied.

For the POC, the validator set may be configured by a signed genesis network profile or local trust policy. This is not final governance. The implementation must isolate admission policy behind an interface so a later protocol can replace it without changing model identity or storage formats.

A rejected proposal remains addressable for audit but cannot be selected by default. Revocation is a new signed state transition; history is never rewritten.

## 14. Replication and self-healing
Every admitted manifest has a replication policy specifying minimum active replicas, minimum archival replicas, region/network diversity targets when observable, and health thresholds.

Each node independently derives replication need from signed inventories, successful probes, demand observations, lease expiry, and local policy. The POC shall avoid electing one permanent repair coordinator. A deterministic priority calculation plus randomized backoff prevents every node from repairing the same shortage simultaneously.

Replication leases bind a custodian, content root, duration, expected proof schedule, and provisional reward terms. Storage proof in the POC may use unpredictable sampled chunk-range challenges combined with full hash verification on ingest. Documentation must state that this is deterrence and evidence, not a general proof-of-replication theorem.

Demand affects target replication through a capped, documented formula. It must include a stable minimum so an admitted low-demand test model does not disappear immediately. Sybil-resistant global demand measurement is a future requirement; the POC uses signed, rate-limited observations and conservative caps.

## 15. Scheduling and job lifecycle
A job request contains an immutable job ID, requester identity, admitted model root, execution strategy, input commitment, sampling/processing parameters, resource/security requirements, deadline, maximum budget, verification tier, and expiry.

The lifecycle is:

CREATED → ADVERTISED → OFFERED → RESERVED → RUNNING → VERIFYING → SETTLED

Terminal alternatives are CANCELLED, EXPIRED, FAILED, and DISPUTED.

Transitions are idempotent and journaled. Reservations use expiriring signed leases. Nodes cannot oversubscribe enforceable GPU memory. Candidate selection considers model locality, measured latency and throughput, available VRAM/RAM, topology, reputation dimensions, offered price, security tier, and route completeness.

Multiple nodes may calculate routes. The requester chooses and signs one route; no central service assigns it. A route plan identifies stages, primary and optional standby peers, stream endpoints, expected tensor metadata, per-stage deadlines, and receipt shares.

For interactive inference, the POC should prefer a whole-model provider. Distributed pipeline execution is selected only when the model cannot fit, when explicitly requested for demonstration, or when its measured cost is acceptable.

## 16. Execution modes
LOCAL: the local runtime possesses the admitted model and sufficient resources. No network credit is charged except optional downloads.

COMMUNITY: one remote provider or a temporary peer pipeline executes the request. The requester pays provisional compute credits.

HYBRID: a documented portion executes locally and the remaining stages execute on peers. Local useful work reduces remote charges according to signed stage receipts.

The CLI must allow auto, local, community, and hybrid policies and show the selected mode before nontrivial expenditure. auto uses a configurable maximum-credit ceiling.

The POC distributed backend supports exactly one architecture family and fixed validated stage boundaries. Unsupported models fall back to whole-model execution or return a clear incompatibility error. The network must not pretend arbitrary model splitting is supported.

All peer streams are encrypted and authenticated. Input privacy from the processing peer is not guaranteed. The CLI and API documentation must state this clearly.

## 17. Failure handling
Heartbeats are advisory; missed deadlines and failed application-level probes determine unusability. During route establishment, failure causes a new offer selection. During inference, the POC may restart the request from the beginning on an alternate whole-model provider or pipeline. Token-perfect mid-stream recovery is not required unless deterministic checkpointing is implemented.

The gateway must identify restarted streams or fail them clearly; it must never silently concatenate incompatible outputs. Charges apply only to verifiable completed units according to the receipt policy. Partial-work receipts must be explicitly identified and capped.

Backoff, circuit breakers, peer quarantine, maximum retry count, total deadline, and resource cleanup are mandatory. Restarting dainetd after abrupt termination must reconcile unfinished jobs and release expired local reservations without corrupting the journal.

## 18. Accounting and compute credits
POC credits are non-monetary, non-transferable protocol units. They represent locally projected rights based on signed receipts and are not advertised as an asset.

Receipts cover storage lease proofs, verified bytes transferred, completed whole-model inference, completed pipeline stages, and explicitly approved validation work. A receipt includes job/lease ID, parties, work type, units, pricing-policy version, start/end commitments, result or verification commitment, nonce, and signatures required by the policy.

The journal is append-only at the application layer. Duplicate receipt IDs, reused nonces, inconsistent sequence numbers, invalid signatures, expired offers, and balance underflow attempts are rejected.

For the POC, balances are provisional views derived from receipts known to the node. Reconciliation exchanges compact journal summaries and requests missing signed objects. Conflicts become DISPUTED; they are not resolved by last-write-wins. The system must expose divergence and convergence metrics.

The ledger interface must allow later implementations such as BFT consensus, rollups, DAG consensus, or smart-contract settlement without coupling them to the scheduler or runtime.

## 19. Reputation
Reputation dimensions are stored separately:

availability;

execution correctness evidence;

latency/throughput performance;

reservation completion;

shard persistence;

validation agreement/history;

protocol compliance;

useful contribution history.

Scores decay toward uncertainty over time; they do not decay directly toward guilt. A network failure affects availability, not correctness. Evidence must be signed or directly observed, deduplicated, time-bounded, and resistant to unlimited self-reporting.

POC role thresholds may define new peer, compute provider, reliable provider, shard custodian, validator, and proposer. Thresholds are configurable network policy, not hard-coded identities. Reputation alone cannot approve a model or mint credits.

## 20. Verification and malicious peers
The POC implements tiered verification:

storage: ingest hashing plus unpredictable sample challenges;

deterministic validation jobs: compare against reference commitments/tolerances;

ordinary inference: signed completion, timing/resource evidence, and optional sampled redundant execution;

high-value test jobs: two providers or a provider plus validator comparison.

The protocol must treat model hashes as integrity evidence, not proof of correct computation. Invalid results, malformed streams, false capabilities, replay, equivocation, resource exhaustion, and receipt fraud must produce bounded penalties and quarantine evidence. Permanent slashing or financial penalties are excluded until governance and false-positive handling are formally designed.

## 21. APIs and CLI
Required CLI groups:

dainet init, identity show, config validate;

daemon start|stop|status or equivalent system service guidance;

node status, node pause, node resume, node diagnostics;

peer list, peer inspect, peer ban|unban;

resource show, resource set;

model propose, model validate, model list, model inspect, model fetch, model pin|unpin, model health;

job submit, job status, job cancel, job history;

credits balance, credits receipts, credits reconcile;

reputation show;

network status.

Machine-readable JSON output is required for status and list commands. Human output must identify provisional/experimental state.

The local API binds to loopback by default and requires a generated bearer token or Unix socket permissions. The OpenAI-compatible subset must document exact supported endpoints and fields. Unsupported fields return explicit errors rather than being ignored. Streaming uses server-sent events where compatible.

## 22. Configuration and persistence
System installations use /etc/dainet/config.toml, /var/lib/dainet, /var/cache/dainet/models, and /var/log only if not using journald. Per-user development mode uses XDG directories. Paths are overrideable.

Configuration has a schema version, documented defaults, strict unknown-key handling, validation without starting the daemon, and atomic updates. Secrets may reference files or environment variables but are redacted from outputs.

Database migrations are forward-only and transactional where possible. Before a destructive or incompatible migration, the upgrade path creates a documented backup and requires explicit operator action.

## 23. Linux installer: first implementation milestone
The installer is the first user-facing deliverable and must initially install a minimal daemon/CLI skeleton before later features are added.

### 23.1 Supported baseline
Ubuntu 22.04/24.04 LTS and Debian 12.

x86_64 required; arm64 best effort until CI hardware is available.

systemd host installation required.

Container-based developer/demo deployment may coexist but does not replace the host installer.

### 23.2 Installer behavior
The release provides a versioned .deb first. A convenience install.sh may download the correct signed package, but it must not pipe unaudited network content directly into a privileged shell in documentation. The script performs OS/architecture detection, disk-space check, dependency check, checksum/signature verification, package installation, service-user creation, directory creation with least privilege, configuration initialization, and a post-install health check.

The package installs the CLI, daemon, systemd unit, default configuration, license, notices, and shell completions. The service runs as a dedicated unprivileged user with systemd hardening. GPU device access is opt-in and documented.

The Python runtime must use a pinned virtual environment or separately versioned runtime package. It must not mutate the system Python environment. NVIDIA driver installation remains the operator's responsibility; the installer detects and reports capability without changing kernel drivers.

### 23.3 Required commands
install a specific version;

initialize private test mode;

enable/start service;

show service and node health;

upgrade with configuration preservation;

uninstall while preserving data by default;

purge only with explicit confirmation and exact target display.

### 23.4 Release integrity
Each release includes SHA-256 checksums, signatures, SBOM, dependency/license notices, version/changelog, supported OS matrix, migration notes, and reproducible build metadata where feasible.

## 24. Observability and operator experience
Logs are structured, rate-limited, and contain trace/job IDs but no prompts, generated text, private keys, bearer tokens, or raw activation tensors by default. Metrics include peer count, connection failures, DHT health, inventory freshness, transfer rates, chunk verification failures, store usage, job states, queue time, inference latency, failure/retry counts, receipt states, reconciliation divergence, runtime memory, and configured throttling events.

node diagnostics produces a redacted archive containing versions, configuration with secrets removed, recent bounded logs, health, hardware detection, database migration state, and connectivity checks. The user must review or explicitly authorize inclusion of sensitive network identifiers before sharing.

## 25. Security baseline
Before community-test mode, the implementation must address:

authenticated encrypted peer channels;

strict protocol and frame limits;

canonical signed messages and replay prevention;

safe parsing and decompression limits;

filesystem traversal and symlink protections;

model hash and safetensors validation;

remote model code disabled;

runtime user separation and process limits;

API loopback binding and authentication;

outbound/inbound connection caps;

per-peer quotas and bans;

dependency pinning, audit, SBOM, and secret scanning;

no shell interpolation of peer-controlled values;

log redaction;

safe upgrade and rollback documentation;

documented privacy limitations.

The threat model shall cover malicious peers, Sybil identities, collusion, eclipse attacks, poisoned bootstrap information, model poisoning, artifact/license fraud, chunk withholding, incorrect inference, receipt replay/equivocation, balance divergence, DHT spam, denial of service, decompression bombs, path traversal, runtime escape, privacy leakage, and compromised update infrastructure.

## 26. Required testing only
Testing must remain focused. The agent shall not pursue blanket percentage coverage or build a large low-value test suite.

### 26.1 Required unit tests
Only deterministic security or accounting logic requires unit coverage:

manifest canonicalization and ID stability;

signature validation and domain separation;

Merkle/chunk verification;

replay, nonce, sequence, and expiry rejection;

resource-limit calculation;

job state-machine transition rules;

receipt validation and balance projection;

reputation evidence deduplication and dimension isolation;

configuration validation.

### 26.2 Required integration tests
two nodes discover each other after bootstrap and retain connectivity after bootstrap shutdown;

manifest publication, chunk download from multiple providers, interruption, resume, verification, and corrupt-chunk rejection;

resource reservation cannot exceed local limits and expires correctly;

whole-model request produces a streamed response and signed receipts;

two-stage supported-model inference matches a reference tolerance;

provider disappearance causes bounded failure or reroute without double charge;

signed receipt reconciliation converges from missing but nonconflicting journals;

conflicting receipts enter dispute and do not silently alter balance;

daemon crash/restart preserves identity, store integrity, and journal state;

local API rejects unauthenticated and oversized requests.

### 26.3 Required installer tests
Run in clean Ubuntu 22.04, Ubuntu 24.04, and Debian 12 environments:

fresh install;

service starts and health check passes;

non-root daemon ownership/permissions are correct;

upgrade preserves identity/config/data;

uninstall preserves data;

explicit purge removes only documented application paths;

unsupported OS/architecture exits safely with a useful message.

### 26.4 Required demonstration test
A scripted scenario launches at least four independently configured nodes: requester, whole-model compute provider, pipeline stage provider, and storage/validator node. It admits a tiny license-compatible test model, distributes chunks, submits local and community inference, records receipts, stops one provider, demonstrates recovery or explicit bounded failure, restores replication, reconciles journals, and prints final health/reputation/balance evidence.

### 26.5 Tests not required for POC
No browser UI tests, mobile tests, exhaustive combinations of GPUs, global load tests, formal verification, chaos platform, blockchain smart-contract tests, distributed training tests, or arbitrary-model correctness matrix are required.

## 27. Milestone execution sequence
M0 — Repository and contract
Deliver repository structure, copied contract, status ledger, decisions log, development guide, license choice, CI skeleton, formatting/linting, and version command.

Gate: clean build, lint, contract files present, no feature claims.

M1 — Linux installer and daemon skeleton
Deliver .deb, service user, directories, systemd service, CLI/daemon IPC, configuration validation, health/status, upgrade/uninstall/purge semantics, and release checksums.

Gate: all required installer tests pass on the three baseline distributions.

M2 — Identity and secure local state
Deliver node identity, key permissions, signed canonical envelopes, replay cache, SQLite migrations, audit journal, and redacted diagnostics.

Gate: identity survives restart; signature/replay tests pass; no secrets appear in diagnostics.

M3 — Peer network and DHT
Deliver encrypted peer connections, bootstrap, DHT discovery, signed expiring capability records, peer inspection/bans, connection controls, and offline-bootstrap continuity.

Gate: integration discovery test passes; bootstrap shutdown does not stop established network operation.

M4 — Content-addressed model store
Deliver manifest schema, chunker, Merkle root, atomic verified store, inventory advertisements, multi-source resumable transfer, quotas, pinning, leases, and safe GC.

Gate: transfer/resume/corruption tests pass; no corrupt object is advertised.

M5 — Resource agent and local inference
Deliver hardware discovery, enforceable policy, runtime supervisor, approved tiny test model, whole-model local inference, streaming gateway, and metrics.

Gate: local request succeeds within limits; over-limit job is rejected; daemon remains stable after runtime failure.

M6 — Model proposal and validation
Deliver proposer eligibility policy, signed proposal publishing, independent validators, validation suite, quorum-based local registry view, rejection and revocation history.

Gate: valid proposal admits; modified artifact and remote-code model reject; no single proposer can self-approve.

M7 — Decentralized scheduling and community execution
Deliver job advertisement, signed offers, selection, reservations, direct execution session, receipts, cancellation, retry limits, and whole-model remote inference.

Gate: no central scheduler is used; remote streamed response and receipt test pass; provider loss does not double-charge.

M8 — Narrow sharded pipeline and hybrid mode
Deliver one validated transformer adapter, deterministic stage partitioning, stage route planning, activation transport, end-to-end sampling ownership, hybrid option, and explicit incompatibility handling.

Gate: at least two compute peers produce output within documented tolerance; stage loss results in bounded retry/restart or explicit failure.

M9 — Credits, reconciliation, and reputation
Deliver non-transferable provisional credit policies, signed receipt journal, convergence protocol, dispute handling, reputation evidence/scoring, and role thresholds.

Gate: reconciliation and conflict tests pass; score dimensions respond only to relevant evidence; UI labels balance as provisional.

M10 — Replication repair and controlled network POC
Deliver health calculation, challenge sampling, replication leases, demand-capped target adjustment, distributed repair backoff, four-node demo, operations runbook, final threat-model review, and release candidate.

Gate: required demonstration succeeds twice from clean installation; all mandatory tests pass; known limitations are published.

## 28. Definition of done for every milestone
A milestone is done only when:

implementation is complete and integrated;

required tests for that milestone pass in CI;

relevant threat-model entries and decisions are updated;

CLI/API behavior is documented;

installation or migration impact is documented;

status ledger contains evidence and commit/reference;

no placeholder or mock is presented as production behavior;

a human-readable demo command exists when applicable.

Compilation alone, mocked end-to-end tests, manually edited database state, or a Docker-only demonstration does not satisfy completion.

## 29. Agent progress and change-control protocol
At the beginning of each work session, the agent shall read docs/PROJECT_CONTRACT.md and docs/IMPLEMENTATION_STATUS.md, inspect repository state, and select the earliest incomplete unblocked milestone.

For that milestone it shall:

state the exact acceptance gate;

inspect existing implementation before editing;

record material architecture decisions;

implement the smallest coherent slice;

run only relevant required tests plus affected lint/build checks;

fix failures within scope;

update documentation and status evidence;

report completed, remaining, risks, and next exact task.

The agent must request human approval before:

changing this contract or excluding a required feature;

adopting a blockchain, token, or monetary mechanism;

supporting execution of arbitrary third-party code;

changing cryptographic identity or content IDs after persisted artifacts exist;

introducing a permanent centralized coordinator;

widening public network exposure beyond documented security gates;

redistributing a model whose license is unclear;

performing destructive migrations or deleting user model/data stores.

## 30. Performance targets for the POC
These are engineering guardrails, not global-network promises:

idle daemon memory target below 250 MiB excluding the ML runtime;

daemon startup health within 10 seconds on baseline hardware;

peer discovery within 30 seconds in the controlled LAN/demo environment;

reservation timeout and cancellation enforced within configured bounds;

chunk verification streams without loading whole large artifacts into RAM;

control API remains responsive while inference runs;

no unbounded queues, DHT records, logs, journal scans, or peer connections;

clean shutdown completes or force-terminates children within a documented maximum.

Actual inference latency is reported, not asserted, and varies by model, device, route, and network.

## 31. Documentation deliverables
The final repository must contain:

README with honest POC description and five-minute private-network start;

architecture and data-flow document;

versioned protocol specification;

model manifest specification and example;

project contract and implementation status;

decision log;

threat model and security disclosure policy;

Linux installation, upgrade, uninstall, and purge guide;

node configuration reference;

model proposer and validator guide;

operator/network bootstrap guide;

API/CLI reference;

troubleshooting and diagnostics guide;

credits/reputation semantics and limitations;

reproducible four-node demo;

roadmap clearly separating POC, beta, and research work.

## 32. Post-POC roadmap, not authorization
After M10, separate design and approval are required for public permissionless beta, validator-set decentralization, Sybil resistance, globally final accounting, governance, production dispute resolution, stronger proofs of computation/storage, TEEs and confidential tiers, additional model runtimes, image/audio/video workloads, checkpointed pipeline recovery, distributed training, Windows/macOS clients, desktop UI, and incentive mechanisms with monetary value.

## 33. Final acceptance checklist
The POC is accepted only if all answers are yes:

Can a clean supported Linux host install and run the node using the released package?

Does the daemon run unprivileged with enforced local resource limits?

Can peers operate after bootstrap nodes disappear?

Are model artifacts content-addressed, verified, resumable, and replicated?

Can no single proposer admit its own model under the configured quorum?

Can a request be scheduled without a central scheduler?

Do local and community whole-model inference work?

Does the narrow two-or-more-node pipeline work within documented limits?

Are failures bounded and double charging prevented in required scenarios?

Are receipts signed, replay-resistant, auditable, and reconciled without silent conflict resolution?

Is reputation evidence-based and distinct from balance?

Does the self-healing demo restore a replication shortage?

Do required tests and clean-install demonstrations pass?

Are security, privacy, decentralization, performance, and accounting limitations explicit?

Does the repository contain this contract and a truthful milestone status ledger?

If any answer is no, the project is not ready to be described as the completed POC.

## Implementation mandate
Build the system in the defined order. Begin with M0 and the Linux-compatible installer in M1. Do not jump directly to model sharding. Preserve protocol boundaries so storage, scheduling, runtime adapters, verification, accounting, reputation, and future consensus can evolve independently. Prefer demonstrable decentralization over architectural slogans, and record every limitation that remains.
