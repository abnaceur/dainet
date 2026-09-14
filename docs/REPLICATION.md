# Autonomous replication and custody — accepted controlled POC

Replication is opt-in storage work. Each node independently probes peers for configured, locally admitted model roots. Complete custodial copies complement the narrow stage-only compute providers. No repair scheduler or elected leader exists.

After `model sync ROOT PEERS` has retrieved a manifest and independent admission decisions, append this policy to `/etc/dainet/config.toml` on participating storage nodes:

```toml
[replication]
enabled = true
roots = ["blake3:REPLACE_WITH_ADMITTED_ROOT"]
minimum = 2
archival_minimum = 1
minimum_domains = 0
maximum = 3
interval_seconds = 15
lease_seconds = 120
max_cycle_bytes = 1048576
domain = "unknown"
```

The node also requires `[network].serve_storage=true` and the same registry policy as its peers. Restart after validating configuration. Compute sharing can remain disabled. Run `dainet model health ROOT --network` to see the local view; plain `model health ROOT` checks local chunk integrity. Pause/resume overrides repair as well as new inference. Configuration permits at most 16 roots, eight target copies, 64 private identities and 16 MiB per repair cycle. A cycle has a 30-second deadline. Existing bandwidth limits and the store quota apply. Interrupted transfers retain verified chunks and resumable partial offsets.

## Repair decisions

Live replicas require a connected authenticated peer and a signed complete-custody lease. A peer may advertise eligibility before possessing the whole model. Candidate order hashes the root and node identity. A pending shortage waits at least five seconds, plus rank-dependent delay and node jitter, before downloading. Every cycle rechecks supply. Races and partitions can create excess copies; the target cap limits desired replication, not independently pinned owner copies.

Each selected node downloads missing chunks from currently connected providers advertising that root. It verifies every completed chunk using the existing content store. A temporary local lease protects in-progress repair. Once complete, a signed short-lived custody lease protects the model from garbage collection. Leases expire without deleting history or forcing immediate eviction. Operators retain control of pins and `model gc`; automatic eviction of owner-pinned data is never implied.

Target = minimum + min(maximum − minimum, floor(distinct signed requesters in the previous five minutes / 2)). The local ledger supplies demand observations; two repeated requests from one identity count once. Global demand is not known. Authorized collusion can inflate it up to the cap. At least the minimum target remains when demand drops. Active copies also satisfy archival redundancy; `known_archival_leases` additionally includes unexpired previously observed offline commitments, which are claims rather than live availability. Offline commitments are never counted as live replicas. The archival minimum cannot exceed the active minimum.

`minimum_domains` records the desired diversity target (zero by default when unobservable). Candidate ranking prefers a new named domain over an already represented or unknown domain when repairing shortages. Health reports the target and observed labels; insufficient distinct eligible domains can leave that target unmet. Domain labels report operator-declared diversity. They cannot prove geography, separate data centers or independent ownership. `unknown` labels do not count toward observed diversity. Private operators should use independent hosts and fault domains; the POC does not claim resistance to correlated physical failure.

## Storage evidence and rewards

A configured validator with a locally verified chunk selects an unpredictable random offset after a custody lease has existed for at least ten seconds. The challenge binds the exact signed lease, chunk, offset and random nonce. The custodian signs up to 256 returned bytes. The validator compares them with its own verified chunk and signs an acknowledgment. That evidence covers both sampled persistence and the exact verified sample bytes transferred. Ordinary model downloads remain uncharged; the storage reward includes challenge bandwidth.

Evidence is bound to the registry policy, identities, signatures, chronology, commitments and bounded lease lifetime. One economic reward per root/custodian/hour is deduplicated across witnesses. Different signed scarcity amounts remain immutable evidence; projection takes the maximum observed amount for that hour, never their sum. Set digests include those variants, so reconciliation cannot falsely report agreement on differing amounts. The base reward is one provisional unit, plus at most two scarcity units reflecting the custodian's recent shortage observation. Validators challenge at most the target number of custodians per cycle. `credits receipts` reports storage evidence and verified bytes; `credits export` retains signed proof objects. Reconciliation uses the same bounded journal as inference. Storage evidence affects shard persistence and useful contribution, not model-output correctness.

A configured witness can lie and custodians can collude or fetch a challenged range elsewhere. This is sampled evidence and deterrence, not a proof of independent physical replication or trustless storage. Existing historical rewards remain after lease expiry because they acknowledge past work. The private trust policy and globally provisional accounting remain explicit.

Health and repair counters are local observations and restart from zero after daemon restart. Signed receipts and store leases persist. An unavailable root, pause, quota failure or cycle deadline appears in health with its timestamp. The accepted controlled demo establishes two live copies, stops a custodian/bootstrap node, recovers two live copies through peer repair, and verifies signed custody evidence.
