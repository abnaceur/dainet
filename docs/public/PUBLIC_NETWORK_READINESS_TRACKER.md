# Public network readiness tracker

This file maps the production contract's remaining public-network gates to implementation and real evidence. It is intentionally stricter than a feature checklist: source completion does not close an external acceptance gate.

## Active work

- A same-host founder seed now runs four distinct validator/bootstrap/finality
  identities, two relay roles and the installed local peer using the signed
  schema-2 profile documented in `PUBLIC_IMPLEMENTATION_STATUS.md`. Consensus is
  advancing and the local peer has fresh authenticated connections to all four
  Docker peers. This supplies a practical joining base and exercises the
  peer-only topology, but counts as one operator, host and failure domain.
  Declared public multiaddresses have not been tested from an unrelated Internet
  host, and the local founder signing key is not separated production custody.
  Consequently P07 and P14–P18 remain open.

- P046 now replaces mandatory production HTTPS finality sources with the
  Noise-authenticated `/dainet/finality/1` peer protocol. Schema-2 production
  profiles pin two to eight query identities plus matching bootstrap addresses;
  two-witness consensus/proof verification remains authoritative. Focused
  two-node transport checks and the earlier full local baseline pass. The frozen
  public1 package predates this rule and is superseded for peer-only production.
  Clean source `3e30f397df2abbee392b2ce9923cdbefd6c871c1` produced the locally
  founder-signed public4 candidate recorded in `PUBLIC_IMPLEMENTATION_STATUS.md`;
  it is installed on the founder host. This does not close any external gate.
- Dormant production-profile/finality, proof-bound desktop funding, daemon-owned
  provider execution/evidence drain and settlement-worker review/adjudication are
  implemented locally as of 2026-09-21. The controlled multi-process decision
  workflow and the same workflow through exact extracted candidate-package tools
  pass. Clean Ubuntu 22.04, Ubuntu 24.04 and Debian 12 KVM lifecycles now also
  pass the installed pinned public-profile fail-closed desktop boundary, and a
  deep Ubuntu 24.04 run on the exact rebuilt package passes trained runtime plus
  controlled signed funded reference execution. These remain local self-operated
  checks; successful new-path public funding/provider operation and every external
  acceptance gate still require the frozen P14 profile/infrastructure and genuinely
  independent operators.
- Source commit `d988f46b7dcb0d2055d62834edfc38747f18b0af` is frozen on
  `release/public-v1-candidate-d988f46`. Its clean-build `0.2.0~public1` package
  SHA-256 is
  `8a3cef2fd830381ad15d2db094c1ed4a246feb8daeb2c880bd722c9f0fcf4d06`.
  Extracted-package checks, all three clean KVM installer lifecycles and the deep
  Ubuntu 24.04 signed funded-runtime scenario pass on those exact bytes. The
  package remains unsigned by a production authority and unbound to any real
  network profile or genesis. No infrastructure inventory, production custodian
  key or independent operator roster was available in the development workspace.
- Issue #4 — P07/P08 real Internet NAT/relay/DCUtR and hostile-ingress evidence.
- Issue #5 — P09-P13 adversarial permissionless, public catalog/persistence, settlement and governance acceptance.
- Issue #6 — P14/P15 independently operated invited and permissionless Internet testnets, including the 30-day observation requirement.
- Issue #7 — P16-P18 independent security assessment, production release controls, deployment and end-user acceptance.
- Issue #8 — umbrella production-readiness tracker.

Old PR #13/#14 references are historical merged work, not active branches.

## Current source boundary

The source now contains both invited and permissionless public transport paths. Public modes use the pinned network profile, authenticated Noise/QUIC identities, bounded TCP/QUIC connections, DNS bootstrap, automatic UPnP mapping, AutoNAT, Circuit Relay v2 reservation recovery and DCUtR. Confirmed direct and active relay addresses are published through short-lived signed capabilities, allowing ordinary peers to retain identity while their VPN/interface address changes. Permissionless contributors do not use an operator-maintained contributor allowlist; storage/compute requests remain gated by fresh signed capability records and bounded queues/rate tables.

The governed rules-v3 reference settlement path includes finite funding, finalized provider starts, provider result publication, funded reviewer starts, independent recomputation, accept/reject reviewer votes, quorum review certificates, bounded signed challenges, funded adjudicator starts, independent phase-2 recomputation, quorum adjudication certificates, delayed payout/refund, conflicts, replay protection and conservation. Public operator tooling builds canonical review/challenge/adjudication transactions, submits transactions only to a loopback CometBFT RPC endpoint, distinguishes untrusted inclusion from finality, and reads spendable/final settlement status only through the durable light-client and authenticated application proofs.

The model registry policy is pinned by the public network profile. Registry, contributor, validator, reviewer/adjudicator and settlement roles remain separate.

The production topology has no mandatory project-operated or centralized service.
Bootstrap, relay, validator and finality-query functions are independently operated
peer roles; monitoring is operator-local and only sanitized campaign evidence is
optionally aggregated. Public reachability and a live validator quorum remain
availability requirements, not central authority.

These capabilities are candidates for the required public testnets. They are not evidence that the production contract has been satisfied.

## Gate-closing rules

P07/P08 require working real-Internet direct, NAT, relay and hostile-ingress evidence. Source support for UPnP/AutoNAT/Relay/DCUtR/DNS does not substitute for residential NAT tests, bootstrap/relay loss and recovery, malformed/slow/flood traffic, DHT spam and execution-abuse evidence.

P09-P13 require adversarial public evidence in addition to source behavior: Sybil/identity-farming and collusion exercises, model proposal/revocation propagation, multi-operator churn/custody, partition-safe settlement, reviewer/adjudicator independence, validator rotation/removal and governed upgrades.

P14 requires an independently operated invited Internet testnet with real residential and public/VPS networks and fresh operators. P15 then requires open permissionless joining with at least 20 independently operated hosts, at least three regions and at least 30 consecutive safe days. A material safety failure restarts that observation window. `scripts/validate-public-network-evidence.py` validates the manifest shape and numeric minimums; it intentionally cannot certify human/operator independence.

P16 requires independent security/release review, findings disposition, production signing-key custody/rotation/revocation, dependency/SBOM review, recovery and incident exercises and a disclosure process.

P17 requires the actual signed production release/profile, at least three independently administered bootstrap operators, at least two independently administered relay operators, independently administered validators, monitoring and recovery documentation.

P18 requires fresh-user GUI acceptance on the deployed network: install, join, allocate resources, discover peers/models, execute work, earn/spend only finalized public balances, restart/partition recovery, upgrade and uninstall.

Local containers, local VMs, self-controlled identities, generated operators, copied outputs, documentation or checkbox edits do not substitute for those requirements.

## Release sequence

1. Freeze a clean reviewed source commit only after the required repository and
   installed-candidate checks pass.
2. Produce one signed candidate release and one pinned invited-testnet profile; freeze both hashes for P14.
3. Run P14 with independent operators and retain raw host/network/recovery evidence.
4. Fix any material finding and issue a new frozen candidate/profile if required.
5. Open permissionless joining and begin P15 only after P14 acceptance.
6. Keep one continuous P15 evidence window for at least 30 days, 20 independent hosts and three regions; restart it after any material safety failure.
7. Complete P16 independent review/release controls on the exact production candidate.
8. Deploy the P17 production topology and profile.
9. Complete P18 fresh-user acceptance on that actual deployment.
