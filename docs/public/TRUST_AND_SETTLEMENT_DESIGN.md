# Public trust and settlement — design draft 0.3

Status: proposed interface boundaries with a locally implemented [draft governance application](GOVERNANCE_APPLICATION.md), not an implemented public protocol. P02 is not accepted. This document does not authorize money, select a consensus engine, change existing content IDs or migrate POC balances. The desktop and private protocol continue to function independently.

## Confirmed membership model and remaining prerequisites

On 2026-09-13 the owner selected **open contribution; community-approved
validators**. Contributor entry does not require a validator or company account.
Validator membership is governed by an independent community quorum. Automatic,
permissionless validator admission is not a requirement of this selected trust
model. This decision resolves that choice and must not be requested again.

The network must describe itself accurately: open resource participation with
community-governed validation, not permissionless consensus membership. Bootstrap
and relay operators do not gain a special vote. Neither contribution credits nor
resource capacity buy validator authority. An initial independently operated
committee is a disclosed genesis trust assumption, not a permanent administrator.

A public contributor must be able to discover peers, offer bounded work and retrieve permitted artifacts without joining an operator-maintained contributor allowlist. Those actions must not give that identity the right to issue credits, certify models, validate settlement or change network rules. Each role requires its own authorization and independently verifiable evidence.

Cryptographic identity creation is inexpensive. Signed claims, signed receipts and long-lived keys alone do not establish independent participants. Reputation accumulated through colluding requesters/providers cannot bootstrap validator authority. Network addresses, regions and reported GPUs are placement hints, not proofs that operators are independent.

The remaining production prerequisite is maintaining the stated bound on
adversarial validator voting power through community admission, independence
review, rotation and removal. A consensus engine cannot establish operator
independence itself. A frozen operator allowlist with no governed replacement
does not satisfy the selected model. A monetary bond is not authorized. Hardware
credentials, IP addresses and accumulated self-reported reputation do not replace
community review or establish independent control.

P02 can only pass after the role-admission/rotation assumptions, work-verification policy, finality mechanism and dispute authority have a coherent reviewed specification. Selecting one of them in isolation does not pass the gate.

### Membership implementation requirements

- Keep contributor keys and validator/governance keys separate. Contributors can
  offer work with zero credit; ledger writes and model approvals still require
  their own validated authority.
- Start a governed validator set from a published, explicitly trusted genesis
  profile. Real operator identities, independent control and key custody must be
  established before deployment; locally generated test keys are not that evidence.
- Use equal voting power per admitted independent operator in the initial design.
  Additional machines or keys owned by that operator do not add votes. An operator
  identifier is a community-reviewed record, not a cryptographic proof of independence.
- Require more than two thirds of the current committee for membership decisions,
  with distinct voters, a published proposal/review interval and delayed activation
  through finalized state. A proposer, applicant, bootstrap owner or software
  publisher cannot install a committee by itself. Exact epoch/review parameters
  belong to the reviewed network policy and are not guessed during deployment.
- Bind admission evidence to the applicant, operator record, target network,
  current committee, proposal ID and activation epoch. Duplicate votes, foreign
  network evidence, removed voters and stale proposals cannot count toward a quorum.
- Replacement and removal must preserve a verifiable transition from the previous
  committee. Votes are inputs to the finality application; a collection of raw
  signatures is not a replacement consensus protocol. Enforce the selected backend's
  actual validator-update timing and verify it against its implementation.
- If enough validators are unavailable or compromised to prevent safe agreement,
  new paid authorization stops. Recovery requires an explicit, auditable trust
  process; no single operator can reset balances or silently substitute new keys.

The membership decision does not by itself accept a finality engine, prove useful
work, determine genesis subsidy amounts or establish that independent operators
are available. Those remain implementation/review and deployment dependencies.

## Three separate trust objects

1. **Artifact identity:** the existing canonical manifest and immutable chunks. This answers whether bytes match their content identity. It is unchanged by this design.
2. **Execution/admission evidence:** statements about a specific runtime, artifact root, test suite, resource envelope and result. Their meaning depends on the verifier and policy version. Valid bytes are not sufficient evidence of correct execution or model quality.
3. **Authorization/finality evidence:** proof that a particular network accepted a state transition, using its valid validator set and finality rules. This answers whether a spend, role change or reward was authorized. Agreement about a receipt does not make fabricated work useful.

Clients verify all relevant objects locally. A bootstrap peer, relay, catalog website or RPC endpoint is never sufficient authority for any of them.

## Versioned boundaries

These are logical interfaces for later Rust implementation, not wire schemas or accepted signing domains. Exact encodings, maxima, signature algorithms for new certificates and proof formats are frozen only after the P02 review. No draft object is accepted by the current daemon.

