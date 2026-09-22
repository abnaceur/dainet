# Bootstrap operator

A bootstrap is an ordinary authenticated DAINet peer providing stable discovery.
It has no settlement, registry, validator or governance authority merely because
it is listed in a profile. Use a dedicated identity and host; never install
contributor or validator private keys there.

No project-operated bootstrap service is required. An independent operator may
run this role on an ordinary machine with a stable public-reachable TCP or QUIC
address. After peers discover one another, normal routing does not depend on the
bootstrap remaining online. Multiple independently operated bootstrap peers avoid
turning initial discovery into a single operational dependency.

Expose only the configured DAINet TCP/QUIC listener ports. Keep the management
socket local, enable journald rotation, set conservative connection limits, and
publish both the peer ID and DNS/IP multiaddresses for profile review. At least
two bootstraps are pinned in candidate profiles. Test loss of each bootstrap while
existing peers continue operating. Identity rotation changes the profile and its
fingerprint and therefore requires a new reviewed candidate profile.
