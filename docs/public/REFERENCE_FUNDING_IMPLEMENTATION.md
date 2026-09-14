# Atomic reference funding boundary

Status: isolated experimental implementation, not a public settlement service.
Source: `crates/settlement/src/reference_funding.rs` and its `reservations` module.
The existing settlement/public application rules and installed package are unchanged.

`SignedFunding` uses canonical Protobuf and a separate Ed25519 signing domain.
The payer approves the exact network, reservation genesis, assignment snapshot,
sequence, intent, reference-job commitment, provider, role lines and deadlines.
Assignment IDs include model/runtime/suite, policy epoch, both complete committees
and their timing constraints. A parser rejects unknown/noncanonical fields,
unsupported versions, oversized frames, invalid keys/signatures, overlapping or
unassigned roles, duplicate work IDs, job/policy mismatches and arithmetic overflow.

Each line uses cumulative integer pricing from CREDIT_POLICY.md. Compute has a
bounded work count; review/adjudication each purchase one decision, not claimed
power usage or self-reported repeated work. The checked sum of all line caps must
fit the payer ceiling. Committee selection is supplied separately, not trusted
from the payer envelope. The new [governed reference application](GOVERNED_REFERENCE_APPLICATION.md)
checks its exact assignment against quorum-approved policy before funding. Public
finality proof authentication remains an integration requirement.

`ReservationBook` binds initial finite allocations and assignment in its genesis.
It consumes ordered, consecutively numbered blocks, reserving every role atomically
from the payer's balance with an exact next sequence. Payees may have no existing
account; new accounts contain zero credits. Invalid transactions cannot leave
partial accounts, work tombstones, sequence changes or debits. Canonical malformed
blocks change nothing. Limits: 64 transactions/block, 16 KiB/funding envelope,
4,096 accounts and 1,024 retained reservations. Exhaustion rejects new work;
there is no unsafe replay-history pruning.

A reservation expires only on ordered advancement to its final deadline. This
rules version has no runtime starts or earned claims, so expiry returns its entire
unspent amount. It retains intent and work tombstones. The state root includes
exact funding, accounts, balances and height; replay derives the same state.
The reservation state machine alone is not proof that a block was approved by a
quorum. A partition-safe finality adapter must authorize progress before public
integration. Durable storage is now supplied by the separate journal below.

Required checks passed: eight targeted funding/atomic-reservation tests, eighteen
existing settlement tests, and settlement Clippy with warnings denied. Evidence:
[evidence/P02-reference-funding-check.log](evidence/P02-reference-funding-check.log).
No independently performed inference, earned payment, Internet finality or public
readiness claim follows from these deterministic tests.

`dainet_public_application::journal::ReferenceReservationJournal` now persists
reservation blocks in a separate owner-only SQLite database. It reuses the bounded
journal engine with a distinct application ID and explicit reservation genesis.
WAL/FULL commits, stale-head exclusion, append-only history, replayed state roots,
size limits and symlink/foreign-database checks apply. The original `Journal` alias
retains its legacy application ID, API and data format. No installed node database
was opened or migrated.

Three new actual SQLite checks pass (restart/replay/refund and stale writer;
foreign genesis/corrupt root; failed commit and symlink). Eight existing application
tests, Clippy and affected consensus/finality/reference-execution builds pass.
Evidence: [reservation journal checks](evidence/P02-reference-reservation-journal.log).
This does not establish quorum-approved inputs, authenticated snapshots or a
30-day operational lifetime; the bounded replay budget remains a launch limitation.

Next: define the new governed application/rules boundary and authenticated proofs;
implement authenticated role starts, committed provider result and complete
accept/reject decisions; quorum certificates, challenges/adjudication and bounded
fees/refunds; then real-engine and installed runtime integration. Emergency
compromise handling must be specified before public activation. Preserve old
roots, journals and client rejection of unsupported rules.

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
