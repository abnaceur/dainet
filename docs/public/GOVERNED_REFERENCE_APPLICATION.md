# Governed reference reservation application

Status: experimental application integration, not public settlement/finality.
Implementation: `crates/public-application/src/reference.rs` and governance schema v2.

Governance may approve or retire an immutable work-policy specification with a
signed proposal, review interval, strictly greater than two-thirds approval and
activation delay. IDs and roots are 32-byte nonzero commitments; revisions are
consecutive. Retirement retains the prior specification. A duplicate/stale revision
cannot overwrite the first activated decision. A single key cannot enable policy.
Membership changes invalidate pending old-committee proposals as before.

The reference application's genesis binds network, governance, finite allocations
and the complete assignment. It rewrites component signing contexts from that
whole genesis, preventing votes/funding reuse under different economics. Its
commitment uses a separate domain and explicit reservation-only rules marker.
The legacy combined application accepts governance v1 only and cannot accidentally
enable these actions. No installed database or model identity is migrated.

Kind 1 transactions carry governance commands; kind 2 carry signed funding.
Each block applies governance activation first, then admits funding only if the
current policy is enabled and its approved specification equals the exact assignment
ID. A payer cannot select a different reviewer set. Retirement in the activation
block rejects new funding regardless of transaction order. Earlier reservations
keep their terms and unused funds return at the existing final deadline.

`GovernedReferenceJournal` persists exact blocks and combined roots in a separate
SQLite namespace using the existing bounded replay engine. Reopening reconstructs
approval/retirement and reservations together. The fixture proves real SQLite
replay, three-of-four approval, preapproval rejection, activation, retirement-block
rejection and preservation/refund of the prior finite reservation.

Validation: 14 governance tests, eight existing application tests, four reservation
journal/integration tests, Clippy and affected consensus/finality/reference builds.
Evidence: [governed reference integration](evidence/P02-governed-reference-integration.log).

Limitations and next dependencies:
- Caller-supplied ordered blocks are not finality certificates. Connect the new
  application to the real consensus adapter and independently authenticated proofs.
- This genesis fixes one assignment. Multiple policies/runtime catalogs and dynamic
  assignment selection require bounded governed integration, not arbitrary lists.
- Implement role starts, provider result binding, accept/reject certificates,
  challenge/adjudication and earned fees under an explicit next rules version.
- Retirement stops new work; emergency compromise handling for in-flight work is
  a separate unresolved rule, not an administrator override.
- The GUI/daemon expose no new public capability. Real operators, Internet tests,
  the required observation period and independent security/release review remain open.

## Explicit ABCI integration

`dainet-consensus-adapter --reference GENESIS.pb JOURNAL.sqlite ABCI.socket` now
selects the governed-reference backend. The engine InitChain JSON must contain
only `reference_genesis` for this mode; using legacy `application_genesis` rejects.
Chain identity includes the complete reference genesis. Existing initial-validator,
consensus-bound, proposal and staged-commit protections apply.

The adapter test activates a three-of-four approved work policy through actual
ABCI request handling, checks that FinalizeBlock leaves durable state untouched,
commits it, reopens the SQLite journal, and verifies the same policy/root. It also
checks rejection of mismatched genesis mode and legacy account proof queries.
Five adapter tests and Clippy pass; [evidence](evidence/P02-reference-abci-check.log).

This test does not run the CometBFT processes or prove quorum-backed finality.
Next: a controlled live-engine scenario for this new mode, then explicit reference
state proofs and light-client authentication. Existing proof endpoints deliberately
reject this backend. No runtime starts or earned payments are enabled.

## Live engine evidence

The new mode now passes `python3 tests/reference-engine.py` with the checksum-pinned
CometBFT 0.38.25 binary, four actual loopback validators and separate ABCI processes.
The scenario checks preapproval rejection, three-of-four policy voting/activation,
halted height with two validators stopped, restored quorum, finite reservation
replication, replay and overspend rejection, validator/application restart, matching
committed header app hashes, and the original full refund at its ordered deadline.
The funded descriptors are synthetic test commitments: no model executes, no paid
verification is claimed, and no earned credits are issued.

Recorded run: halt at height 29; funding at 31; matching header app hashes at 32;
refund deadline 60. The payer starts/ends with 20 units and reserves 18. Evidence:
[live result](evidence/P02-reference-live-engine-result.json) and
[run output](evidence/P02-reference-live-engine.log). The result includes the pinned
engine hash, source base commit and exact driver/harness hashes. Disposable node
keys/journals are removed, not exported. The initial harness failure on CometBFT's
HTTP cached-replay rejection is preserved separately; the harness now accepts only
that exact error as a replay rejection and fails other HTTP/RPC errors.

This is four processes under one operator, not four independent operators or a
residential-network partition. Client-side reference finality proofs are still
absent. The focused scenario is added to the existing finality workflow; this run
was a direct developer-container invocation, not a fresh full workflow run.

## Version 2 reference inclusion proofs

Reference application genesis version 2 adds a bounded Merkle index to the state
commitment. Version 1 retains its original encoding/root semantics and rejects
proof requests. Underlying reservation rules remain version 1, without starts or
payments. No persisted genesis is upgraded automatically.

