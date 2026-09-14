# Node architecture and execution flow

This document describes the accepted controlled M0–M10 POC. Accounting is provisional evidence reconciliation, with no global finality claim. Follow IMPLEMENTATION_STATUS.md for current acceptance evidence.

## Linux processes and authority

`dainetd` runs as the dedicated unprivileged `dainet` account. It owns identity, SQLite metadata/journals and the content store. `dainet` talks to its permission-protected Unix socket; root-only key operations delegate to the identity owner. The optional HTTP gateway binds to loopback and requires its generated bearer token. It exposes a deliberately narrow completion API and SSE streaming.

The separate runtime broker runs as root because it creates hardened transient systemd units. It accepts only the node UID or root on its Unix socket. The requester cannot supply a command, executable, filesystem path or Python module. The broker independently checks the fixed configuration, admitted model certificate, artifact hashes, device policy and resource budget before launching the shipped adapter.

Every inference worker runs as the separate `dainet-worker` account in its own transient unit. It receives only materialized verified model artifacts, bounded request bytes and its CPU/GPU allowance. The worker cannot read node keys, the full store or control configuration. CPU quotas, memory ceilings, task limits, deadlines, private filesystems and process cleanup are enforced by the Linux service manager. GPU access is opt-in; CPU execution is the verified VM baseline.

## Distributed state

A node's Ed25519 public key is its identity and derives the authenticated libp2p peer ID. TCP uses Noise and multiplexing; QUIC uses its authenticated encrypted transport. The private allowlist restricts which identities and addresses can participate. Bootstrap entries introduce peers; persisted discovered addresses and direct connections continue after bootstrap disappears.

The DHT carries short-lived signed capability/provider pointers. It does not carry model weights, balances or prompts. Peers exchange manifests, chunk ranges, signed registry records and work messages directly. Each receiving node enforces signature, canonical encoding, bounds, policy and freshness before acting. Self-reported capacity is advisory; execution rechecks actual local limits.

Immutable manifests commit to artifact and chunk hashes, ordered layout and Merkle root. Model identity is a content hash. Files live under the content store; SQLite holds inventory and lifecycle metadata. Downloads write bounded partial chunks, verify before atomic publication, and resume across interruption. Pins and leases protect active data from garbage collection. Model availability and cryptographic identity are distinct: a valid manifest may have missing weight chunks.

Registry records have their own durable signing domain and bind the exact model root and private network policy. A proposer cannot count as its own validator. Each node computes its own view from independent signed votes; no website or central database publishes admission. The POC has a configured validator/proposer set and explicit synchronization. That is controlled trust, not permissionless governance or globally instantaneous revocation.

## Whole-model request

The local API validates its supported fields and submits a bounded job. Local execution verifies local admission and resources, then enters the broker. Community execution selects eligible connected compute peers, requests signed offers, verifies their binding and price, accepts one expiring reservation and sends its prompt directly over the encrypted peer session.

The provider independently verifies the requester, model, offer and input commitment. Its normal isolated runtime executes the model. Bounded token-event polling carries output back to the requester, which streams it to the client. A completed provider signs a receipt committing to the exact output events, model, input, offer and units. The requester verifies those bindings and acknowledges the receipt. The local journal atomically records acknowledged work and job settlement. These are provisional work units; signatures are not proof of correct computation.

A retry can select another offer before output is emitted. After any visible output, a failure ends the stream explicitly. Failed unfinished work has no acknowledged charge. Owner pause, client disconnect, explicit signed cancellation, poll inactivity and deadlines release the worker. A crash preserves immutable receipts and reconciles unfinished local job state on restart. A lost final acknowledgment can leave the provider pending until signed evidence reconciliation exchanges it.

## Fixed pipeline request

The requester owns generation order and selects two distinct stage providers. Each token step obtains stage 1 embeddings/first-block activations and sends them to stage 2 for the remaining block, normalization and output token. Hybrid mode runs stage 1 locally. Neither remote stage requires the other's weight file. The broker materializes and the worker instantiates only the selected stage.

Each stage invocation has a signed request, offer, completed-unit receipt and deterministic child ID linked to the parent job. The parent sequences generated token IDs and validates activation dimensions. It emits token deltas only after the second stage completes. It creates no aggregate receipt that would charge the same work again.

This adapter recomputes context and starts a cold worker for every stage invocation. It demonstrates genuine separation of weights and computation, but startup costs dominate tiny-model latency. The controlled demo uses a 180-second owner deadline for two generated tokens. A failed later stage can leave earlier completed stages acknowledged and charged. Pipeline recovery does not silently restart or combine streams.

## Code boundaries

- `protocol` and `identity`: canonical signed objects and cryptographic keys.
- `p2p`: private authenticated discovery, connection policy and bounded peer RPC.
- `store`: immutable artifacts, verification, partial transfers, pins, leases and GC.
- `registry`: durable proposals/votes and local quorum evaluation.
- `resource-agent`: hardware observations and local policy validation.
- `scheduler`: work objects, replay handling and durable job/receipt transitions.
- `daemon`: subsystem composition, requester/provider execution, broker supervision and gateway.
- `api` and `cli`: strict configuration, local control and operator commands.
- `runtime/python`: fixed shipped model adapter and executable-free wire framing.
- `accounting`: local audit/replay state plus policy-bound provisional credits, custody evidence and reconciliation.

Future ledger implementations must preserve the scheduler/runtime boundary. A consensus or reputation subsystem may evaluate evidence and authorize budgets; it must not become a permanent central scheduler or change model content identity.

## Autonomous custody

The daemon runs an opt-in repair loop independently of scheduling and the gateway. Signed custody leases supply live inventory; bounded chunk fetches repair shortages. Configured validators issue sampled challenges and signed acknowledgments. The existing append-only credit journal projects capped storage rewards; the reputation engine separates persistence from execution correctness. No peer is a permanent repair coordinator. See REPLICATION.md for timing, storage bounds and trust limitations.