| Interface | Inputs | Verified output and failure behavior |
|---|---|---|
| `NetworkTrust/v1` | Expected network identity, profile bytes, locally trusted checkpoint | Verified profile or explicit untrusted/expired/incompatible result. Never trust a profile just because it lists bootstrap addresses. |
| `RolePolicy/v1` | Participant key, role, epoch, finalized role evidence | Permission scoped to that role and epoch. Compute permission does not imply voting or proposal approval. |
| `SettlementView/v1` | Trusted checkpoint, state proof, validator-set update proofs | Verified state height/root, policy version and balance/hold view, or unavailable/invalid/conflicting state. |
| `SpendAuthorization/v1` | Requester, account sequence, job commitment, maximum debit, route/payees, expiry | Finalized escrow certificate or rejection. An unsigned simulation or local journal reservation is never a public spend authorization. |
| `WorkVerification/v1` | Job/lease commitment, exact artifact/runtime identity, assigned challenge, evidence | Policy-specific accepted units, insufficient evidence or dispute evidence. Evidence includes its verification tier. |
| `SettlementCommit/v1` | Escrow, verified work certificate, settlement identifier | Finalized debit/reward transition or explicit pending/rejected/disputed result. |
| `DisputePolicy/v1` | Conflicting signed objects, policy version, deadlines, adjudication evidence | Finalized resolution with provenance, or unresolved dispute. No last-write-wins reconciliation. |
| `GovernancePolicy/v1` | Proposal, review interval, voting eligibility proofs, activation conditions | Finalized policy/validator transition subject to compatibility and review rules. |

Implementations must use distinct types for unverified bytes and verified state. The public scheduler consumes verified authorization types; it cannot accept the private ledger's provisional balance through a permissive adapter. A backend that is not configured returns `Unconfigured`, never an empty successful proof. A missing verifier returns `UnsupportedVerification`, never a default acceptance.

Every result carries the network identity, interface version and applicable policy identity. A certificate for one network, runtime policy, role or work class must not be reusable in another. Private POC evidence remains inspectable historical evidence, with no automatic public monetary or credit entitlement.

## Network profiles and first contact

A public profile must commit to a network identity/genesis, initial trust material, supported protocol versions, validator-update verification rules, maximum checkpoint age, model admission policy, work/pricing policies and upgrade rules. Bootstrap and relay addresses are replaceable routing hints with separate expiry. Changing an address must not silently change the network's settlement identity.

The first trusted checkpoint is an explicit user/deployment trust decision. Shipping it in an installer creates a release-distribution trust dependency, which the app must expose. Importing a profile displays its fingerprint, authority provenance and whether it describes an invited testnet or a publicly accepted network. It must not render an arbitrary imported profile as the project's production network.

Nodes obtain subsequent state from multiple peers where available and verify proofs locally. Stale, unavailable and conflicting checkpoints have different errors. A node cannot interpret a network partition as a new genesis, accept the newest wall-clock timestamp as finality, or recover by resetting balances.

## Spend and job sequence

1. Construct a job commitment and gather bounded offers. Prompts and activation data are not published to the ledger or DHT. Offers specify the artifact/runtime identity, units, maximum prices, verification tier, provider identities and deadlines.
2. The requester chooses a route and asks settlement to reserve its maximum debit. Settlement atomically checks the account sequence and available balance, records the hold and prevents concurrent reuse. Providers may prepare a short-lived capacity offer, but costly paid work starts only after verifying the finalized hold.
3. The provider verifies that the authorization names its key/role, work unit, route and maximum claim. Pipeline child work shares the parent's total cap. Two providers cannot each treat the entire parent ceiling as their own entitlement.
4. Perform the bounded work. Output commitments and receipts bind to the exact job/attempt/stage. A retry is a distinct attempt governed by the same authorized total ceiling. The owner can pause regardless of credit consequences.
5. Validate the evidence under the selected work policy. Requester acknowledgment alone cannot issue credits; a colluding requester/provider pair could sign unlimited fabricated activity. Define independent verification assignment and its failure conditions before enabling any reward class.
6. Submit an idempotent settlement transition. Its unique work-unit identifier prevents duplicate payment through another receipt ID. The state machine atomically updates hold consumption, debit and permitted reward. Finalized identifiers remain replay-resistant across restarts and reconciliation.
7. Close the hold when all authorized claims resolve, or expire it under the consensus-defined rule. A local timeout does not independently release globally reserved funds. The relationship between work deadlines, evidence submission deadlines and hold expiry must prevent both late double claims and indefinite locking.

Before first execution, the app displays the maximum spend, verification tier, privacy limitations, selected mode and whether authorization is final or unavailable. It never labels a provisional POC balance as public spendable credit. Repeated clicks, reconnects and automatic retries reuse the same intent identifier until the user explicitly starts another request.

## Reward issuance and verification policy

Conservation rules are explicit. If service receipts debit requesters and credit providers, their totals must balance under a defined fee/burn policy, with integer arithmetic and overflow checks. Storage or validation rewards without a paying requester require an explicitly bounded issuance budget and eligible demand source; the daemon must not mint credits whenever it observes a new signature.

The owner approved useful-service pricing and contribution-first onboarding on
2026-09-13; [CREDIT_POLICY.md](CREDIT_POLICY.md) specifies those principles. Public
funding is not created by importing private balances or granting credits to new
keys. Launch/sponsor supply, allocation, abuse bounds and finality authority must
still be specified and reviewed before enabling public issuance.

Each reward class needs an evidence specification and measurable attack budget:

