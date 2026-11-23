# Implementation status

2026-11-07 continuation: concurrent governed service assignments now pass actual
same-host consensus/daemon/GTK integration, the full local baseline, static build
and extracted-package verification. Unsigned public29 is frozen; installed catalog
and external acceptance remain pending. Funded replica coordination now has
finite consent/archive controls and passing source GTK checks; actual replacement
settlement is still under repair. Typed paid-validation scope development has
started without enabling execution or payment.
Unsigned public30 now freezes finite-custody coordination and the read-only
validation scope kernel. Static/focused checks, the full local baseline and extracted-package verification
pass; combined release peer/GTK checks failed on replacement capacity contention.
The failure is retained. Unsigned public31 freezes the bounded pre-start capacity
correction and a local signed-proposal/funded-validation broker route; its focused
checks, strict lint, static build, full baseline and extracted-package checks pass.
Actual same-host replacement/GTK campaign j passes on frozen public31; end-to-end
paid validation remains unfinished. Independent and installed gates remain pending.
See the public ledger for exact artifacts and retained failed runs.

2026-11-06 continuation: owner-approved public volunteer cache repair now has a
separate bounded fresh-admission path, revision-bound management/GTK consent and
actual same-host donor-loss/pause/resume verification with unchanged credits.
It is frozen as unsigned public28; its full local baseline/static/extracted checks pass.
Later ADR 0093 catalog source development is outside that freeze and evidence.
See [public status](PUBLIC_IMPLEMENTATION_STATUS.md) and the retained failed runs.
Funded network-wide persistence and external acceptance remain unfinished.


Last updated: 2026-09-12

Current milestone: M10 accepted. M0–M10 are complete as the controlled Linux POC; the post-POC roadmap is not implemented.
Public/desktop implementation is tracked separately in PUBLIC_IMPLEMENTATION_STATUS.md; POC acceptance remains as recorded below.

## Sequential milestones

### M0 — Repository and contract

- [x] Milestone accepted.
- [x] Deliver repository structure, copied contract, status ledger, decisions log, development guide, license choice, CI skeleton, formatting/linting, and version command.

- [x] Gate: clean build, lint, contract files present, no feature claims.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M1 — Linux installer and daemon skeleton

- [x] Milestone accepted.
- [x] Deliver .deb, service user, directories, systemd service, CLI/daemon IPC, configuration validation, health/status, upgrade/uninstall/purge semantics, and release checksums.

- [x] Gate: all required installer tests pass on the three baseline distributions.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M2 — Identity and secure local state

- [x] Milestone accepted.
- [x] Deliver node identity, key permissions, signed canonical envelopes, replay cache, SQLite migrations, audit journal, and redacted diagnostics.

- [x] Gate: identity survives restart; signature/replay tests pass; no secrets appear in diagnostics.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M3 — Peer network and DHT

- [x] Milestone accepted.
- [x] Deliver encrypted peer connections, bootstrap, DHT discovery, signed expiring capability records, peer inspection/bans, connection controls, and offline-bootstrap continuity.

- [x] Gate: integration discovery test passes; bootstrap shutdown does not stop established network operation.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M4 — Content-addressed model store

- [x] Milestone accepted.
- [x] Deliver manifest schema, chunker, Merkle root, atomic verified store, inventory advertisements, multi-source resumable transfer, quotas, pinning, leases, and safe GC.

- [x] Gate: transfer/resume/corruption tests pass; no corrupt object is advertised.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M5 — Resource agent and local inference

- [x] Milestone accepted.
- [x] Deliver hardware discovery, enforceable policy, runtime supervisor, approved tiny test model, whole-model local inference, streaming gateway, and metrics.

- [x] Gate: local request succeeds within limits; over-limit job is rejected; daemon remains stable after runtime failure.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M6 — Model proposal and validation

- [x] Milestone accepted.
- [x] Deliver proposer eligibility policy, signed proposal publishing, independent validators, validation suite, quorum-based local registry view, rejection and revocation history.

- [x] Gate: valid proposal admits; modified artifact and remote-code model reject; no single proposer can self-approve.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M7 — Decentralized scheduling and community execution

- [x] Milestone accepted.
- [x] Deliver job advertisement, signed offers, selection, reservations, direct execution session, receipts, cancellation, retry limits, and whole-model remote inference.

- [x] Gate: no central scheduler is used; remote streamed response and receipt test pass; provider loss does not double-charge.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M8 — Narrow sharded pipeline and hybrid mode

