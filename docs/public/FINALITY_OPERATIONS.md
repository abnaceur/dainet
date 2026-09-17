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

## Query-source process

Each independently administered query operator runs `dainet-finality-source`
beside its own fully validating CometBFT/application instance. It binds only a
numeric loopback address and reads only loopback CometBFT RPC. For example:

```text
/usr/lib/dainet/operator/dainet-finality-source \
  127.0.0.1:8124 127.0.0.1:26657 CHECKPOINT_HEIGHT
```

Publish only `/finality/v1/` through a reviewed HTTPS reverse proxy with a valid
certificate, request/body limits, connection deadlines and no redirects. Do not
proxy arbitrary paths to CometBFT. ABCI, CometBFT RPC and the loopback source
listener remain firewalled from the Internet.

The daemon requests one explicit successor height at a time. A response contains
the profile-pinned checkpoint light block, the requested light block, and the
committed application account proof for the preceding state height. The source
does not select trust roots: the client checks the checkpoint, independently
compares candidate headers, advances its durable verifier, and verifies the proof.
The source refuses incomplete or oversized validator sets and bounds all local
RPC responses. Reservation/assignment/policy views remain additive to this base
account response; absent views cannot authorize work or spending.
