# Public network readiness tracker

This file maps the production contract's remaining public-network gates to the GitHub work that must supply implementation and real evidence. It is intentionally stricter than a feature checklist: a source change cannot close an external gate.

## Active work

- PR #3 — explicit application public-testnet mode and pinned network-profile trust boundary.
- Issue #4 — P07/P08 Internet NAT, Circuit Relay v2, DCUtR, DNS bootstrap and hostile-ingress evidence.
- Issue #5 — P09-P13 permissionless contributor admission, public catalog/persistence, settlement, reputation and governance.
- Issue #6 — P14/P15 independently operated invited and permissionless Internet testnets, including the 30-day observation requirement.
- Issue #7 — P16-P18 independent security assessment, production release controls, deployment and end-user acceptance.
- Issue #8 — umbrella production-readiness tracker.

## Current claim boundary

The source supports a candidate **invited public Internet testnet** using explicit public IPv4/IPv6 TCP or QUIC endpoints, authenticated peer identities and an invited allowlist. PR #3 additionally requires the application mode to match the network mode and requires an operator-pinned network profile before Internet startup.

This is not yet a permissionless public network. It is not a production settlement network. It must not be marketed as production-ready until the contract's P07-P18 gates are accepted with actual evidence.

## Gate-closing rules

P07/P08 require working real-Internet direct, NAT, relay and hostile-ingress evidence. P09-P13 require permissionless participation plus reviewed final public authorization, verification, settlement, dispute and governance behavior. P14/P15 require independent operators and sustained real-network observation. P16 requires independent review and production key/incident controls. P17/P18 require an actual deployed network and fresh-user end-to-end acceptance.

Local containers, local VMs, self-controlled identities, generated operators, copied outputs, documentation or checkbox edits do not substitute for those requirements.

## Phase 3 source boundary

Phase 3 adds DNS bootstrap resolution under the pinned profile, Circuit Relay v2 client/server plumbing, DCUtR direct-upgrade behaviour, hard block-list enforcement, and a permissionless contributor transport mode with bounded capability/rate tables. These are source capabilities only. P07/P08 still require real NAT/relay/hostile-traffic evidence; P09 still requires adversarial identity-farming/collusion evidence before acceptance.