- [x] Milestone accepted.
- [x] Deliver one validated transformer adapter, deterministic stage partitioning, stage route planning, activation transport, end-to-end sampling ownership, hybrid option, and explicit incompatibility handling.

- [x] Gate: at least two compute peers produce output within documented tolerance; stage loss results in bounded retry/restart or explicit failure.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M9 — Credits, reconciliation, and reputation

- [x] Milestone accepted.
- [x] Deliver non-transferable provisional credit policies, signed receipt journal, convergence protocol, dispute handling, reputation evidence/scoring, and role thresholds.

- [x] Gate: reconciliation and conflict tests pass; score dimensions respond only to relevant evidence; UI labels balance as provisional.
- [x] Section 28 definition of done satisfied, including CI evidence.

### M10 — Replication repair and controlled network POC

- [x] Milestone accepted.
- [x] Deliver health calculation, challenge sampling, replication leases, demand-capped target adjustment, distributed repair backoff, four-node demo, operations runbook, final threat-model review, and release candidate.

- [x] Gate: required demonstration succeeds twice from clean installation; all mandatory tests pass; known limitations are published.
- [x] Section 28 definition of done satisfied, including CI evidence.

## Required unit tests

Only deterministic security or accounting logic requires unit coverage:

- [x] manifest canonicalization and ID stability.
- [x] signature validation and domain separation.
- [x] Merkle/chunk verification.
- [x] replay, nonce, sequence, and expiry rejection.
- [x] resource-limit calculation.
- [x] job state-machine transition rules.
- [x] receipt validation and balance projection.
- [x] reputation evidence deduplication and dimension isolation.
- [x] configuration validation.

## Required integration tests

- [x] two nodes discover each other after bootstrap and retain connectivity after bootstrap shutdown.
- [x] manifest publication, chunk download from multiple providers, interruption, resume, verification, and corrupt-chunk rejection.
- [x] resource reservation cannot exceed local limits and expires correctly.
- [x] whole-model request produces a streamed response and signed receipts.
- [x] two-stage supported-model inference matches a reference tolerance.
- [x] provider disappearance causes bounded failure or reroute without double charge.
- [x] signed receipt reconciliation converges from missing but nonconflicting journals.
- [x] conflicting receipts enter dispute and do not silently alter balance.
- [x] daemon crash/restart preserves identity, store integrity, and journal state.
- [x] local API rejects unauthenticated and oversized requests.

## Required installer tests

Run in clean Ubuntu 22.04, Ubuntu 24.04, and Debian 12 environments:

- [x] fresh install.
- [x] service starts and health check passes.
- [x] non-root daemon ownership/permissions are correct.
- [x] upgrade preserves identity/config/data.
- [x] uninstall preserves data.
- [x] explicit purge removes only documented application paths.
- [x] unsupported OS/architecture exits safely with a useful message.

## Required demonstration

- [x] Section 26.4 four-node demonstration succeeds twice from clean installation.

## Final POC acceptance (contract §33)

- [x] Can a clean supported Linux host install and run the node using the released package?
- [x] Does the daemon run unprivileged with enforced local resource limits?
- [x] Can peers operate after bootstrap nodes disappear?
- [x] Are model artifacts content-addressed, verified, resumable, and replicated?
- [x] Can no single proposer admit its own model under the configured quorum?
- [x] Can a request be scheduled without a central scheduler?
- [x] Do local and community whole-model inference work?
- [x] Does the narrow two-or-more-node pipeline work within documented limits?
- [x] Are failures bounded and double charging prevented in required scenarios?
- [x] Are receipts signed, replay-resistant, auditable, and reconciled without silent conflict resolution?
- [x] Is reputation evidence-based and distinct from balance?
- [x] Does the self-healing demo restore a replication shortage?
- [x] Do required tests and clean-install demonstrations pass?
- [x] Are security, privacy, decentralization, performance, and accounting limitations explicit?
- [x] Does the repository contain this contract and a truthful milestone status ledger?

## M0 evidence and remaining work

- Repository was empty; no pre-existing source, license, or Git history.
- Contract copied from the user-supplied text, with Markdown headings added.
- Apache-2.0 selected as implementation default on the owner's instruction to proceed; LICENSE and Cargo metadata committed in 5e5d79e.
- M0 source, agent rules, initial threat model, development guide, check scripts, and GitHub Actions skeleton created.
- Shell syntax checks pass for both check scripts.
- Local clean compilation, formatting, Clippy, and both version commands pass; see [M0 local evidence](evidence/M0-local-checks.md).
- The complete `./scripts/check-container.sh` run exited 0. This is not CI acceptance.
- CI: checked-in workflow passed through act 0.2.80 on source commit 5e5d79e; all job steps succeeded. Evidence: [M0 act log](evidence/M0-act.log).

