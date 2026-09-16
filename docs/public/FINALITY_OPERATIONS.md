# Finality operations

The network profile pins chain/application identity, checkpoint, protocol,
registry policy and two to eight finality/query sources. Sources never establish
the trust root. The daemon must compare independently obtained signed headers,
advance the durable verifier, verify application proofs against the finalized
root and atomically replace the owner-only snapshot.

Operational states are `finalized`, `pending`, `stale`, `unavailable` and
`conflict`. Stale/unavailable/conflicting state blocks new public authorization;
cached UI state is display-only. A conflict latch is retained across restart and
requires the reviewed recovery procedure—never delete it or choose the newest
source. Keep source TLS identities, timeouts and response limits monitored.
