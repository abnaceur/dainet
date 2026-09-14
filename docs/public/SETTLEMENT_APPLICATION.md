# Draft settlement application

`crates/settlement` makes a bounded part of the P02 credit design executable for
review. It is **not public settlement**. No daemon, scheduler, GUI, public network
profile or provisional-accounting adapter accepts its state as spend authority.
No production denomination, genesis supply, subsidy amount or price is selected.
Tests use illustrative integers and generated local keys.

## What the application establishes

A caller supplies strictly successive ordered blocks. The application validates
canonical protobuf, explicit draft signature domains, strict Ed25519 keys and
signatures, exact genesis commitments, increasing per-account sequences and
height expiry. Invalid transactions change neither balances nor sequence;
malformed blocks fail atomically. Replaying the same ordered history produces
the same BLAKE3 state commitment. These properties **do not establish consensus,
finality or safety across independently chosen histories**.

Genesis contains a finite sorted allocation list. Checked sum is the immutable
supply. There is no mint command, private credit import, faucet, gift transfer,
electricity meter, resource-pledge reward or special new-identity multiplier.
Every debit becomes escrow or another account's useful-work payment; refunds
return unspent escrow. The application checks total conservation after every
accepted transaction and block. Amounts use unsigned integer subunits. Products
use checked `u128`, quotient and sums must fit `u64`.

A contributor key requires no registration or existing balance to offer work.
Offering resources remains outside settlement. A funded hold can name a payee
with zero credit, which earns only after work evidence and the challenge interval.
An empty allocation list produces a zero-supply network that cannot purchase
work. Creating more keys never changes supply. A production launch pool still
needs governed allocation, epoch budgets, eligible tasks and abuse controls;
merely funding an account here does not implement those launch rules.

## Holds, units and cancellation

A signed hold binds an intent, payer, immutable ordered quote lines, a claim
submission deadline and expiry. Each line identifies an exact job commitment,
unique business work unit, payee, verification policy, unit ceiling and rational
price. The maximum debit equals the sum of each maximum line charge and must
already be available. Reservations remove it atomically from available credit.
Every payee is allocated a bounded account slot before the hold can succeed.
A requester cannot pay itself or name the same keys as its verification policy.
Separate keys do not prove separate operators.

Each line pays the increase in
`floor(cumulative_accepted_units * numerator / denominator)`. Rounding happens
on cumulative units, so subdividing claims cannot increase the price. Cumulative
units never decrease or exceed that line's ceiling; one route's payee cannot
claim another payee's line. Retries must retain the parent work unit and share
its ceiling. The same business identifier cannot appear in another hold, even
following expiry. Replaying identical pending attestations is idempotent even
when the quorum signature subset changes. Replaying settled units is rejected.
Matching real jobs to these business identifiers remains a verifier responsibility;
a dishonest party can hash another identifier, but cannot certify it by itself.

Cancellation immediately prevents new claims. Existing pending claims retain
their challenge/dispute process. An undisputed completed claim pays after the
configured interval; once no pending claims remain, cancellation refunds the
unused hold at the next height. Otherwise expiry closes the hold and refunds
its remainder. No local wall clock releases a hold. At expiry, pending disputed
or unresolved evidence remains in the closed state but can never pay later.
This prevents indefinite fund locks; it is a draft liveness/fairness policy that
can deny a provider payment when the verifier quorum is unavailable. It is not
a production appeals design or proof against requester grievance abuse.

Automatic payment and expiry occur before a block's transactions. A challenge
must be included strictly before its `settle_at` height. Claim deadline permits
at least two challenge intervals before expiry; expiration wins over unresolved
or delayed payment. Block ordering and inclusion guarantees must be provided by
the finality backend, not inferred from a locally signed transaction.

## Verification fails closed

No policy is enabled implicitly. Genesis may explicitly supply sorted verifier
policies with four to sixty-four keys, exact suite commitment and a draft work
class. Only **reference-inference committee attestation** (class 1) is represented.
Storage, delivery, validation rewards, arbitrary inference and pipeline proof
classes are rejected rather than accepted with a placeholder verifier.

