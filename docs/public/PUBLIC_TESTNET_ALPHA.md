# DAINet Public Testnet Alpha

Status: implementation candidate for an **invited Internet testnet**. This is not the permissionless P15 network and is not production P17/P18.

## Purpose

This increment creates a deliberate boundary between the accepted private POC and real Internet transport testing. It allows the existing authenticated, allowlisted P2P protocol to bind and dial explicit public IPv4/IPv6 addresses while preserving the existing identity, resource, registry, accounting and runtime trust assumptions.

It exists to gather P07/P14 evidence on real independent networks before contributor admission is opened.

## Configuration boundary

Public Internet testing requires an explicit top-level mode, matching P2P mode and a fingerprint-pinned network profile. A private configuration cannot silently enable Internet networking, and a public-testnet configuration cannot fall back to private P2P semantics.

```toml
mode = "public-testnet"
sharing = false
trusted_profile_fingerprint = "<64-lowercase-hex-blake3>"

[network]
mode = "public-testnet"
serve_storage = false
serve_compute = false
listen = ["/ip4/0.0.0.0/tcp/30333", "/ip4/0.0.0.0/udp/30334/quic-v1"]
bootstrap = ["/ip4/203.0.113.10/tcp/30333/p2p/BOOTSTRAP_PEER_ID"]
allowlist = ["ed25519:..."]

[network_profile]
schema_version = 1
kind = "invited-testnet"
network_id = "dainet-alpha"
genesis_hash = "<64-lowercase-hex>"
trusted_checkpoint = "<64-lowercase-hex>"
protocol = "/dainet/identify/6"
bootstrap = ["/ip4/203.0.113.10/tcp/30333/p2p/BOOTSTRAP_PEER_ID"]
relays = []
```

The profile fingerprint is BLAKE3 over the canonical JSON serialization of the validated profile. Changing the network ID, genesis, checkpoint, bootstrap set, relay set or protocol therefore changes the fingerprint and prevents startup until the operator explicitly trusts the new fingerprint.

The configured bootstrap list must exactly match the trusted profile. Relay entries are represented in the profile schema but are currently rejected at startup until relay transport support is integrated; this prevents configuration from claiming a relay path that the node cannot actually use.

`public-testnet` deliberately keeps the contributor allowlist. This is an invited testnet safety boundary, not the permissionless contributor design.

Private mode behavior is unchanged: public addresses remain rejected and public trust-profile fields are forbidden. Existing private configurations remain `mode = "private"` and either omit `[network]` or use `network.mode = "private"`.

## Address policy

Public-testnet listeners may use explicit IPv4 or IPv6 TCP and QUIC multiaddresses. Wildcard listener addresses are accepted. Dial/bootstrap addresses must be concrete and cannot be unspecified, multicast or IPv4 broadcast addresses.

DNS multiaddresses are intentionally not enabled in this increment. DNS bootstrap requires a reviewed resolver and bootstrap-authentication boundary so that routing convenience cannot be confused with network trust. The pinned network profile is the authority boundary; bootstrap endpoints remain routing hints.

## Security properties retained

- Noise-authenticated TCP/Yamux and authenticated QUIC remain the transports.
- Every invited peer still maps to the existing Ed25519 node identity.
- Bootstrap peers must be present in the invited allowlist.
- Existing connection, DHT, transfer, request and bandwidth limits remain active.
- Capability records remain signed, bounded and short-lived.
- Local bans remain persistent operator policy.
- Public-testnet transport does not grant validator, model-admission, settlement or governance authority.
- Public-testnet transport does not convert private provisional credits into public balances.
- The top-level configuration and P2P mode must agree before the daemon can start.
- The network profile must validate and match its locally trusted fingerprint before startup.

## Required deployment evidence before P14 can pass

The source change alone is not P14 acceptance. Run the same candidate across independently operated hosts and retain evidence for:

1. At least three independently administered bootstrap operators.
2. At least two independently administered relay operators once relay support is integrated.
3. Multiple residential NATs plus VPS/public-IP hosts.
4. TCP and QUIC direct paths across real ISPs.
5. Bootstrap loss and recovery without loss of established peer operation.
6. Bounded malformed/hostile traffic tests against the public listeners.
7. No private key, prompt, model secret or unredacted diagnostic leakage.
8. Explicit confirmation that no public credit settlement or production profile is enabled.

## Still required for permissionless public networking

This increment does **not** complete P07-P18. The following remain blockers:

- circuit relay deployment and client relay reservations;
- hole punching / DCUtR and demonstrated NAT traversal;
- DNS bootstrap under the authenticated profile boundary;
- permissionless contributor admission and Sybil/abuse controls;
- public model catalog/admission/revocation propagation;
- public persistence/churn evidence;
- finalized work verification, settlement and disputes;
- validator/governance production lifecycle;
- independent security assessment and production release-key custody;
- P15 30-day observation on at least 20 independently operated hosts across at least three regions.

Do not describe this candidate as a public production network. The first acceptable claim after real Internet evidence is **invited public testnet**.
