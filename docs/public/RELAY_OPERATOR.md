# Relay operator

Relays run the existing libp2p Circuit Relay v2 service. Relay status grants no
governance or settlement authority. Use a dedicated identity and expose only the
pinned DAINet TCP/QUIC listener. Keep DCUtR enabled so clients attempt a direct
upgrade and retain relay fallback.

Reservation count, circuits per peer, circuit duration and relayed bytes remain
bounded by the daemon relay policy. Monitor churn, rejected reservations, active
circuits, bandwidth and file-descriptor use. Do not colocate contributor or
validator signing keys. Replacing a relay address or peer ID changes the reviewed
profile fingerprint.
