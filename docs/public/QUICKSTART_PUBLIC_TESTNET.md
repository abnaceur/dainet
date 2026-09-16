# Public Testnet Candidate quickstart

This flow is for a **Public Testnet Candidate**, not production. Obtain the `.deb`,
checksum, signature, signing key and reviewed `network-profile.json` from the
testnet coordinator through authenticated channels. Verify all hashes and compare
the profile fingerprint out of band before installation.

1. Install the signed package using `dist/install.py`; normal upgrades preserve
   `/etc/dainet`, `/var/lib/dainet` and `/var/cache/dainet`.
2. Open DAINet from the desktop launcher. Import the reviewed profile in Settings,
   compare its fingerprint, and leave contribution disabled initially.
3. Confirm Network shows the intended mode, profile fingerprint, bootstraps,
   relays and finality state. `unavailable`, `stale` or `conflict` must never be
   interpreted as a zero balance or spending authority.
4. Select accepted models only. Configure CPU, memory, GPU, storage and bandwidth
   limits in Resources, then explicitly enable the contribution classes wanted.
5. Use Activity and Credits to distinguish private credits, pending public work,
   reserved public credit and finalized public balances.

No account registration, contributor allowlist or faucet is required in the
permissionless-testnet profile. Invalid, unpinned or production profiles fail
closed. The checked-in example profile uses `.invalid` names and cannot be joined.

Operators may validate a configuration with `dainet config validate` and inspect
the daemon with `dainet node status --json`. Do not expose the Unix control socket.
