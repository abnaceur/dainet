# Bootstrap operator

A bootstrap is an ordinary authenticated DAINet peer providing stable discovery.
It has no settlement, registry, validator or governance authority merely because
it is listed in a profile. Use a dedicated identity and host; never install
contributor or validator private keys there.

Expose only the configured DAINet TCP/QUIC listener ports. Keep the management
socket local, enable journald rotation, set conservative connection limits, and
publish both the peer ID and DNS/IP multiaddresses for profile review. At least
two bootstraps are pinned in candidate profiles. Test loss of each bootstrap while
existing peers continue operating. Identity rotation changes the profile and its
fingerprint and therefore requires a new reviewed candidate profile.
