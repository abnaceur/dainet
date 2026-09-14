# Operator runbook

Use a private network with explicit identity allowlists and a shared registry policy. Configure at least two bootstrap addresses on independent hosts when available. A bootstrap node supplies addresses; it has no scheduling or ledger authority. The verified transport profile accepts explicit private/loopback IPs. Public IP networking, relays and anonymous membership are outside this release's security gate.

## Bring a node online

Install the verified package following INSTALL.md. Record `dainet identity show --json`, exchange its public identity with the private operator group, then configure network addresses and the allowlist as in NETWORK.md. Configure the same genesis proposers/validators/quorum on each node. Keep private keys on their owners' hosts. Validate with `sudo dainet config validate`, restart `dainet`, and inspect `peer list --json` and `network status --json`.

Storage sharing and compute sharing are distinct. Set storage quota before fetching weights. For compute, install the isolated pinned runtime, enable the resource policy and explicitly opt in to compute sharing. Test owner-local inference before community execution. Full CPU support is verified; CUDA is opt-in and unverified. Unsupported fractional GPU reservations fail rather than pretending to enforce VRAM isolation.

Propose/import the generated supported fixture and obtain two independent validator decisions as in MODEL_ADMISSION.md. Synchronize admission and credit evidence before community requests. Validation contributors can earn initial units; an unfunded contributor can earn by serving a funded peer. Inspect `credits balance`, which always labels balances provisional. Never repair a balance by editing SQLite or deleting signed evidence.

Enable replication for specific admitted roots as in REPLICATION.md. After its first cycle, `model health ROOT --network` reports targets, live leases, archival claims and errors. Keep independent failure domains where possible. Domain labels are unverified assertions.

## Daily checks

Inspect `node status --json`, `network status --json`, `model health`, `job history`, `credits balance`, `credits receipts` and `reputation show`. The loopback authenticated `/metrics` endpoint exposes inference, accounting and replication counters. Check timestamps: health is a local view and can be stale after network failure. Logs are available through `journalctl -u dainet -u dainet-runtime` and omit prompts/output by default.

Use `node pause` before planned maintenance; it overrides new work and repair. Wait for active jobs to finish, or explicitly cancel them. An unexpected provider loss produces bounded failure or pre-output retry. Once streamed output has begun, a failed attempt ends explicitly. Completed pipeline stages can remain charged even when later stages fail. Resume with `node resume`.

## Recover and troubleshoot

- No peers: check matching private protocol version, identities, allowlists, private addresses and host firewall TCP/QUIC ports. Existing peers can recover from cached addresses without bootstrap.
- Model unavailable: check exact immutable root, independent admission, revocations, local chunks and signed provider inventory. Fetch can resume interrupted chunks. Hash failures never become healthy inventory.
- Repair stalled: inspect health error, admission, opted-in custodians, quota, pins, pause and bandwidth. A target cannot be met without enough eligible peers or surviving bytes. No software can reconstruct a final lost copy from its hash.
- Inference refused: inspect resource policy, runtime installation, exact adapter, admission, funding history and provider availability. Cold pipeline workers may need the documented 180-second controlled deadline.
- Credit divergence: reconcile with relevant peers. Missing history may restore balances. Signed conflict remains `DISPUTED`; all evidence stays available for review. No automated global dispute resolution is claimed.
- Crash: restart the service. Identity, chunks and signed journals persist; unfinished jobs fail and expired reservations are released. Inspect diagnostics before retrying.

## Backup, upgrade and removal

Pause, stop the daemon and runtime, and back up `/etc/dainet` plus all of `/var/lib/dainet` with ownership/modes preserved. Model cache is optional only if surviving replicas can restore it. Protect identity keys and API tokens. Do not run two live clones of an identity.

Install a verified newer package with configuration preservation. An active broker restarts; inactive brokers stay inactive. Test status and a local request afterward. Database versions reject unsupported newer schemas. Rollback requires a compatible package and matching backup; destructive migration is not automatic.

`dainet-uninstall` preserves state by default. `dainet-uninstall --purge` displays exact default paths and requires typed confirmation. Custom paths are retained. Review a redacted `node diagnostics` archive before sharing; no report is automatically uploaded.
