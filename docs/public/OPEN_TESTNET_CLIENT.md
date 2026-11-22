# DAInet open-testnet client

This Linux desktop candidate runs on Ubuntu 22.04, Ubuntu 24.04 and Debian 12 with systemd on x86-64. On a fresh install the node starts in private mode with sharing off.

## Install

Compare the SHA-256 of the downloaded archive with the digest supplied by the release publisher through a trusted channel before extracting it. In the extracted directory, compare the public key fingerprint with the one supplied by the publisher. Use the following commands once both values match.

```sh
gpg --show-keys --fingerprint development-release.gpg
gpgv --keyring "$PWD/development-release.gpg" '{package}.sha256.asc' '{package}.sha256'
sha256sum -c '{package}.sha256'
sudo python3 install.py './{package}' --version '{version}' --keyring "$PWD/development-release.gpg"
dainet-desktop
```

Run the desktop app as your usual user. **Connect to node** requests local administrator authorization to manage the system service. Local startup and resource settings are available before joining a network.

## Join an open network

Download the network operator's current `desktop-join.json` and verify its public profile fingerprint through an independently authenticated channel. The same bundle works for every participant. You can create your identity after the operator publishes it.

1. In **Settings**, choose **Join a peer network candidate…** and select the bundle.
2. Enter the verified fingerprint and confirm that the preview shows **permissionless-testnet**.
3. Apply the settings and restart the node when prompted. Open **Peers** to check for a connection.

The fingerprint identifies the network. You do not need an invitation, a pre-funded account, or a validator role to join. You control whether your node shares resources. Operators starting an open network can use the included `OPERATOR_GENESIS.md`.
