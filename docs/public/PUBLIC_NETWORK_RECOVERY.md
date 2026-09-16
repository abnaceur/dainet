# Public network recovery

Pause contribution before recovery. Preserve identity, profile, databases,
conflict evidence and logs. Verify package and profile fingerprints before any
restart. Restore application/consensus snapshots only when their roots and
validator transitions verify from the pinned checkpoint.

Do not reset finality to a peer-selected head, import private/testnet balances,
delete disputes, reuse copied validator keys or clear replay state. A finality
conflict requires independent incident review and an explicitly distributed new
checkpoint/profile when recovery policy authorizes one. Normal uninstall retains
data; only explicit purge removes the displayed DAINet paths.