The index covers accounts (kind 1), reservations (2), the active assignment's
policy record when present (3), and the fixed assignment (4). SHA-256 tree paths
reuse the existing bounded tree algorithm; the enclosing reference commitment
binds exact genesis, state height, reservation rules, proof format, index root and
leaf count. Limits: 5,122 leaves, 13 sibling hashes, 24 KiB leaf and 26 KiB proof.
Canonical encoding is required throughout. Missing objects fail; absence proofs
are not implied. Verification returns typed data, not a runtime permission.

The local adapter serves current committed state only through:
- `/dainet/reference/account/v1`
- `/dainet/reference/reservation/v1`
- `/dainet/reference/policy/v1`
- `/dainet/reference/assignment/v1`

Requests require `prove=true`, a 32-byte object key and either height zero (current)
or the actual current committed height. Version-1 reference and legacy combined
proof queries cannot be confused with version-2 reference state.

Evidence: [application/settlement checks](evidence/P02-reference-proof-check.log)
and [adapter checks](evidence/P02-reference-proof-adapter-check.log). Checks include
all four object types, retirement state, replay, mutated paths, wrong genesis,
height/root/key, oversize, missing objects, legacy rejection and committed query
verification. Clippy passes. These use known application roots in controlled tests;
no new live header/client authentication has been demonstrated yet. Next connect
the durable light client to these proofs and test against real reference-v2 engine
headers. Never trust a proof's embedded root or an unauthenticated RPC response.

## Durable client snapshot verification

`DurableVerifier::reference_snapshot` now verifies a read-only view of the payer,
reservation, assignment and policy against the complete application root obtained
from its own verified header. The caller selects the expected full application
genesis, payer, intent, policy and a 1–30 second freshness ceiling. The client checks
the genesis-derived chain identity and authenticates all four objects at the same
state height. Funding, assignment and policy commitments must agree.

The read runs the existing durable stale-head/conflict checks, then records its
clock floor transactionally. Invalid proofs do not advance that floor. A stale
reader after another client advances, old-state proofs, clock rollback (including
reopening), a future/expired header and a foreign context reject. No database schema
or existing pin is replaced. The typed result is an observation, not a start token,
claim certificate or spending authorization; expired/retired work can still be
observed without being executable.

Seventeen finality checks and Clippy pass. The new scenario uses actual application
transitions/proofs, SQLite and **signed synthetic headers**, including successor
advancement. These are not live reference-v2 or independent-witness evidence.
[Evidence](evidence/P02-reference-durable-client-check.log). Next: exercise this API
with the reference-v2 live-engine fixture and independently obtained header inputs,
then implement the ordered one-shot role starts and reviewed payment/dispute rules.

## Live durable-client verification

`tests/reference-engine.py --client-proofs` now runs reference application v2 and
captures all four proofs at one committed height. It obtains the checkpoint and
successor signed headers/validator sets from two separate local engine nodes,
then runs `verify-reference-fixture` through the actual durable client API. The
fixture pin is an explicit local-test trust input, not a public trust-bootstrap
mechanism. The two local sources do not establish independent witness ownership.

Recorded pass: reference state height 34 is authenticated by header 35. The
snapshot shows 18 reserved, 2 available and enabled policy; stale-time use rejects.
Reopening the client journal reproduces the same authenticated snapshot. The
surrounding four-engine quorum-loss, replay, overspend, restart and deadline-refund
scenario also passes. Evidence: [run](evidence/P02-reference-live-client.log),
[result](evidence/P02-reference-live-client-result.json),
[public headers/proofs](evidence/P02-reference-live-client-headers.json), and
[verifier source hash](evidence/P02-reference-live-client-verifier.sha256).
The existing finality workflow now invokes this scenario with `--client-proofs`.
This evidence was a direct developer-container run, not a complete rerun of the
other unchanged workflow scenarios.

No model was executed and no earned payment was made. Next implement versioned
ordered role starts, provider result binding, verifier decisions, dispute and
payment transitions, then consume one-shot authorizations in the actual runtime.
Do not reinterpret an authenticated observation as an execution grant.

## Ordered reference role controls integrated

Reservation rules v2 and governed reference application v3 now order signed provider
starts, result commitments, reviewer starts and payer cancellation. Result publication
requires the matching provider start nonce; reviewers wait for a committed result.
A conflicting provider result is retained separately and blocks new reviewer starts.
Cancellation stops new starts, preserving a started provider's original result deadline.
No control mints credits or pays a claim; unsettled funds still refund at final expiry.

Ordinary policy retirement blocks new funding, while existing funded controls drain
under their original deadlines. A mixed retirement-block test checks routing/results,
replay, cancellation and restart persistence. Old application versions retain their
rules, and old proof clients reject v3's explicit rules-2 commitment.

Affected settlement, application, finality and adapter tests pass. Initial Clippy
reported a range-pattern style issue; the correction passes affected Clippy.
[Evidence](evidence/P02-reference-controls-check.log). These are controlled tests;
new-rules live-header client support, runtime grants, paid verified decisions and
disputes remain next. No installed application state or public gate changed.
