# Provisional credits and reputation — M9

Credits are non-monetary, non-transferable accounting units for work within the configured private network. They are not a token, an investment or globally final settlement. Each node stores signed evidence and derives its view; no project balance database exists. A node with conflicting or incomplete spending history refuses new budget reservations.

## Earning and spending

Independent validators can earn eight units per model/validator pair from the configured genesis policy's approved reference-validation work. The reward requires a signed immutable manifest and an independent admission certificate, including that validator's approval. The certificate is verified locally; a proposer cannot grant itself approval. This bootstraps useful work rather than online-time rewards or a faucet. The private validator set is an explicit trust boundary: a colluding quorum can lie about validation, and this issuance is not Sybil-resistant global economics.

An admitted certificate's historical validation work remains addressable after a later model withdrawal. Withdrawal alone does not undo completed validation. Grant proofs are bounded to the accounting object size; oversized proofs do not qualify for this POC reward policy. No arbitrary unsigned balance adjustment is accepted.

Whole-model inference transfers one unit per completed generated token. Each completed remote pipeline stage transfers one unit. Receipts bind both parties, the model, input/output commitments, offer, work type and pricing policy. Both provider signature and requester acknowledgment are required before the receipt affects balances. Incomplete work has no acknowledged charge; earlier completed stages remain charged when a later stage fails.

Before requesting community work, inspect and synchronize evidence:

```
sudo dainet credits balance
sudo dainet credits reconcile PEER_ID[,PEER_ID]
sudo dainet job submit ROOT 'hello world' --mode community --max-tokens 4 --budget 4
sudo dainet credits receipts
```

Providers also need the requester's funding history. Reconciliation exchanges evidence in both directions. A contributor can first earn units by providing actual inference to a funded validator, then spend those units on other peers. A zero-balance node cannot submit chargeable work simply by announcing hardware.

The requesting node reserves the actual maximum work cost, bounded by the user's ceiling, before submitting. Concurrent jobs cannot reserve the same local funds. Pipeline parents reserve total remote stage cost and allocate it to deterministic child jobs. A parent does not create a second aggregate charge. Holds are released when jobs finish or fail; after a restart, vanished in-process holds are cleared and immutable acknowledged receipts are projected before new spending.

M7/M8 pricing-version-1 receipts remain audit evidence. They are not silently promoted to spendable balances. M9 uses pricing version 2 and binds each receipt to the configured registry/network policy. Model hashes, identity keys and historical signed receipt bytes are not rewritten.

## Reconciliation and disputes

Objects are canonical, signature-verified and bounded to 24 KiB each; pages contain at most two objects. A ledger contains at most 4096 objects. The set digest includes the network policy and sorted economic object IDs. Identical economic receipts or grants are deduplicated even if equivalent proof packaging differs. Idempotent credit reads/inserts retry transient reconnect failures at most six times within a 30-second RPC deadline. Invalid evidence is never retried. The CLI runs at most three bounded pull/push rounds and reports whether the set digests converge. Continuing churn can leave the result unconverged; elapsed time is not agreement.

Balance output includes `provisional=true`, policy ID, pricing version, uncontested `net`, locally `reserved` units, spendable `available`, object count, digest, disputed business IDs and deficit-account count. Status is:

- `PROVISIONAL`: the known history has no conflict or deficit; local unreserved funds may be used.
- `MISSING_HISTORY_OR_OVERSPEND`: a debit lacks sufficient known funding. Reconcile missing history before treating it as fraud.
- `DISPUTED`: signed receipts conflict, or known signing nonces/sequences equivocate. Both objects remain in the journal; there is no last-write-wins choice. Disputed business effects are excluded from the reported uncontested net, and available spending is zero.

The conservative POC freezes the local ledger's spending when any known deficit or dispute remains. This is vulnerable to denial of service by colluding authorized peers. Cloning an identity or exploiting partitions can still create conflicting global spending; reconciliation detects it after exchange. A production finality/dispute protocol remains future work.

Export an auditable archive with `credits export NEW_FILE` and ingest signed objects with `credits import FILE`. Exports use one hex-encoded canonical object per line. Import verifies every object and never accepts unsigned balance totals. Duplicate imports add no units. Preserve the database and exported evidence when investigating disputes; deleting evidence to make a balance appear positive is not resolution.

## Reputation

`dainet reputation show [NODE_ID]` reports eight separate dimensions: availability, execution correctness evidence, measured performance, reservation completion, shard persistence, validation agreement, protocol compliance and useful contribution. Scores use a neutral prior and evidence weights that halve each day. As observations age, confidence approaches zero and scores approach uncertainty rather than guilt.

Signed completed work supports reservation completion and useful contribution; it does not prove arbitrary computation correct. Independent fixed-reference validation supports validation agreement and reference correctness only. Direct local reachability and ping observations affect availability and measured network performance. An outage does not change correctness. One local observation per node/dimension/minute is retained, bounded to 4096 observations. Shared signed evidence is deduplicated independently. M10 signed custody challenges support shard persistence and include verified sample-byte transfer evidence; see REPLICATION.md.

Configurable `[reputation]` thresholds are `reliable_completions`, `custodian_proofs`, `proposer_contribution_units` and `validator_agreements`. Meeting a proposer/validator threshold does not override the configured genesis role list or independent quorum. Initial proposer/validator thresholds default to zero to permit controlled bootstrap. Higher thresholds require synchronized prior contribution evidence. Receipt-based completion reliability influences offer preference, after price and before measured latency. Credit wealth never supplies a reputation score.

The metrics endpoint exposes credit object count, disputes, deficits and reserved units alongside inference counters. The current control protocol is version 9; private discovery uses version 6. Upgrade a private network together. No blockchain, monetary asset, anonymous execution or public exposure is enabled by this POC.
