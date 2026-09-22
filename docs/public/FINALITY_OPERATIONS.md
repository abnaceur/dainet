# Finality operations

The network profile pins chain/application identity, checkpoint, protocol,
registry policy and two to eight finality/query sources. Sources never establish
the trust root. The daemon must compare independently obtained signed headers,
advance the durable verifier, verify application proofs against the finalized
root and atomically replace the owner-only snapshot.

Each source is operated beside an independent validating peer. It is not a central
ledger API: clients require matching signed consensus data and verify the header
chain and application proofs locally. No single source can authorize balances,
funding or work, and loss of the sources makes fresh authorization unavailable
rather than transferring authority to another service.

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

## Funding submission lifecycle

Public configurations that submit funding set `consensus_rpc` to a numeric
loopback CometBFT RPC address such as `127.0.0.1:26657`. Remote addresses and this
field in private mode are rejected. The daemon records `submitted`, verifies the
returned transaction hash and records consensus-reported `included`; neither is
finality. The status becomes `finalized` only when a later finality cycle verifies
the matching reservation proof. A timeout is retained as `pending` because the
transaction may have reached consensus. Reconcile it by transaction hash rather
than constructing a new intent at the already reserved sequence.

After a query-source restart, retained historical application proofs may not yet
cover a lagging daemon. The source still returns the requested signed light block
without proofs, allowing adjacent durable catch-up while the daemon reports
unavailable and rejects authorization. Normal finalized state resumes only when
valid account, assignment and policy proofs are available again.