| Work | Required distinction | Production blocker |
|---|---|---|
| Inference | Authentic result commitment vs actual correct model execution | Sampling cost, collusion and nondeterminism; timing or two signatures are insufficient alone. |
| Pipeline stages | Valid tensor framing vs correct stage output | Stage-level verification and attribution of failure without revealing confidential input. |
| Storage | Possession of sampled bytes vs independent durable replicas | Challenge unpredictability, retrieval from another holder, withholding and correlated failures. |
| Transfer | Reported bytes vs useful delivered bytes | Self-transfer/collusion and duplicate compensation for the same transfer. |
| Validation | Signed test result vs independent execution of the assigned suite | Predictable assignments, copied results, challenger collusion and reward farming. |

Unsupported or insufficiently verified reward classes remain disabled in public settlement. This is an implementation gate, not permission to silently omit a required final feature.

## Finality, partitions and recovery

CometBFT remains a candidate backend. Its documented assumption is fewer than one third Byzantine voting power; membership must independently sustain that assumption. See the [versioned upstream consensus specification](https://github.com/cometbft/cometbft/blob/v0.38.25/spec/consensus/consensus.md). Choosing it would still require application-state rules, validator rotation, trusted-checkpoint verification and operational recovery; the owner-selected membership model is not an assertion that this integration is already implemented or accepted.

The 2026-09-13 source review found an integration detail that must be tested:
under the candidate's [ABCI specification](https://github.com/cometbft/cometbft/blob/v0.38.25/spec/abci/abci%2B%2B_methods.md#finalizeblock),
a validator update emitted at height H becomes active at H+2, while the
application hash returned at H is carried by the next header. Profile verification
and settlement proofs must respect both offsets. Do not activate a new committee
immediately on a proposal vote or treat an unanchored local application root as
final. These are source-review findings, not a demonstrated backend integration.

During unavailable finality, nodes may serve local work and exchange public artifacts within owner policy. They cannot authorize new public spending from stale local balances. Already authorized work may continue only within the certificate's explicit validity conditions; the UI shows pending settlement. Clients never invent finality to maintain a successful-looking inference rate.

Recovery replays finalized state and resolves outstanding holds from verified history. Snapshot restore checks state roots and validator transitions. A conflicting-finality observation stops affected public authorization and retains both proofs for diagnosis. It is not resolved by choosing a longer local journal or deleting inconvenient evidence.

The final design must specify the applicable clock model, checkpoint trust/expiry assumptions and recovery from prolonged downtime. Wall-clock observations in POC receipts do not substitute for consensus ordering.

## Disputes, reputation and governance

Separate deterministic faults, such as invalid signatures or double claims, from disputed probabilistic evidence, such as inference divergence. Define who can submit evidence, its maximum size/retention, the affected work-unit scope, review deadlines, permissible resolutions and appeal/expiry rules. Do not let an unauthenticated accusation freeze another participant's entire balance.

Availability failures affect availability evidence. They do not establish computational dishonesty. A verified resource-contribution event may affect a reputation dimension without granting validation or governance authority. Evidence deduplication, uncertainty/decay and participant replacement must be specified before role thresholds become authoritative.

Governance needs explicit proposal eligibility, review intervals, voting-power bounds, conflict-of-interest policy and delayed activation. Validator replacement must preserve verified continuity across epochs. Release signing, emergency response and consensus voting are separate roles. Any emergency halt power has a bounded scope, expiry and visible provenance; it cannot rewrite balances or silently admit a model.

## Required adversarial acceptance scenarios

- Two concurrent spends from the same account cannot exceed its finalized balance, including across partitions and different entry peers.
- Duplicate intent, receipt, stage claim, nonce or account sequence cannot create a second debit or reward after restart or snapshot recovery.
- Colluding provider/requester signatures cannot issue credits without the configured independent work evidence and issuance budget.
- A stale or foreign-network certificate, unauthorized validator transition or expired checkpoint fails before work authorization.
- Loss of settlement quorum yields a visible unavailable/pending state, with bounded resource cleanup and no provisional-to-final fallback.
- Timeout, cancellation, partial work and retries respect the parent hold and deterministic claim/expiry ordering.
- False dispute submissions cannot freeze unrelated accounts or create unbounded evidence storage; valid conflicts remain auditable.
- Identity farming cannot cross the adopted validator/voting bound under the stated attack resources. The experiment must measure the actual security resource rather than count keys or IP addresses.
- Admission/revocation and validator/policy upgrades remain verifiable after partitions and full node recovery, including rejection of incompatible software.

Local automated scenarios can validate deterministic implementation behavior. Independent operators, security review and sustained Internet evidence remain required by P14–P18; these scenarios cannot replace those gates.

## Immediate implementation dependency

The membership choice is resolved. The draft governance application now makes
its authenticated lifecycle and replay semantics executable for review. Complete
finality integration, verified-work/dispute rules and reviewed network parameters
before connecting that state to public authority. Independent local management
and desktop work may continue. Do not enable public rewards, automatically import
private balances, install a permissive finality stub or expose the private
allowlisted protocol as the completed permissionless network.
