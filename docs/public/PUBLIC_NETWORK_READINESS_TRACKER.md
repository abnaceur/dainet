# Public network readiness tracker

This file maps the production contract's remaining public-network gates to implementation and real evidence. A source change cannot close an external gate.

## Active work

- PR #14 — Phase 6 governed transaction submission, finalized settlement observation and P14/P15 campaign preparation.
- Issue #4 — P07/P08 real Internet NAT, Circuit Relay v2, DCUtR, DNS bootstrap and hostile-ingress evidence.
- Issue #5 — P09-P13 permissionless participation, public catalog/persistence, settlement, reputation and governance acceptance.
- Issue #6 — P14/P15 independently operated invited and permissionless Internet testnets, including the 30-day observation requirement.
- Issue #7 — P16-P18 independent security assessment, production release controls, deployment and end-user acceptance.
- Issue #8 — umbrella production-readiness tracker.

## Current source boundary

The source now contains both invited and permissionless public-testnet transport modes. Public startup requires an operator-pinned network profile and exact application/network-mode agreement. The profile binds bootstrap/relay endpoints and the exact model-registry policy. Public transport includes DNS bootstrap, authenticated TCP/QUIC, Circuit Relay v2, DCUtR direct upgrades with relay fallback, hard block-list enforcement, bounded connection/capability/rate state, and permissionless contributor discovery without a contributor allowlist.

Governed reference settlement source includes finite funded reservations, ordered provider/reviewer/adjudicator starts, provider result commitments, independently recomputed reviewer votes, quorum review certificates, challenges/adjudication state and conservative payout/refund rules. Reviewers and adjudicators can produce acceptance or rejection decisions only from completed independent recomputation; runtime/configuration failures produce no negative vote. Quorum-backed review and adjudication certificates are converted into exact governed application transactions.

Phase 6 adds a bounded loopback-only CometBFT submission client and a separate durable-finality observer. The observer advances only from an externally authenticated checkpoint and matching primary/independent-witness signed headers, verifies rules-v3 account/reservation/assignment/policy proofs against the finalized application root, and can atomically persist an owner-only profile-bound settlement snapshot. The daemon management API exposes that snapshot only when its network profile fingerprint, application genesis and local account identity match; stale snapshots are reported stale and cached display state is never marked spendable.

P14/P15 preparation now includes `P14_P15_TESTNET_RUNBOOK.md` and `scripts/validate-public-testnet-evidence.py`. The validator checks sanitized campaign structure, release/profile/genesis hashes, explicit external-independence attestations, daily records, safety-failure resets and the P15 20-host/3-region/30-day numeric minimums. It explicitly reports that external independence/security review is still required and never marks production acceptance true.

This source boundary is a **public-testnet candidate**, not evidence of a safe public production network. Transaction inclusion is deliberately distinct from finality. Private/provisional balances are not production balances, and stale or conflicting finality must not authorize public spending.

## Gate-closing rules

P07/P08 require real-Internet direct, NAT, relay, bootstrap/relay-loss and hostile-ingress evidence. Source support alone does not satisfy these gates.

P09-P13 require adversarial permissionless/Sybil/collusion evidence, public catalog propagation/revocation, multi-operator persistence/churn, end-to-end finalized settlement/dispute operation, and governed validator/reputation behavior. Controlled local identities do not establish independence.

P14 requires an independently operated invited Internet testnet across residential NAT and public/VPS hosts. P15 requires open joining, at least 20 independently operated hosts, at least three regions, and at least 30 consecutive days of preserved evidence; a material safety failure restarts the observation window.

P16 requires independent security/release review, production signing-key custody/rotation/revocation, SBOM/dependency review, recovery/incident exercises and a disclosure process. P17 requires the actual signed production profile/packages plus at least three independently administered bootstrap operators, two independently administered relay operators, independent validators, monitoring and recovery documentation. P18 requires fresh-user GUI installation, joining, resource allocation, model discovery/inference, finalized earning/spending, restart/partition recovery, upgrade and uninstall on the actual public network.

Local containers, local VMs, self-controlled identities, generated operators, copied outputs, documentation or checkbox edits do not substitute for those requirements.

## Implementation phases

### Phase 3 transport

DNS bootstrap resolution under the pinned profile, Circuit Relay v2 client/server plumbing, DCUtR direct-upgrade behaviour, hard block-list enforcement, and permissionless contributor transport with bounded capability/rate tables.

### Phase 4 integration

Relay/NAT transport replayed onto the funded-verification mainline, permissionless mode integrated without discarding settlement/finality work, and public registry policy pinned to the trusted network profile.

### Phase 5 independent review

Finalized governed provider work crosses into the pinned runtime, provider results are durably signed, independently funded reviewers rerun the pinned workload, quorum certificate fragments are aggregated canonically, and review certificates are converted into rules-v3 application transactions.

### Phase 6 submission and finality observation

Review, challenge and adjudication transactions have a bounded local consensus-submission path. Inclusion remains explicitly unverified until the durable finality verifier advances from its externally authenticated checkpoint using matching primary and independent-witness signed headers. Finalized account/reservation/assignment/policy proofs are then verified before balance and settlement state are exposed or persisted for the daemon.

### Phase 7 external testnet preparation

The operator runbook and evidence validator define the evidence campaign without inventing operators. They prepare P14/P15 execution, hostile-ingress scenarios, privacy constraints, candidate freeze/restart rules, incident handling and observation-window validation. P14/P15 remain open until the required independent operators actually run the campaign and preserved evidence is reviewed.
