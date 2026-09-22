# Public network security

Expose only role-required DAINet TCP/QUIC ports. Validator hosts may additionally
expose CometBFT P2P. Never expose the daemon Unix socket, ABCI socket, unrestricted
CometBFT RPC, management/debug endpoints or runtime worker sockets.

Apply short-lived per-address and per-prefix connection throttles for IPv4 and
IPv6, concurrent unauthenticated limits, handshake deadlines and bounded expiring
penalty tables. Avoid permanent bans based on one failure or treating IP addresses
as identities. Retain libp2p connection, request, frame, DHT, relay, queue,
artifact and bandwidth limits. Logs must omit keys, tokens, prompts and credentials.

Bootstrap and relay nodes are connectivity infrastructure, not authorities.
Signatures prove provenance, not operator independence or correct computation.
Report vulnerabilities through `SECURITY.md`; preserve incident evidence and
rotate compromised role keys through the governed process.

Public modes automatically attempt UPnP only for their configured libp2p TCP
and QUIC listeners. Disable public networking rather than relying on a local
firewall if the operator does not intend Internet ingress. Treat every mapped or
AutoNAT-confirmed address as a routing hint; authorization remains bound to the
authenticated peer identity and fresh signed capability. VPN changes may make a
router mapping unusable, in which case peers retain Circuit Relay fallback and
attempt DCUtR without rewriting identity or settlement trust. Never describe a
displayed UPnP mapping, AutoNAT result or relay reservation as independent
Internet evidence until it is tested from an unrelated network.
