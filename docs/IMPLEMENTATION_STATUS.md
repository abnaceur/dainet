# Implementation status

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