## Next exact task

No incomplete POC milestone remains. Install the accepted local build using INSTALL.md. Public permissionless beta, global credit finality, additional model families and CUDA validation remain separately scoped roadmap work.

## M1 acceptance evidence

Source commit: 5a05162. act 0.2.89 executed both checked-in workflows successfully (exit 0). [Installer matrix log](evidence/M1-installer-act.log) contains INSTALLER_GATE_PASS for Ubuntu 22.04, Ubuntu 24.04, and Debian 12, each in a clean systemd VM. [Foundation log](evidence/M1-foundation-act.log) records a clean build, required config test, formatting and Clippy success. Packages, signatures, SBOM, notices and metadata are in dist/.

The M1 upgrade fixture proves opaque state/config/cache preservation; actual cryptographic identity is introduced in M2 and its preservation will be verified there. Signatures use a disposable test key and are not a public release authority. No P2P/inference/accounting claims are made.

## M2 acceptance evidence

Source commit: beb0fce. [Actual CI workflow log](evidence/M2-act.log), act 0.2.89, exit 0. Required config, signature/domain/canonical encoding, expiry, append-only journal and persistent replay tests passed. The unprivileged actual-daemon scenario reached IDENTITY_RESTART_DIAGNOSTICS_GATE_PASS after SIGKILL/restart, verifying key stability, SQLite state and redaction. Malformed permission state fails closed. M1 artifacts in dist remain M1; M2 source has not yet been packaged as a new release.

## M3 acceptance evidence

Source: 3368ff6; installer extension: e6a55ef. [Source CI](evidence/M3-act.log) passed through act 0.2.89, including TCP and QUIC bootstrap-removal, fresh signed records, persistent bans and reconnect scenarios. [Installer CI](evidence/M3-installer-act.log) passed on clean Ubuntu 22.04, Ubuntu 24.04 and Debian 12 systemd VMs using signed 0.1.0~m3 packages. Actual identity, configuration and data survive upgrade; TCP/QUIC listeners work under service hardening. Signatures use the documented disposable test key, not a public release authority. Public networking and model execution remain disabled.

## M4 acceptance evidence

Source 9a2c0db. [Final source CI](evidence/M4-act.log) passed all required integrity tests, prior identity/TCP/QUIC gates, and STORE_MULTISOURCE_RESUME_CORRUPTION_GATE_PASS through act 0.2.89. The live scenario checks exact bytes, two providers, durable partial resume after daemon SIGKILL, corrupt source fallback, signed paged inventory, DHT model-root pointers and pin/GC behavior. A focused regression covers crash recovery between final fsync and publication; another bounds inventory verification bytes per page. [Installer CI](evidence/M4-installer-act.log) passed all three baseline systemd VMs. M4 static packages, checksums, disposable test signatures, SBOM and clean-source build metadata are in dist. No model execution or admission is claimed.

## M5 acceptance evidence

Source cdb2d59. [Source CI](evidence/M5-act.log) passed resource/security units, build/lint, identity, TCP/QUIC and multi-source storage recovery gates through act 0.2.89. [Installer and runtime CI](evidence/M5-installer-act.log) passed the three baseline package lifecycle VMs and LOCAL_RUNTIME_LIMITS_STREAMING_ISOLATION_GATE_PASS in a clean Ubuntu 24.04 systemd VM. Actual generated GPT-2 inference matches its reference text; streaming, auth/size/resource rejection, sandbox identity isolation, worker kill recovery, pause/resume and metrics pass. Packages record clean source cdb2d59 and use disposable test signatures. The CPU profile is verified; optional CUDA execution is unverified and fractional hard VRAM limits are unsupported. Local model authorization is not network admission. No M6–M10 completion is claimed.

## M6 acceptance evidence