Every initial claim needs distinct sorted signatures from strictly more than two
thirds of the entire configured policy committee. The certificate binds genesis,
hold, work identifier, cumulative units, result and evidence commitments. Hold
identity and genesis commit to the exact job, price, suite and policy. Payer or
payee signatures do not count. Unknown verifiers, duplicate signatures, changed
commitments, unsupported policies and foreign genesis evidence reject before
payment. Signatures authenticate committee statements; **they do not prove
correct computation or independent operators**.

No real verifier execution service, unpredictable assignment, evidence retrieval,
reference suite, collusion experiment or confidentiality tier is included in this draft. Honest committee execution and separately
reviewed independence are explicit trust assumptions. Consequently this module
must remain disconnected from public paid execution until those pieces and
finality are implemented and reviewed. A genesis policy supplied by an arbitrary
caller is not a trusted network profile.

## Governed verifier epochs

When embedded in combined application version 2, work authority follows the
committed governance committee. Canonical certificates include its epoch; stale
epochs and removed keys reject. A claim committed before rotation retains its
challenge and payment timing, while fresh claims and resolutions need the current
committee. Payer/payee votes remain excluded even when a later governance change
admits those keys. The quorum denominator includes all committee members, so a
conflict of interest can reduce liveness but never lower the safety threshold.
Rejected result tombstones ignore epoch and evidence packaging in version 2;
changing either cannot reopen payment. Version 1 keeps its original static state
and serialization. Suite approval/revocation is still separate unfinished work.
The authority setter is trusted composition code, not an externally callable
administrative shortcut. Its result is included in the committed state root.

## Scoped disputes

Only the payer, payee or a policy verifier may challenge a pending work line.
The challenge is a fixed-size evidence commitment and affects only that line's
unpaid claim. It cannot freeze another account's spendable balance. A second
valid certificate conflicting with a pending attestation automatically records
a dispute commitment; it never replaces or silently pays the newer evidence.
Actual conflicting certificate bytes belong in the ordered history.

Resolution requires the same independent quorum, binds the original result and
units and exact dispute commitment, and waits another review interval. A policy
verifier submits it. Acceptance pays at the following ordered height; rejection
removes the pending claim without payment and retains its attestation commitment
so re-signing or resubmitting that rejected evidence cannot reopen payment. A reviewed accepted claim cannot be
re-challenged before that payment. Already settled amounts are not clawed back.
No unrestricted operator override, financial slashing or appeals mechanism is
introduced. Resolved historical disputes remain reconstructible from ordered
input; callers must preserve that history durably.

## Resource and persistence limits

This review implementation allows at most 4,096 accounts, 1,024 lifetime holds,
16 lines per hold, 64 rejected-attestation tombstones per line, 16 policies,
64 verifiers per policy, 64 transactions per block,
16 KiB per transaction and 1,049,600 encoded bytes per block. Intervals are capped
at one million heights. Closed hold identifiers remain tombstones, preserving
replay protection; reaching capacity rejects new holds rather than discarding
history. These are review bounds, not scalable production retention.

State uses deterministic ordered maps and protobuf snapshots for hashing. It has
no database, snapshot import or network adapter. The embedding finality application
must durably preserve and replay ordered blocks, atomically commit combined
application state and validate external finality proofs before any paid worker
starts. Bounded state cloning is deliberately simple here; production metering,
retention, authenticated snapshots, governance-driven policy changes and migration
must be completed before increasing limits or using public traffic.

## Focused verification

`cargo test --locked -p dainet-settlement` covers serialized competing holds,
sequence replay, conservation, zero-balance first earnings, cumulative rounding,
per-line and parent ceilings, overflow and bad denominators, disabled policies,
independent quorum/signature/scope checks, scoped disputes and quorum review,
conflicting certificates, cancellation, expiry/refund, late claims, invalid
transaction domains and deterministic replay. All use actual Ed25519 operations.
These are local deterministic checks, not independent audit or partitioned public
consensus evidence. P02, P09, P12 and P18 remain unaccepted by this draft alone.
