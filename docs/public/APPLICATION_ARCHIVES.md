# Application replay archives

Candidate source, 2026-11-06. These commands recover the governed application
journal. They do not recover a validator's signing state, reset a client pin,
extend an expired trust period, or establish a production network.

The governed journal migrates its local storage after replaying and checking the
old history. It preserves the exact consensus state and roots. Compaction keeps
two bounded replay segments and their starting checkpoints. The default active
window is 100,000 blocks with the existing payload byte budget. Operators may
choose a smaller local window:

```sh
dainet-consensus-adapter --reference --retained-blocks 4096 GENESIS JOURNAL SOCKET
```

The allowed range is 64–100,000. This is a local storage setting, not a change to
genesis or transaction rules. `dainet-public-bootstrap status GENESIS JOURNAL`
reports the durable oldest retained height, active checkpoint height and retained
active payload bytes. Historical queries below the durable floor may be
unavailable. SQLite reuses freed pages; physical disk use also includes the other
segment, checkpoints, indexes and the write-ahead log.

Keep audit archives outside the live database before their required history ages
out. An archive contains only the currently retained segments and checkpoints;
it cannot reconstruct transaction payloads already discarded. Choose an archive
cadence that gives overlapping history, and retain the original genesis and
independently authenticated successor headers. The chained audit digest commits
to retired payloads but is not a replacement for those bytes.

Create an owner-only directory and export to a new filename:

```sh
mkdir -m 700 archives
dainet-public-bootstrap archive-export GENESIS JOURNAL archives/window.archive
```

Export uses a consistent read transaction and refuses a stale in-memory head.
Retry after reopening if the live writer advanced during opening. The result
reports the application height, root, retained floor and archive digest. An export
can contain public accounting and work metadata; keep it private unless sharing
that data is intended.

Obtain the expected application height/root through the network's independently
authenticated consensus procedure. For CometBFT, the application root at height
H is committed by the successor header H+1. Values printed by the archive or an
unverified endpoint are not an independent trust source. Then verify or restore:

```sh
dainet-public-bootstrap archive-verify GENESIS archives/window.archive HEIGHT ROOT_HEX
dainet-public-bootstrap archive-restore GENESIS archives/window.archive HEIGHT ROOT_HEX archives/recovered.db
```

Recovery checks canonical snapshots, every retained ordered block and resulting
root, byte/count bounds, checkpoint continuity, the audit chain and the complete
stream checksum. It rejects trailing data and a different genesis or terminal
root. The destination must not exist; output parents must be private and owned by
the invoking user. Inputs must be regular files rather than links or pipes.
Restoration uses a temporary journal, rolls back rejected input, checkpoints its
WAL, reopens and verifies it, then publishes without overwriting another file.

The recovered database is for offline inspection and a separately coordinated
node recovery. Do not replace a running validator database independently of its
consensus engine state or discard its anti-double-sign records. No command here
changes installed services or keys. Preserve the original database and client
trust journals. Expired client trust recovery and safe retirement of signed work,
accounts and reservations remain separate development work.
