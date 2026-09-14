# Configuration v1 — implemented M1 subset

All six fields are required. Unknown keys and duplicate keys are errors. Validate without starting the service using `dainet --config PATH config validate`.

| Field | Meaning |
| --- | --- |
| schema_version | Must be 1 |
| mode | Must be `private` in M1 |
| sharing | Must be false in M1 |
| data_dir | Absolute, non-root private directory; default `/var/lib/dainet` |
| cache_dir | Absolute, non-root private directory; default `/var/cache/dainet/models` |
| socket_path | Absolute Unix socket path, at most 100 bytes; default `/run/dainet/control.sock` |

Parent traversal and symlinked runtime paths are rejected. Data/cache/socket directories must be owned by the daemon user with mode 0700. Configuration files are limited to 16 KiB and cannot themselves be symlinks. No secrets are required in M1. Configuration changes take effect on service restart. Initialization creates a new config atomically and fails if one already exists.

User mode derives defaults from HOME and XDG_DATA_HOME, XDG_CACHE_HOME, and XDG_RUNTIME_DIR. Override the configuration file location explicitly with `--config PATH`; the CLI otherwise uses `/etc/dainet/config.toml`. CPU/GPU/storage/bandwidth and scheduling policies are M5 requirements, not silently accepted options today.

## M5 resource policy (under verification)

`[resources]` is opt-in (`enabled=false`). `dainet resource show` prints the full effective policy as JSON; `dainet resource hardware` reports local observations. `dainet resource set FIELD JSON_VALUE` validates and atomically saves a single policy field. For the system configuration, root restarts active services after saving; custom configurations require an explicit daemon restart. A restart cancels active work. CPU percentage is per configured core; RAM is an aggregate hard worker allowance with a separate free-RAM reserve. The reference supervisor runs at most one job even if a larger concurrency ceiling is configured.

Schedules are UTC daily intervals such as `["08:00-18:00"]`; midnight-spanning schedules must use two intervals. Idle detection uses systemd login-session hints and fails closed when requested but unavailable. Battery detection uses observable Linux power-supply state. NVIDIA temperature checks require working `nvidia-smi`. See [runtime installation and limitations](RUNTIME.md) before enabling a GPU.

M9 adds optional `[reputation]` thresholds: `reliable_completions=4`, `custodian_proofs=3`, `proposer_contribution_units=0`, `validator_agreements=0`. Zero proposer/validator thresholds permit the configured genesis roles to bootstrap. Increasing a threshold requires synchronized prior evidence; it does not replace the registry allowlist or quorum. Thresholds are integers from zero through one million. The credit ledger is enabled when a registry policy is configured, bound to that policy, and never accepts unsigned balance settings or a manual faucet.

## Replication

The optional `[replication]` table defaults to disabled, empty roots, minimum=2, archival_minimum=1, maximum=3, interval_seconds=15, lease_seconds=120, max_cycle_bytes=1048576, domain="unknown". It requires a registry and storage sharing when enabled. See [replication policy](REPLICATION.md) for exact limits, demand adjustment, lease/challenge semantics and unverified domain labels. Existing owner pins and byte quotas remain authoritative.
