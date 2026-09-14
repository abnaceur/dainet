# Next boundary: funded reference verification

Status: design requirements for the next experimental implementation. This does
not enable a reward policy or select a production genesis. Current combined v4 /
settlement v2 supports a single compute line, and the installed reference bridge
only demonstrates actual execution plus a separate local rerun. It does not pay
verifiers or submit an earned claim.

## Budget and authority

The requester must approve the total maximum debit, compute share, verification
shares, exact model/runtime/suite, fixed work-unit commitments, assigned verifier
policy and all deadlines before any participant incurs paid work. These are one
atomic funded authorization; no child can treat the parent cap as its own cap.
Compute and verification payees may start with zero balances. Reserve all shares
from an explicit payer or finite service pool; never mint on joining, announcing
hardware, submitting a vote or importing a private receipt.

Keep governance membership, work verification assignment and compute participation
separate. The experimental governed verifier set is a bounded trust assumption,
not proof of independent owners or resistance to collusion. The requester and
compute provider cannot validate their own paid result. Required verifier count,
quorum and assignment policy must be authenticated, not chosen by the job payload.
Policy rotation must specify which authority covers outstanding funded work;
existing current-epoch certificates cannot silently become a different committee's
payment obligation.

## Execution and evidence

Each assigned verifier must authorize its exact funded responsibility from a
witnessed committed state before using its locally enforced resources. Verification
uses the exact committed ReferenceJob and approved runtime, performs a separate
actual model execution, and compares the complete bounded reference commitment.
A provider transcript, copied result hash, reported duration or signature alone
cannot establish that this verifier executed the model. No synthetic signature
fixture may be reported as earned-work evidence.

A useful validation decision and actual independently consumed GPU cycles are
different claims. The proposed fee must identify which service it buys. A local
typed rerun result prevents accidental bypass in this implementation; it does not
stop a modified malicious client, outsourced computation or colluding validators.
Public activation needs an explicit quorum honesty/independence assumption,
attack analysis and independent review. Commit/reveal alone does not prove
independent compute or unique hardware.

Result commitments, accept/reject decisions and any certificate must bind the
complete application genesis, parent authorization, exact compute and verifier
work IDs, relevant provider start nonce, suite, runtime/model/input commitments,
measured billable units, assignment epoch and evidence policy. Never pay more
than the approved shares or pay the same business work twice with another nonce,
receipt ID or certificate. Reject unsupported suites and ambiguous transcripts.

## Cancellation, failure and disputes

Cancellation ordered before a participant's start prevents new paid execution.
An already committed start preserves only its funded bounded claim opportunity.
Unstarted verifier shares must not be charged. Missing participants or an absent
quorum must terminate under explicit deadlines, with unused funds returned through
consensus. A partition cannot invent an early refund or a verified payable result.
A finite separately approved recovery budget is required for reassignment; no
retry can create another full parent budget.

A certificate should identify which assigned decisions earned which fees, and
whether a rejecting decision is useful paid verification. Resolve this before
coding a payment transition: paying only agreement can penalize an honest
minority, while paying every signed disagreement rewards fabricated objections.
The policy must define bounded challenge evidence, who adjudicates, conflicts of
interest, settlement delay and handling of verifier-set changes. A challenged
result must not pay either side solely because a timeout or local clock elapsed.

## Versioning and evidence sequence

Preserve v1–v4 roots, legacy credit semantics and installed private journals.
New multi-party funding/certificate semantics require an explicit experimental
version; old proof/admission clients must reject its rules marker. Do not append
unpaid verification responsibilities to the existing one-line schema.

Required next implementation evidence, in order:

1. Deterministic finite-budget and lifecycle transitions, including simultaneous
   spending, role/assignment mismatches, arithmetic limits, cancellation in both
   orderings, missing verification, conflict/dispute and unused-share refunds.
2. Authenticated funding/assignment proofs and durable per-participant preparation,
   signing, execution and decision replay exclusion.
3. Actual separate worker executions and certificate/claim transport through the
   real consensus engine. Show payee balances and payer debit conserve the finite
   original budget, including rejection and failure; no manual database edits.
4. Installed execution and resource-owner cancellation on isolated Linux hosts.
5. Independent operators, hostile participation, sustained public observation and
   independent assessment before enabling public rewards.

The supported class remains the narrow pinned deterministic reference workload.
Storage, delivery, GPU nondeterminism and pipeline verification need their own
funded evidence policies; this document does not claim to solve them.