Source 208e929. [Source CI](evidence/M6-act.log) passed registry signature/role/quorum, nonce, equivocation, append-only persistence and all earlier source gates. [Installer/runtime CI](evidence/M6-installer-act.log) passed the three baseline distributions and isolated owner-local inference. [Four-host CI](evidence/M6-network-act.log) reached FOUR_HOST_MODEL_ADMISSION_REJECTION_REVOCATION_GATE_PASS on four independently installed Ubuntu 24.04 systemd VMs. Two independent actual-runtime approvals admit the model; the proposer cannot self-validate; inference continues after the proposer stops; corrupted artifacts produce signed rejection; vote revocation and restart preserve history; remote-code import rejects. The controlled policy and explicit synchronization limits are documented in MODEL_ADMISSION.md. Signed M6 packages record clean source 208e929. M7–M10 are not implemented.

## M7 work in progress

Direct signed offer/reservation protocols, live remote token polling, completed-work receipts, requester acknowledgment, durable job transitions, cancellation, model leases and bounded retry/quarantine are implemented. Unit/lint checks pass; final source and independent-VM remote execution gates remain pending. The four-host scenario now tests a requester with no local runtime or weights, inadequate budget rejection, provider capacity exclusion, provider loss, cancellation and absence of extra acknowledged charges. M8 has not started.

## M7 acceptance evidence

Source b322354. [Source CI](evidence/M7-act.log), [installer/runtime CI](evidence/M7-installer-act.log), and [four-host CI](evidence/M7-network-act.log) passed through act. All three supported distributions pass package lifecycle tests. The four independent Linux hosts demonstrate actual remote inference with requester weights removed and runtime stopped, mutually signed completed-work receipts, inadequate budget rejection, capacity exclusion, provider loss, cancellation and no extra acknowledged charges. M6 admission/rejection/revocation gates also pass. Packages use disposable test signatures. Signed completion is not proof of correct computation; balances and reconciliation remain M9 work.

## M8 work in progress

A fixed two-stage adapter, stage-only artifact selection/materialization, signed stage calls, bounded activation encoding, requester routing and hybrid mode are implemented. Initial compile/lint/unit checks pass. The independent Linux stage-output, hybrid and failure gates remain pending; M9 has not started.

M8 first independent-VM run: prior M6/M7 gates passed, both validators approved the split model, and the first pipeline token matched, but the two-token parent did not complete under the 60-second owner deadline. M8 remains unaccepted. The controlled rerun uses an explicit 180-second owner budget and clearer deadline errors.

## M8 acceptance evidence

Execution source 49d4e5a; package upgrade hook/test 4998675. [Source CI](evidence/M8-act.log), [four-host CI](evidence/M8-network-act.log) and [installer/runtime CI](evidence/M8-installer-act.log) passed through act. The four-host test checks each stage provider lacks the other stage's chunks, then obtains exactly `world world` through actual separate workers (35.59 seconds in the successful run), checks four acknowledged stage receipts, verifies local-stage/remote-stage hybrid output, and verifies bounded stage-loss failure. Earlier M6/M7 network gates remain passing. All baseline distributions pass lifecycle tests; an active broker is replaced on upgrade and actual inference succeeds afterward. The successful controlled policy uses a 180-second owner deadline; cold startup latency varies and the earlier 60-second run failed after one correct token. This is a narrow CPU adapter, not arbitrary-model sharding or an interactive performance claim. No M9 work is accepted yet.

## M9 work in progress

Provisional signed evidence projection, local/parent budget holds, policy-bound pricing-2 receipts, approved validation rewards, direct peer reconciliation/export/import, nonce/sequence conflict retention, reputation dimensions/decay and configurable thresholds are implemented. Focused accounting and reputation tests and lint have passed; the funded four-host scenario, adversarial signed-conflict scenario and final CI/release gates remain pending. M10 has not started.

M9 first four-host run passed funded contribution, remote execution, pipeline/hybrid and provider-loss gates, but final reconciliation immediately after restart failed with `peer_transfer_failed`. Acceptance remains pending. Credit RPCs now retry only transient transport failures with a 30-second bound; invalid evidence still fails immediately.

M9 second run reproduced reconciliation failure. Root cause: an empty remote ledger encoded an all-default, zero-byte response, which the bounded transfer codec correctly rejected. Credit pages now carry explicit version 1 even when empty; a focused regression covers the empty-ledger wire response. The earlier reconnect diagnosis was incomplete.

## M9 acceptance evidence

