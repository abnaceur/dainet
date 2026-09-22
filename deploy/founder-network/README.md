# Founder-operated public-network candidate

This deployment runs four equal-power CometBFT validators and four DAInet peers
on one Linux host. All four peers are bootstraps and finality sources; peers one
and two also provide Circuit Relay v2. It contains no required HTTP service or
central coordinator. Consensus RPC stays on numeric loopback addresses.

This topology is a practical seed network, not production acceptance. A single
host/operator remains one failure and governance domain. Public ingress also
requires TCP forwarding/firewall rules for the advertised DAInet ports
`30401`–`30404`. Replace the founder identities with independently controlled
operators before claiming P14/P17.

Provisioning is intentionally one-shot and refuses an existing state directory:

```sh
python3 scripts/provision-founder-network.py \
  --advertise-ip 203.0.113.10 \
  --lan-ip 192.168.1.10
```

The default state is `.dainet-founder/`, which is ignored by Git and contains
private validator, governance, node and profile-signing material. Back it up as
sensitive data. `deployment-report.json` records exact roles, addresses, hashes,
and the acceptance limitations. Use `docker compose` with `FOUNDER_STATE`,
`FOUNDER_UID`, and `FOUNDER_GID` from that report for later lifecycle operations.

After a clean candidate package is built and signed, create the allowlisted,
secret-free peer onboarding artifact with:

```sh
python3 scripts/bundle-founder-onboarding.py \
  --package dist/dainet_VERSION_amd64.deb
```

The command verifies the profile signature, profile/report pin, clean package
source, package checksum and package signature before writing a deterministic
archive plus checksum. Sign that outer checksum with `scripts/sign-release.sh`
before distribution so the joining guide and fresh-peer configuration are also
authenticated. Publishing the archive does not make the advertised ingress
reachable or turn founder key custody into production custody; those checks
remain external.
