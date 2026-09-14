# Funded reference verification: proposed next experimental policy

Status: design proposal for the next isolated implementation. This is not an
approved production policy, a chosen launch allocation or authorization to enable
public payments. It refines FUNDED_REFERENCE_VERIFICATION.md; existing application
v1–v4 and private balances retain their exact semantics.

## Purchased service and trust assumption

Purchase a correct, assigned reference validation decision, not claimed GPU time
or unique physical recomputation. Correctly serving a cached deterministic result
is not proof of fresh cycles. Honest prototype clients rerun the model, but the
protocol cannot establish that modified or colluding clients did so. Pricing must
not label this fee as attested electricity or hardware usage.

For this experimental class, each committee has 4–16 distinct authorized keys and
requires strictly more than two thirds agreement. The security assumption is that
fewer than one third are Byzantine and enough honest members are available before
the deadline. Keys do not prove independent operators. Public deployment requires
independent selection/ownership evidence and review of this assumption.

The requester and compute provider cannot be paid verification members for their
own job. Assignment comes from an authenticated governed policy, not a proposer-
selected list or reputation score alone. Verification and dispute adjudication
are separate assigned roles; parties and initial reviewers cannot adjudicate their
own dispute. Missing eligible independent participants prevents funded admission.

## One finite authorization

A parent authorization binds the exact ReferenceJob, model/runtime/suite, provider,
verification committee snapshot, distinct adjudication committee snapshot, work IDs,
all unit prices and deadlines. Use integer subunits and checked cumulative-line
rounding from CREDIT_POLICY.md. Its reserved debit is:

```
compute_cap + sum(initial_verifier_caps) + sum(adjudicator_caps)
    <= requester_approved_maximum
```

Reserve the full parent atomically from one explicit funded account. Zero-balance
payees receive accounts when funding commits; joining and advertising still mint
nothing. Recovery is limited to this one preapproved adjudication budget. No retry,
child authorization, new nonce or alternate certificate creates another parent cap.
Unspent shares return through consensus. There is no unspecified fee or burn.

Each participant receives a unique role/work ID and an ordered start tied to its
exact funded responsibility. Verification cannot start until the provider's result
commitment is in committed state and the participant has verified its inclusion.
The verifier's derived input binds the original ReferenceJob, provider start nonce
and committed result. One provider result is allowed; a contradictory submission
creates explicit equivocation evidence rather than replacing the original.

## Decisions, fees and objections

A decision contains the original result commitment, independently expected result
commitment, accepted/rejected comparison, job/start/role IDs, suite and assignment
epoch. An accepting or rejecting certificate requires the same complete decision
body from a quorum; a list of signatures over different bodies is not a quorum.

Normal acceptance pays the verified compute share and the authorized fees for
participating valid decisions. Normal rejection pays no compute share, but can pay
correct rejecting validation decisions. Paying only provider-acceptance votes would
reward agreement with a bad result; paying arbitrary objections would subsidize
spam. Therefore a fee needs a decision validated by the final applicable verdict,
including an adjudicated correct minority decision when a dispute changes it.
Mere submission, disagreement or claimed rerun is insufficient.

Keep claims pending through a funded challenge interval. A related party can open
at most one bounded challenge; the parent already contains its recovery budget.
An independent assigned adjudication quorum binds both the challenged certificate
and its resolution. A successful objection changes which decisions are payable;
a rejected objection does not erase valid compute or verifier entitlements. Only
adjudicators with valid funded starts and verified decisions receive recovery fees.
No transfer is final while that transfer is disputed. Never pay either side solely
because a clock elapsed. Initial implementation tests must specify adjudication
outcomes before enabling this transition.

If no valid final verdict exists by the preapproved final deadline, terminate as
verification failure and return unsettled funds through consensus. No fabricated
certificate or new issuance compensates unverified effort. Participants see this
bounded nonpayment risk in their offer before starting. Such failures count toward
availability measurements; they are not silently removed from the success rate.

Cancellation before a role's committed start prevents that role from beginning.
Started roles retain only their already-funded bounded claim opportunity. There
is no payment for an unstarted reviewer and no second recovery assignment after
its budget/deadline is exhausted. Lack of quorum and a network partition cannot
create a locally spendable refund or allow another start from a stale proof.

## Epoch changes and compatibility

Funded assignments bind snapshots, not the latest mutable verifier list. Normal
rotation stops new assignments to a retiring epoch and lets its bounded work drain.
Emergency compromise requires a separately specified quorum-governed freeze and
adjudication path; it must not quietly reinterpret old signatures under new keys
or give one operator a confiscation switch. This emergency transition remains a
required design/review item before public activation.

Multi-party funding, role-specific starts, initial rejection and fee certificates
need a new explicit experimental schema/rules marker. Existing v4 clients must
reject it. Do not retrofit these meanings into existing one-line starts or count
legacy attestations as proof that paid reviewers performed their assigned task.

Required implementation sequence: exact wire/schema and limits; atomic funding
and role/deadline transitions; verified assignment/result proofs; durable participant
preparation/signing/start exclusion; actual separate runtime decisions; certificates,
fees, challenges and refunds through the real engine; installed and then independent
operator evidence. Test conservation, overflow, role collisions, replay, equivocation,
partitions, cancellation in both orderings, missing quorum and epoch retirement.
No public settlement gate is accepted by this design document.