Source 66e3932. [Source CI](evidence/M9-act.log), [installer/runtime CI](evidence/M9-installer-act.log), and [four-host CI](evidence/M9-network-act.log) passed. Empty-ledger reconciliation passes over TCP and QUIC. Four independent Linux hosts earn credits through validation and actual inference, spend them on whole/pipeline/hybrid inference, retain six remaining units, converge after restart, and isolate reputation dimensions. Deliberately colluding signed receipts remain present as a dispute and freeze spending on all four nodes. All package lifecycle and active-runtime upgrade gates pass. The earlier empty-response failure and its diagnosis are recorded above. Credits remain provisional and configured-validator trust is explicit. M10 starts next.

## M10 work in progress

Autonomous replica health, bounded verified repair, leases, demand-capped targets, sampled signed custody evidence, provisional storage rewards and persistence reputation are implemented. Focused checks and final CI are in progress. Two clean-install four-host demonstrations and final release acceptance remain pending.

M10 first network attempt stopped during pinned runtime installation at the 360-second harness limit while builds/audits ran concurrently; it did not reach replication assertions. The separate installer/runtime gate passed. The next run will avoid competing builds. Python dependency review updated setuptools and added a strict architecture-config allowlist; retained Transformers advisory reachability is under review.

M10 hardened source CI passed at 8882b5a ([log](evidence/M10-act.log)); the subsequent dc7f434 change strengthens only the final VM repair scenario. Dependency review is complete with retained findings and restricted-path analysis in SECURITY_REVIEW.md. Final VM acceptance remains pending.

M10 second full-network attempt also reached the 360-second runtime setup limit, without competing builds. The initial contention explanation was insufficient. An isolated clean-VM installer/runtime/upgrade run then passed in 2m49s. The runtime installer now skips eager compilation of unused Python modules, and timeout errors print bounded captured output. Package candidate d479441 retains all inference, signature and hash checks; its full network and installer matrix are pending.

M10 first complete demonstration passed on package source d479441 ([log](evidence/M10-network-1-act.log)), in 10m41s. Real pipeline output matched in 57.21s; hybrid, provider loss, admission, funded reconciliation, a proven replica shortage with replacement downloads, independent custody evidence, storage rewards and signed conflict freezing all passed. Skipping eager bytecode compilation brought four-host runtime setup within its unchanged limit. One additional clean demonstration and the final installer matrix remain required.

M10 second complete demonstration passed on the same d479441 package ([log](evidence/M10-network-2-act.log)), in 17m00s. The real pipeline matched in 55.48s. Every preceding and M10 recovery/storage/dispute gate passed again on fresh VMs and identities. Both required clean demonstrations are now complete; the final package lifecycle/runtime matrix remains pending.

## M10 final acceptance — 2026-09-12

Accepted package source: d479441. Rust/runtime source checks passed at 8882b5a; later changes strengthened the repair scenario and skipped unused bytecode compilation during installation. The final [installer/runtime matrix](evidence/M10-installer-act.log) passed fresh install, upgrade, ownership, uninstall and explicit purge on Ubuntu 22.04, Ubuntu 24.04 and Debian 12, plus actual isolated CPU inference and active-broker upgrade inference. [First clean network demonstration](evidence/M10-network-1-act.log) and [second clean network demonstration](evidence/M10-network-2-act.log) both passed all inference, model-admission, credit, reputation, deliberate replica-loss repair, signed custody/storage and conflict assertions. The final source hygiene check passed. All section 33 answers are yes within the documented controlled POC boundaries.

Release artifacts in dist include the amd64 package, SHA-256 checksums, local development signatures, Rust and runtime SBOMs, notices, build provenance and the bundled documentation/contract. The development key is not a public release authority. No service or kernel driver was installed on the development host.

Limitations remain explicit: private allowlisted membership and configured validator trust; fixed tiny GPT-2 reference adapter; provisional non-monetary accounting; sampled custody evidence rather than trustless proofs; unverified physical diversity and CUDA; no confidential inference guarantee; retained dependency findings detailed in SECURITY_REVIEW.md. These are POC boundaries, not production claims.

### Paid validation service integration after public31 — 2026-11-07

Current source connects version-5 signed quotes and explicit approval to typed
peer dispatch, one-use isolated CPU execution, durable transcript/result
publication, independently executed review/adjudication and requester settlement
history. Matching completed negative verdicts can be paid; no admission vote is
created. Completion recovery uses preserved evidence and never repeats work.
CLI/authenticated desktop bridge and GTK funding, price and separate owner-consent
controls are wired. Catalog entries distinguish validation from inference.

