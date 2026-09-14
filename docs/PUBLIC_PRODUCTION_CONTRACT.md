# Public network and Linux desktop production contract

Version 1, authorized by the owner's confirmation on 2026-09-13. This extends, and does not rewrite, the accepted M0–M10 contract in PROJECT_CONTRACT.md. Public network exposure and the Linux GUI are now in scope. The endpoint is an operational public production network; an application window, local multi-process demo, testnet or compilation does not satisfy it.

## Execution and honesty

Maintain PUBLIC_IMPLEMENTATION_STATUS.md and record decisions in public/DECISIONS.md. Preserve existing node keys, user configuration, journals and model IDs. Do not change the installed host service while developing release candidates. No invented peers, balances, throughput, audit results or public network endpoints. No production badge or public default profile before its release gate passes. Existing private operation must continue to work.

Implement the numbered delivery sequence below. Independent management/desktop foundations may proceed while public trust research is unresolved; settlement, permissionless rewards and public exposure may not bypass their dependencies. Every gate lists actual evidence and unresolved limitations. CI simulation cannot replace independent operators, independent review or an observation period. Those external gates remain incomplete until evidence exists. The owner has authorized this scope; routine implementation decisions do not require renewed approval. Monetary assets, purchasing infrastructure, sending messages to external people and destructive state migration are not implied.

## Required capabilities and product

Retain the original contract's Linux, Rust, P2P, cryptography, storage, ML, security, release and testing capabilities. Add native Linux desktop engineering, accessibility, privilege separation, NAT/relay operations, adversarial network testing, distributed settlement design and release incident operations. Native tools may supply capabilities; missing hardware or external verification is recorded, not simulated as success.

The app must have Overview, Models, Resources, Activity, Use AI, Peers and Settings. Core flows require no terminal or TOML editing. Resource allocation is explicit and locally enforced. Closing the app must offer a clear background contribution preference; tray pause/resume must follow desktop support. New installations start with contribution disabled. Initial runtime/model downloads show size, license, progress and failure/retry state. Model execution never enables remote Python code implicitly. Costs, verification level and privacy guarantees are visible before spending.

## Delivery gates

| Step | Deliverable | Acceptance evidence |
|---|---|---|
| P01 | Production contract, status, dependencies and measurable gates | Files present; old contract retained; environment and source inspected |
| P02 | Membership, Sybil, verification, settlement, disputes and governance architecture | Versioned interfaces and threat assumptions; explicit unresolved choices; no authority or reward enabled by an unreviewed assumption |
| P03 | Stable authenticated local management API | Real daemon status/config/resource/job/model/peer operations, bounded progress, clear restart semantics, stale-update rejection and no key reads by the GUI |
| P04 | Linux desktop app | Actual unprivileged GTK application with onboarding, resource editing, model/activity views, inference and pause; required flows exercised against actual daemon |
| P05 | Unified desktop/node/runtime installer | Clean Ubuntu 22.04/24.04 and Debian 12 installs; desktop launch; least-privilege access; upgrades preserve state; uninstall/purge semantics |
| P06 | Useful initial trained-model catalog | License-compatible pinned artifacts; actual useful CPU and supported GPU inference; measured limits; no arbitrary-architecture claim |
| P07 | Internet P2P connectivity | Multiple independent residential NATs, direct and relayed paths, bootstrap/relay failure recovery; no mandatory registry/scheduler API |
| P08 | Public ingress/runtime hardening | Bounded adversarial traffic and artifacts; exposed dependency issues addressed; abuse isolation and disclosure/response process |
| P09 | Permissionless participation | No mandatory contributor identity allowlist; demonstrated costs/limits against identity farming and collusion; no fabricated reputation/rewards |
| P10 | Public model admission/catalog | Independent proposal decisions, catalog retrieval, rejection/revocation propagation and partition semantics |
| P11 | Public persistence | Custody/independence evidence, bounded demand manipulation, archival policy and actual churn/partition repair |
| P12 | Verified contribution and settlement | Concurrent-spend/replay/fabricated-work/conflicting-history tests; partition-safe authorization; explicit finality and disputes |
| P13 | Reputation and governance | Admissible evidence, validator replacement, upgrade compatibility and review delays; no unilateral operator control |
| P14 | Invited Internet testnet | Independent hosts and operators, sustained operation, measured failures and fixes; GUI onboarding exercised |
| P15 | Permissionless testnet | Open joining and adversarial scenarios; at least 30 consecutive days of evidence on >=20 independently operated hosts across >=3 network regions; restart observation after material safety failure |
| P16 | Production security and release | Independent security assessment with disposition of findings, release-key custody/rotation, verified updates, migration/recovery and incident exercise |
| P17 | Public production deployment | Signed desktop installers and verified network profile; >=3 independently administered bootstrap operators and >=2 relay operators; deployed monitoring and user documentation |
| P18 | Final acceptance | New users install/join/allocate/earn/spend/discover/infer/recover/upgrade/uninstall through GUI; all gates above accepted on the actual public network |

Operational targets for public acceptance: successful clean desktop installation on all supported baselines; management interactions responsive within 2 seconds when idle; owner pause effective within 5 seconds; no double settlement in required adversarial cases; >=99% daily success for the catalog reference workload excluding explicit user cancellation and exhausted user budgets during the observation window. Publish cold/warm latency and resource consumption rather than claiming arbitrary-model speed. Report partitions and unavailable settlement explicitly; do not hide them by excluding failed nodes from metrics. Targets may only change transparently with recorded justification and owner approval.

## Focused tests only

Required tests cover security/authorization and accounting logic, management schema/atomic updates, real daemon integration, essential desktop onboarding/resource/pause/inference flows, clean installers/upgrades, actual CPU/GPU reference inference, NAT/relay connectivity, abuse bounds, settlement conflicts, and sustained recovery. Do not add exhaustive widget/screenshot tests or blanket coverage goals. Run affected checks after changes; external observation and review cannot be replaced by unit tests.

## Production blockers and release boundaries

A public package may be built before public infrastructure exists, but it must remain a candidate. The GUI must say when no verified public profile is configured. Compute participation, consensus voting, model approval and political authority are separate rights. Neither signed completion nor a BFT engine alone establishes honest work or Sybil resistance. Private POC credits cannot become final production balances by import. Any production genesis/migration must state exactly what, if anything, it accepts.

External infrastructure, independent operators, GPU hardware and independent reviewers are dependencies to be supplied or commissioned through a separately authorized process. Preparation of deployment artifacts and local verification continues while these dependencies are outstanding. The project is not complete until P18 passes.
