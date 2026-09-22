# Finality operations

The network profile pins chain/application identity, checkpoint, protocol,
registry policy and two to eight finality/query peer identities. Peers never establish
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
source. Keep peer identities, connectivity, timeouts and response limits monitored.

## Query-peer process

Each independently administered query operator runs `dainetd` beside its own
fully validating CometBFT/application instance. The schema-2 profile lists that
daemon's Ed25519 node ID in `finality_peers` and includes a matching reachable
bootstrap multiaddress. The daemon exposes `/dainet/finality/1` only through its
ordinary authenticated libp2p listeners and reads CometBFT only through the
numeric-loopback `consensus_rpc` configuration.

Do not publish CometBFT RPC or ABCI. The peer protocol has separate 16 KiB query
and 1 MiB bundle limits, fixed request deadlines, at most eight concurrent
outbound queries, at most four bundle workers and the shared bounded per-peer
rate table. Upstream failures produce only a stable unavailable result; internal
RPC details are not sent to remote peers. The packaged `dainet-finality-source`
HTTP helper is retained only for schema-1 non-production compatibility and local
diagnostics. It is not part of a production topology and needs no public reverse
proxy.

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

After a query-peer restart, retained historical application proofs may not yet
cover a lagging daemon. The peer still returns the requested signed light block
without proofs, allowing adjacent durable catch-up while the daemon reports
unavailable and rejects authorization. Normal finalized state resumes only when
valid account, assignment and policy proofs are available again.