Four focused protocol tests pass, including a maximum-size proposal quote,
cross-service rejection and independent runtime job/timing normalization. The
application/broker test passes exact proposal authority, one-use admission,
missing-admission result rejection, wrong scope/nonce/key rejection and durable
idempotence/conflict prevention. These use explicitly synthetic signed header
and transcript fixtures, not executed ML. The owner consent/pricing check passes
with no implicit sharing/resources/voting authority. Its initial invalid profile
fixture failure is retained. Python source compilation passes. Full baseline,
actual GTK price review, optimized build, new candidate freeze and actual installed
paid validation remain pending at this entry. The VM harness now has an explicit
validation mode which omits prior admission votes and checks that payment leaves
model admission pending. No new public gate is accepted.

Public31 remains the latest frozen candidate and excludes this integration.
Paid pipeline, complete public account totals, private paid-history retention and
the other separately tracked installed/operational gates remain unfinished.
External peer operations, signing, independent review and deployment acceptance
remain pending and do not block subsequent source development.

Paid-validation check update: the real local GTK flow passes price review,
default-Cancel with unchanged configuration, confirmed save/restart and disabling
prices while preserving identity, resource allocation, inference prices and
validation consent. Protocol, signer, permission and GTK logs, including corrected
initial failures, are indexed in
[the source evidence manifest](public/evidence/completion-20261107-validation-service-evidence.json).
The full baseline and optimized build are still running; no installed paid
validation or external acceptance is claimed.

### Frozen public32 candidate — 2026-11-07

The full local `scripts/check.sh` baseline passed (workspace build/tests/strict
lint, controlled decisions, versions and real daemon smoke checks). Offline musl
binaries/examples, package creation and extracted-package operator checks passed.
[Evidence](public/evidence/completion-20261107-public32-verification.json) and
[exact freeze](public/evidence/completion-20261107-public32-freeze.json) identify
`dainet_0.2.0~public32+source20261107_amd64.deb`, SHA-256
`cca8a71f3c29958222bdf20bf19f4bfb998c44f3c3045bca1f5e8e1685438123`.
Source tree `98cee294f22a948d045a731071999bc8da356738e7c068a8c60ab5e7634f6e5d`
contains 1,351 files. This is an unsigned source-review candidate, not installed
or production acceptance. Actual paid model validation remains unrun; peer gates
remain pending. The package includes the service/CLI/GTK validation integration.

ADR 0096 source work now begins on explicit application-v10/profile-v9 committed
lifetime account totals and is excluded from public32. It will keep reservation
rules 8 and legacy roots/journals intact. Source completion remains open for the
paid pipeline, private paid-history retention and separately recorded work.

### Committed lifetime account totals — source integration, 2026-11-07

ADR 0096 now integrates explicit application 10/profile 9/bootstrap schema 8
with existing reservation rules 8. Account proofs carry exact allocation, received,
spent, refunded and reserved totals. Fresh verified management reports and GTK
display use exact decimal strings. Legacy profiles expose no inferred lifetime
values; older application roots remain unchanged. Economically used zero-balance
accounts retain their counters within the existing 4,096-account limit.
[Semantics and limits](public/ACCOUNT_TOTALS.md).

Focused payout/refund, full-budget spending, replay, history retirement, checkpoint,
proof/root/height and counter precision checks pass. The first actual local peer
run reached funding but hit the provider dispatch deadline: the new application
version was missing from the funded-control routing range. Source now includes
version 10 under the existing drain rules. The focused start/replay/result after
policy retirement check passes. Its initial test-helper assertion failure is
retained separately. [Exact local evidence](public/evidence/completion-20261107-account-totals-evidence.json).
The optimized peer/GTK rerun, full baseline and next freeze remain in progress.
Public32 excludes these changes; no installed or external gate is accepted.

### Public33 totals candidate and actual peer/GTK check — 2026-11-07

The corrected optimized four-validator/12-daemon loopback campaign passes real
70,001-byte transfer, exact finalized fee accounting, default-Cancel/unchanged
balance, confirmed GTK payment/result/history and payer restart. It charged 6
(provider 2 plus four reviewer processes at 1 each), refunded 4,
and preserved committed lifetime spending/refunds/reserves. All ten participating
account reports satisfy conservation; absent unused accounts report authenticated
zero totals. This is same-host generated-content/synthetic-registry evidence, not
ML, independent operators or installed/public acceptance. The preceding corrected
binary run also settled but failed a harness assumption of three paid reviewers;
fees now derive from the actual certificate and signed price lines. Failures and
the passing result are retained in the account-totals evidence manifest.

