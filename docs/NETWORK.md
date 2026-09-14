# Private peer discovery — M3

Networking is opt-in. Existing configurations remain local-only. Add a `[network]` table with `listen`, `bootstrap`, and `allowlist` arrays. Configuration remains `mode="private"` and `sharing=false`. Only explicit loopback/private IPv4 or loopback/ULA IPv6 addresses are supported in this controlled POC; public endpoints and DNS addresses are rejected.

Each allowlist entry is an existing `ed25519:` node ID. `dainet identity show --json` additionally exposes the derived transport peer ID. Bootstrap entries are multiaddresses ending in `/p2p/PEER_ID`, and that peer must be allowlisted. Configure at least two independently operated bootstrap addresses for a real private deployment; the field accepts up to eight. Bootstrap introduces peers and has no ledger, registry or scheduler authority.

The service uses Noise-encrypted TCP/Yamux or authenticated QUIC, identify, ping, Kademlia and AutoNAT. Private-mode testing does not establish public NAT traversal or relay guarantees. Community relay deployment remains unverified. The default service permits IP socket families for opt-in private networking but does not start the network service without configuration.

Limits: at most 64 configured identities, four listeners, eight pending incoming/outgoing connections, 64 established connections, two connections per peer, 256 DHT records of at most 64 KiB, and 64 tracked queries with five-second deadlines. Dial attempts learned through routing updates have per-peer backoff. Live announcements refresh every five seconds and expire after 60 seconds in sender time, subject to the documented clock-skew allowance.

Capability records currently contain node ID, transport ID, listen addresses and disabled sharing. They do not claim GPU capacity or successful model execution. Received records must have a valid canonical M2 signature, an allowlisted issuer, matching key/identity, supported body and bounded TTL. Duplicate known records are handled idempotently; fresh ordered records are journaled before use. Records are pointers/metadata, never model bytes or balances.

Commands: `peer list --json`, `peer inspect PEER_ID`, `peer ban PEER_ID`, `peer unban PEER_ID`, and `network status --json`. Bans are local operator policy and persist across restart; they are not global reputation. Snapshots distinguish a connected transport from a fresh signed record. A zero latency value means no successful measurement yet.

Schema migration 2 adds outgoing sequence allocation, operator bans, and a bounded cache of authenticated addresses (256 total, four per peer, seven-day pruning on observation) without changing identities or removing history. Control protocol v2 increases the frame limit to 64 KiB and adds a network snapshot; old clients fail explicitly on a version mismatch. Signed envelope v1 and node identity remain unchanged.

The real three-daemon scenarios passed in CI for both transports; see evidence/M3-act.log. `tests/discovery-smoke.py` uses independent keys/directories, discovers two peers through a bootstrap peer, stops bootstrap, requires newer signed records in both directions, and verifies persistent ban controls plus reconnection from cached addresses. It runs once over TCP and once with QUIC-only listeners. This is local network integration evidence, not a global deployment claim.
