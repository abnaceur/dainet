# Persistent P18 execution plan

PUBLIC_PRODUCTION_CONTRACT.md remains authoritative. PUBLIC_IMPLEMENTATION_STATUS.md records accepted gates. A source-complete candidate is not a production public network; independent Internet, security and observation evidence remains mandatory.

## Current source boundary

The private Desktop19 baseline and installer/runtime work remain preserved. Public-network source has advanced materially beyond the older funded-verification queue:

- invited and permissionless public-testnet transport modes;
- authenticated TCP/QUIC, DNS bootstrap, Circuit Relay v2 and DCUtR with relay fallback;
- bounded peer/capability/rate state and hard block-list enforcement;
- public startup pinned to an exact reviewed network profile and model-registry policy;
- governed finite reference funding and role starts;
- provider result commitments;
- independently recomputed reviewer acceptance/rejection votes;
- review quorum certificates and canonical governed review transactions;
- signed review challenges;
- independently recomputed adjudicator acceptance/rejection votes;
- adjudication quorum certificates and canonical governed adjudication transactions;
- bounded loopback-only CometBFT transaction submission;
- durable finality verification from an externally authenticated checkpoint plus matching primary/independent-witness signed headers;
- finalized rules-v3 account/reservation/assignment/policy proof verification;
- atomically persisted owner-only, profile/genesis/account-bound finalized settlement snapshots;
- daemon management exposure that reports missing/stale/finalized public settlement state but never marks cached display state spendable;
- P14/P15 operator runbook and campaign evidence validation that preserves the distinction between evidence completeness and acceptance.
- current desktop/operator package extraction plus clean Ubuntu 22.04, Ubuntu
  24.04 and Debian 12 KVM installation/systemd/public-profile fail-closed funding
  checks, with deep trained-runtime and controlled funded-reference checks on
  Ubuntu 24.04.

This is a public-testnet candidate source boundary. It does not by itself accept P07-P18.

## Immediate queue

1. Keep daemon-owned finality retrieval, proof-bound funding, provider execution,
   evidence delivery and committee orchestration green under focused regression
   checks. Cached display snapshots and inclusion remain non-authoritative.
2. Run `scripts/test-controlled-decisions.sh` for every settlement/operator-tool
   change. Its local process evidence never substitutes for independent operators.
3. Keep main green under workspace build/test/clippy, source-credential, license
   and campaign-validator syntax gates. Migration safety must not be weakened.
4. Freeze one candidate package and public network profile for P14. Record exact source commit, package SHA-256, profile fingerprint, application genesis, registry policy, bootstrap/relay/finality-source set and runtime/model IDs.
5. Use `P14_P15_TESTNET_RUNBOOK.md` to recruit and enroll genuinely independent operators. Do not infer independence from IP addresses, host count, node IDs or key count. Operator enrollment and every daily record must remain bound to the frozen release/profile/genesis values.
6. Execute the P07/P08/P14 Internet scenarios on residential NAT and public/VPS hosts: direct TCP/QUIC, relay, DCUtR, DNS bootstrap, bootstrap/relay loss, restart/recovery, GUI onboarding, resource controls and hostile ingress.
7. Run governed provider -> review -> optional challenge -> adjudication -> finalized settlement using independent operators for the relevant roles. Preserve failed scenarios and rerun fixes; no copied local outputs count as independent work.
8. Start P15 only after the permissionless candidate/profile is frozen and P14 defects are dispositioned. Maintain >=20 independently operated hosts across >=3 regions for >=30 consecutive days. Any material safety failure or safety-boundary candidate change restarts the observation window.
9. Validate campaign-file completeness with `scripts/validate-public-testnet-evidence.py`; treat `p15_numeric_minimums_present` only as a numeric/file-continuity result requiring external independence/security review, never as acceptance.
10. Commission P16 independent security/release assessment, production signing-key custody/rotation/revocation, SBOM/dependency review, recovery/migration and incident exercises.
11. Prepare P17 production topology only after the preceding gates: >=3 independently administered bootstraps, >=2 independently administered relays, independent validators, signed packages/profile, monitoring, recovery and operator/user documentation.
12. Perform P18 fresh-user production acceptance through the GUI on the actual deployed network.

## P06 and desktop boundaries

The isolated GTX 1650 Ti CPU/GPU comparison and bounded resource probes remain useful evidence but do not establish a broad production GPU hardware claim. Installed GPU execution/device isolation and supported-hardware coverage remain their own acceptance work. Public launch must not depend on an unsupported GPU path; the reviewed CPU reference workload remains the current verification baseline unless a later candidate explicitly expands the supported hardware matrix.

The GUI must continue to show when no verified public profile or no fresh finalized settlement snapshot is available. Public account state must be explicit as unavailable/stale rather than silently falling back to private/provisional credits.

## P10/P11/P13 validation focus

The source already contains signed registry proposal/approval/rejection/revocation records, bounded durable registry storage, replication/churn repair mechanisms, evidence-based reputation and governed validator transitions. The remaining acceptance work is not to replace those systems blindly but to demonstrate their required behavior across independent operators:

- catalog proposal, admission, rejection and revocation propagation under partitions;
- bounded demand manipulation and replica/churn repair;
- stale/partitioned settlement explicitly unavailable for authorization;
- reputation based on admissible evidence without automatic governance authority;
- validator admission/removal/rotation and upgrade activation with independently verifiable finality.

Any source defect found during these scenarios is fixed and the affected evidence is rerun.

## External acceptance requirements

P07/P08 require real Internet and hostile-ingress evidence. P09-P13 require adversarial and multi-operator evidence. P14/P15 require independent operators and sustained observation. P16 requires independent review and operational key/incident controls. P17/P18 require the actual production deployment and fresh-user end-to-end acceptance.

Local containers, local VMs, self-controlled identities, generated operators, documentation, signatures, copied logs or CI runs cannot satisfy independence, Internet, security-review or time-based gates.

The project is complete only when P18 and every preceding gate have accepted evidence on the actual public network.
