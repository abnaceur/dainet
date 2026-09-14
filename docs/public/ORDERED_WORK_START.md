# Experimental consensus-ordered work start

The first slice is implemented in standalone settlement genesis v2 and has
focused application tests. It is not enabled in a network or accepted public
policy. Combined application versions 1–3 reject settlement v2. Experimental combined
v4 and exact-nonce inclusion checking are now implemented; their actual four-scenario engine
workflow passes locally. Durable nonce preparation and consumed grants now pass
focused tests and an actual two-phase engine/client scenario. Installed v4 CPU execution, rerun, bounded refund and restart now pass locally. Existing consensus histories and private credits retain
their current semantics; legacy v3 admission does not reserve a claim window.

Experimental combined v4 orders an explicit provider-signed start for
one exact funded line before that provider incurs paid work. The start binds the
application genesis, hold and work IDs, provider, job commitment, quoted policy,
a fresh provider nonce and a bounded claim deadline already authorized by the
payer. It does not increase the hold cap, mint credits or certify computation.
The provider must verify authenticated inclusion of its exact nonce and line
under witnessed finality before consuming local execution authorization. A
wall-clock comparison alone does not establish that causal relationship.

If cancellation commits first, start rejects and the unstarted reservation can
refund. If start commits first, cancellation stops further starts but preserves
the started line's bounded claim window. Only successfully verified work can be
paid; unused funds refund after the agreed deadline and dispute rules. A missing
provider or unavailable verifier cannot lock funds indefinitely. A provider's
zero balance must not prevent starting payer-funded work. State bounds and
per-provider admission controls must prevent unlimited unpaid start traffic.

One business work ID starts at most once. Retries do not create new entitlement;
crash recovery must reconcile the committed start and local tombstone. Restarting
execution requires a separately designed retry policy, not erasing a tombstone.
Local owner pause remains unconditional even after a finalized start. Network
partitions may delay finality and payment; they must not make either side invent
a refund or a payable result from a timeout.

Verifier assignment, validator changes, verification fees and result evidence
remain separate required designs. A start must bind which policy version governs
its work, and policy retirement must specify treatment of outstanding starts.
Verifier compensation requires a finite, payer-approved share of the same budget
or an explicit separately funded service pool. Do not append an unpaid verification
obligation to a one-line hold or pay a verifier for agreeing with a peer signature.

Implement in an explicitly versioned experimental application and authenticated
proof format. Preserve prior genesis roots and replay behavior; old clients must
reject unsupported rules. Public activation requires the governed upgrade path
and review. No existing installed state is to be rewritten for this experiment.

Required focused evidence for this boundary:

- Opposite consensus orderings of start and cancel produce the specified bounded
  outcome, including a started result claimed after cancellation.
- Wrong provider, job, policy, nonce, cap or expired line rejects; repeated start,
  conflicting starts and replay after restart cannot create another entitlement.
- Two partitioned clients cannot obtain conflicting finalized start/refund rights.
- Expired unclaimed and disputed work releases only the correct remaining funds;
  verified payment plus refunds never exceeds the original finite budget.
- An actual engine proof of the exact provider nonce authorizes the real runtime;
  cached pre-start inclusion cannot authorize execution.

This proposal narrows the next implementation task. It does not establish public
reward security, independent verification, or the P02/P12 acceptance gates.

The standalone implementation currently permits exactly one line per v2 hold and
one settled result for that line. It retains a nonce and start height in the line
state. Claims before a start reject, even with a signed certificate. A cancelled
started line with no claim releases its hold when height exceeds claim_deadline;
disputed pending work follows the existing expiry. Refund/payment processing runs
before each block's transactions, so cancellation-triggered refunds become
observable at the next block, not halfway through the cancellation block.

The existing v1 encoding and optional empty fields are preserved; no migration or
public upgrade is performed. Still required: governed policy lifecycle,
funded validator execution, signed public transport and independent
security/partition evidence. Exact nonce inclusion and local consumed grants have
controlled actual-engine evidence; that is not independent public finality evidence.

Local preparation uses `DurableVerifier::prepare_reference_start`. It verifies an
untouched v4 funded line, durably stores an OS-random nonce and exact request, and
returns a non-cloneable `StartTicket`. The provider signs `ticket.request()` in the
settlement domain and submits it. After advancing witnessed consensus history,
`admit_started_reference_work` requires that exact committed start and the same
journal's preparation. A successful confirmation writes the execution tombstone
before consuming the ticket and returning `AdmittedWork`. Invalid proofs do not
consume the ticket, so verification may retry; execution cannot automatically
retry. No prompt or signing key is stored in the preparation table.

Client schema v4 preserves previous state and adds immutable preparations, capped
at 4,096 independently of the execution tombstone cap. A crash can strand work;
there is no ticket deserialization or implicit recovery. Older clients reject v4
databases. The two-phase example signer/profile are test infrastructure only.