Unsigned `dainet_0.2.0~public33+source20261107_amd64.deb` is frozen with SHA-256
`da4e683dd6a9d7e60a59cf100696abde1fbad2e5c5bbba89ac451fc86363376a`.
Its [freeze](public/evidence/completion-20261107-public33-freeze.json) identifies
1,368 source files, tree
`8074005f8499e953519a12689f81ff3b3134bd2ff021d45584a35ffe0abf8b72`.
Offline static build and extracted-package checks pass. Packaging first required
regeneration of locked dependency notices after the additive serde dependency.
The full corrected baseline is still running. The later fee-audit harness
correction is not in public33's source archive; its successful campaign uses
public33 binary hashes. Paid pipeline, private financial-history retention and
separately recorded installed/operational gates remain open.

Public33 verification update: the complete corrected `scripts/check.sh` baseline
passes, including all workspace tests, strict lint, controlled decisions, versions,
identity, TCP/QUIC discovery, store, runtime configuration and authenticated
management smoke checks. [Verification manifest](public/evidence/completion-20261107-public33-verification.json).
ADR 0097 now begins a separate read-only paid-pipeline scope/transcript kernel
after this freeze; it is not included in public33 and enables no public worker.
External peer operations, signing, independent assessment and launch acceptance
remain pending and do not block further source development.

### Paid pipeline typed scope/transcript/quote kernel — after public33

ADR 0097 source now binds a finite parent (exact profile, genesis, assignment,
model, adapter, prompt, nonce, two distinct providers, token cap, expiry and debit
ceilings) and each stage's prefix, activation and predecessor commitment. Local
hybrid stage one cannot be paid. Route participants cannot review or adjudicate
their parent's work. Canonical transcripts require exactly one bounded stage
output and completion, reject nonfinite/malformed activation and wrong token
ranges, and normalize local job IDs/timing for independent recomputation.

Purpose-7 broker envelopes and evidence version 6 are structural parsers only.
Version-6 signed quote specifications bind the exact parent/stage and one unit;
their size limit is 20 KiB, while old versions retain 2 KiB and validation version
5 retains 4 KiB. The complete quote plan stays bounded at 24 KiB. Current daemon
quote/execution routes still reject this service. Broker proof preparation,
actual one-use execution/signing, durable finite parent coordination, peer
settlement and CLI/desktop integration remain unfinished. The fixed adapter is
not SmolLM splitting or arbitrary-model support; synthetic fixtures demonstrate
no trained-model quality. Existing model/runtime identities remain unchanged.

Two scope/accounting tests, two protocol tests and all six service quote tests
pass locally, including a maximum-size prompt/activation specification. Initial
module-order and optional-field compilation errors are retained and corrected.
[Evidence](public/evidence/completion-20261107-pipeline-evidence.json). Strict
workspace lint is running. This increment is excluded from public33.

### Paid pipeline source integration after public33 — 2026-11-07

ADR 0097 now connects purpose-7 local broker checks, typed original-funded
provider start/result signing, version-6 quotes/evidence, operation-72/kind-26
peer dispatch, independently executed review/adjudication and durable completion
recovery. Schema 8 preserves quote/dispatch history and permits explicitly bounded
stage payloads. The finite requester parent atomically consumes each full stage
ceiling, advances only from accepted finalized predecessor evidence and retains
charge/refund summaries after ordinary request archival. Hybrid local stages
never receive payment and cannot silently rerun after interruption. Separate
pricing, authenticated CLI/desktop bridge and default-Cancel GTK approval/history/
stop controls are wired. [Behavior and limits](public/PAID_PIPELINE.md).

All 23 scheduler tests pass, including concurrency, rollback, restart, stop, forged
outcome rejection and migration preservation. The first combined run passed all
25 then-current protocol tests but failed two older migration fixtures; replayed
schema creation and the expected version were corrected, and all scheduler tests
then passed. All 16 daemon admission regressions pass, including typed pipeline
start/result signing, application acceptance, durable idempotence and nonce/key/
parent rejection. These use synthetic signed headers and declaration-only models,
not executed ML. Strict workspace lint passed at the first integrated revision.
The real private-node GTK pipeline-price review/Cancel/save/restart/disable test
passes and preserves identity/resources/other permissions. Later protocol routing
and complete successor-chain tests are included in the running full baseline.
The evidence decoder now reads only a version discriminator before selecting a
service decoder; inference wire types cannot reject opaque pipeline evidence.

