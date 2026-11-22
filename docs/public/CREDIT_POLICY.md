# Public contribution and onboarding policy

Version 0.1, economic principles confirmed by the owner on 2026-09-13.
This is an implementation specification, not an enabled public ledger. P02,
P09 and P12 remain incomplete. Existing private journals retain their original
semantics and do not become production entitlements.

Credits remain non-monetary. Authorized service payments are allowed; arbitrary
account-to-account gifts, trading and conversion to monetary assets are excluded.

The owner additionally selected open contribution with community-approved
validators on 2026-09-13. Offering useful work requires neither validator
membership nor a starting balance. Community governance controls validator
admission; earning credits grants no voting or unilateral model-approval power.
See TRUST_AND_SETTLEMENT_DESIGN.md for the resolved trust model and remaining
finality/verification dependencies.

## Peer ownership and entry

Contributors create their own keys and discover replaceable peers through the
DHT and peer contacts. Connections form a bounded overlay, not an all-to-all
mesh. Bootstrap peers and optional relays supply connectivity only. They cannot
authorize model admission, resource allocation, rewards or settlement. Neither
the project website nor a company API may be required for normal operation.
Discovery and proof of an authorized balance are separate protocols.

## What is purchased

Reward useful delivered work under a funded, signed offer. Advertising hardware,
allocating disk, being online, reporting electricity usage or running an
unassigned benchmark cannot create spendable credit. Electricity is an optional
local cost estimate used by the provider when setting prices; it is never a
reward meter. Slow or inefficient execution must not increase payment.

| Work class | Authorized units | Evidence boundary |
| --- | --- | --- |
| Whole inference | Accepted work under an exact model/runtime quote; distinguish input/context and output work | Result verification policy, input/output commitments and completion conditions |
| Pipeline | Accepted stage work with fixed boundaries and a share of the parent budget | Stage verification policy, attempt attribution and end-to-end acceptance rules |
| Custody | GiB-seconds for requested replicas under funded leases | Unpredictable custody challenges, required persistence and declared independence assumptions |
| Transfer | Useful verified bytes in an authorized delivery | Destination/content commitment, receipt and duplicate/self-transfer controls |
| Validation | Assigned and budgeted validation tasks | Independent assignment, suite identity and verified result |

There is no universal token price across models. Offers bind the network,
policy version, model/runtime, work class, payees, unit limits, unit prices,
verification tier, deadlines and a maximum total debit. The requester selects
offers; no permanent scheduling authority assigns jobs or prices. Resource
benchmarks can guide offer selection but do not prove execution.

Use integer credit subunits and integer work counters. For each offer line:

```
line_charge = floor(accepted_units * price_numerator / price_denominator)
total_charge = sum(line_charge)
total_charge <= finalized_hold <= requester_maximum
```

The denominator is positive, all operations use checked arithmetic, and rounding
occurs once per cumulative authorized line. Pay only the increase from its last
settled cumulative amount, preventing rounding rewards through fragmentation.
Protocol limits and the denomination must be frozen during P02 review before
wire encoding or persisted public amounts are introduced. No illustrative price
is a production rate.

## First contribution and the launch pool

Joining and offering work require no existing credits. Initial capability checks
make a node eligible for suitable tasks; they do not earn credit by themselves.
The first funded, independently verified useful task earns credit under the same
rules as later tasks. A resource pledge never unlocks an unconditional balance.
If no qualifying funded work exists, the app says it is waiting for work.

A finite, explicitly authorized launch pool may purchase useful initial storage,
inference or validation. Its genesis supply, per-epoch budget, eligible task
classes, allocation rule, expiry and unused-funds treatment must be published and
finalized before activation. Pool exhaustion pauses new subsidies; it cannot
trigger discretionary minting. No launch subsidy is selected for the current
source candidate (owner's P2P/Bitcoin direction, 2026-10-09). Adding one later
requires the published finite policy and community decision above; a founder,
bootstrap peer or release publisher cannot activate it alone. The real public
genesis's finite initial supply and participant allocations still require a
published independently reviewed genesis; development fixture allocations are
not public entitlements.
Subsequent jobs normally redistribute existing credits from consumers to
providers. Every storage/validation task identifies its requester, model pool or
launch pool as the funding source.

Optional sponsored introductory inference is a separate, expiring, nontransferable
service allowance. It is not an earned account balance and cannot be cashed out,
forwarded to arbitrary providers or used to purchase another allowance. Each use
reserves part of its sponsor's finite budget. Per-key/IP limits are supplemental
abuse controls, not proof of one human. Eligibility and independent-provider
assignment need an explicit attack budget before this feature is enabled.

No special per-new-key contribution multiplier is adopted: identity rotation
must not improve the reward for identical work. A future promotional rate would
require an explicit, finite network-wide budget and policy, not a key-age faucet.

## Authorization, verification and conservation

Reserve the maximum debit through finalized settlement before paid execution.
Accepted work debits that hold and credits its authorized payees exactly once.
Provider and assigned-verifier payments sum to the debit; no unspecified fee,
burn or new issuance is added. Validation overhead is included in the quote.
Children and retries share the parent's cap. Cancellation, partial claims,
submission deadlines and refunds follow the selected work policy. A cancelled
attempt cannot independently create a second reward budget.

Replayed requests reuse an intent ID. A business work-unit identifier prevents
double settlement even if a sender generates a fresh receipt ID. Conflicting
evidence enters dispute. A partition cannot authorize the same available credits
on two histories; unavailable finality prevents new paid work. Local uncharged
work may continue within the owner's resource policy.

Signatures establish provenance, not useful computation or independent operators.
Requester/provider collusion, copied validation, outsourced custody challenges,
fake demand and bootstrap eclipse attacks must be covered by P02/P09/P12.
Unsupported evidence policies fail closed. This document does not select a
consensus engine, validator scarcity mechanism or dispute committee. Those
choices remain production dependencies rather than implicit operator powers.

## Desktop contract

Show allocated limits separately from measured usage. Show available, reserved,
received and spent credits with their network and finality status. Pending work,
disputed evidence and sponsored allowance are separate; unknown/unconfigured is
not zero. Offline views are marked stale. Never infer received/spent totals from
a truncated activity page. Show receipt metadata without prompts, activations,
API tokens or private keys. Private validation grants are explicitly labeled
private-policy grants, not public kickoff credit or proof of production work.

Before a request that may use community resources, display its model, mode,
maximum debit, verification level and provider privacy boundary. Cancel must
start no job and reserve no balance. An automatic route retains that same cap.
The current POC exposes only its actual private verification/credit limitations;
it must not label them finalized public settlement.

## Required acceptance cases

- Adding capacity, rebooting, creating identities and replaying capability checks
  cannot mint earned or sponsored balances.
- Real funded contributions debit exactly the authorized funding source; self-work,
  duplicate receipts, fake demand and collusion cannot extract unbounded subsidies.
- Concurrent holds, retries and fragmented claims cannot exceed balances or caps;
  integer overflow, zero denominators and incompatible policies reject atomically.
- Launch and sponsor budgets remain bounded under identity farming and partitions;
  exhaustion and expiry stop new allocations without destroying historical evidence.
- GUI totals agree with full evidence projection, including disputes and holds;
  unknown public balances never appear as spendable zero or imported POC credit.
- Real first-use users allocate, contribute, verify, earn and spend through the app
  on the independently operated network. Local tests cannot accept this final gate.