The installed paid-pipeline/hybrid/GTK harness is prepared but not run. No verified
stopped private VM base has been supplied, and current disk capacity is inadequate
for a new multi-VM campaign. Existing installed services/VM trust state are
preserved. The new optimized build, package freeze and extracted verification
remain pending. Public33 is still the latest frozen candidate. Private financial
history retention and separately recorded installed/operational gates remain
open. Peers own the external launch evidence; those gates remain pending and do
not block further source development.

Pipeline candidate check update: the first complete baseline stopped at a custody
test's old scheduler-schema assertion (expected 7, observed 8). The assertion
was corrected; the full rerun is in progress. The offline locked musl workspace
binary/example build passes. Actual GTK pipeline pricing and all 16 admission
regressions pass as recorded above. This is candidate evidence only; the new
installed paid pipeline campaign remains unrun.

2026-11-07 source continuation after public34: scheduler schema 9 now retires
expired terminal pipeline consent into owner-signed bounded audit history while
preserving the shared replay clock. Focused scheduler (24 tests), custody
migration, full reduced-debug `scripts/check.sh`, strict workspace lint, formatting,
workspace credential hygiene, offline static build and exact extracted Public35
package checks pass. Unsigned Public35 is frozen at package SHA-256
`36be2765f91e60504f5c15f32e61f730967625eeb998e7013533ee8798ee8889`. Private
provisional credit-history retention and external P07–P18 evidence remain open.

Public requester cancellation continuation after Public36: ADR 0099 records the
existing finalized-close requirement and one focused requester projection test
for no-early-refund and exact deadline outcome. The focused test, full reduced-
debug `scripts/check.sh`, strict workspace clippy, offline locked static musl
build, formatting/diff checks, source credential pattern scan, and extracted
Public37 workflow pass. Public37 is frozen unsigned; its exact package and source
hashes are recorded in `dist/dainet-public37-final-verification.json`. The
installed cancellation/adjudication/assignment-rotation lifecycle and private
provisional credit-history retention remain open.

2026-11-08 Public37 installed package matrix: the exact frozen Public37 package
(`45d5c092d21cb91e0182cdcd5de4da3925726764f83ae20ee20f5aacf7d0d974`) passes
the clean systemd installer, unprivileged GTK, desktop authorization, upgrade,
state preservation, restart, uninstall and confirmed purge lifecycle on Ubuntu
22.04, Ubuntu 24.04 and Debian 12. The same package passes the Ubuntu 24.04
trained CPU runtime/model/GTK inference, cancellation, recovery and resource-limit
campaign. Packages use the repository's disposable
development test-signing key; this is not production release signing. Exact logs
and their hashes are in `dist/dainet-public37-final-verification.json`. Public
cancellation/refund/adjudication and paid-pipeline campaigns, private provisional
credit-history retention, and external P07–P18 gates remain pending.

Public37 verified desktop update on Ubuntu 24.04: the installed update service
rejected a downloaded untrusted key, refused stale/altered plans and generic
privileged-helper requests, required the separate update authorization, completed
after helper disconnection, and rejected replay/downgrade of the signed package.
The VM used a disposable test-signing key and a scoped test Polkit rule; no
human password-dialog or production release-key evidence is implied. Log:
`docs/public/evidence/completion-20261108-public37-verified-update-noble.log`.
The same scenario now also passes on Ubuntu 22.04 and Debian 12, completing
verified-update coverage on the supported installer matrix; per-OS logs and
hashes are recorded in the Public37 final verification manifest.

Public37 paid-pipeline attempt (2026-11-08) did not execute: the selected
stopped VM campaign directory contains public-profile guests, and the harness
requires private-only source fixtures before adding a fresh profile. It rejected
the base configuration before package upgrade or trust-state changes. The failed
attempt result and VM service logs are preserved in
`.build/completion-20261108-public37-paid-pipeline-hybrid-retry/`; no paid
pipeline execution is claimed. The earlier controller launch also stopped before
guest startup because its container lacked the Docker CLI.

## 2026-11-22 — Windows and macOS host packages

The Public40 desktop preview now has a Windows x64 installer and a Mac app
with Intel and Apple silicon launchers. They use the signed Linux client in a
QEMU guest. The [platform guide](public/HOST_DESKTOP.md) records build, installation
and state preservation. See [the public ledger](PUBLIC_IMPLEMENTATION_STATUS.md#windows-and-macos-host-packages--2026-11-22)
for exact package evidence and outstanding host checks.
