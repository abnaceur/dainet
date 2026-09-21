# Linux installation — controlled POC and public candidate

Target: Ubuntu 22.04/24.04 and Debian 12 on x86_64 with systemd. The node provides persistent identity, opt-in private peer discovery, verified model storage and isolated inference. Sharing and execution are disabled by default. The pinned reference runtime is installed separately; see [runtime setup](RUNTIME.md). ARM packages are not verified.

Build from this checkout with the pinned development container, then run `python3 scripts/build-deb.py`. The binaries must first be built using `cargo build --release --locked --target x86_64-unknown-linux-musl` inside that container. A duly authorized release custodian signs the already verified package checksum using a full fingerprint: `scripts/sign-release.sh dist/dainet_0.1.0~m10_amd64.deb FULL_40_CHARACTER_FINGERPRINT`. Consumers can recheck the artifact, checksum and exact signer with `scripts/verify-release.sh PACKAGE PACKAGE.sha256.asc TRUSTED_FULL_FINGERPRINT`. Local use of these scripts is not production key-custody evidence.

Download the package, its `.sha256` and `.sha256.asc` files, and `install.py`. Obtain a trusted binary OpenPGP keyring through an independent channel. Review the installer before running:

```sh
sudo python3 install.py ./dainet_0.1.0~m10_amd64.deb --version '0.1.0~m10' --keyring /path/to/trusted-release.gpg
sudo systemctl status dainet
sudo -u dainet dainet node status --json
```

A locally generated development key verifies only your own build; no public release authority has been established. An unsigned package is not a verified release. Builds also include dependency SBOM and source/build metadata. Third-party notices accompany release artifacts before acceptance.

Package installation creates the unprivileged `dainet` account and private directories, validates `/etc/dainet/config.toml`, then enables and starts the service. It does not modify kernel drivers or the system Python environment. API access is through `/run/dainet/control.sock`, mode 0600. Use `sudo -u dainet` for service control commands. The daemon refuses to run as root.

To initialize development user mode, choose a new config directory owned by you:

```sh
./target/debug/dainet --config "$HOME/.config/dainet/config.toml" init --user
./target/debug/dainetd --config "$HOME/.config/dainet/config.toml"
./target/debug/dainet --config "$HOME/.config/dainet/config.toml" node status --json
```

The parent config directory must have mode 0700. `init` never overwrites existing config. Identity is initialized atomically on first startup or user initialization. See IDENTITY.md for backup and permissions. Config validation rejects unknown fields, unsupported versions, unpinned or inconsistent public profiles, inconsistent sharing policies, and unsafe paths. Public-testnet and production-capability configurations require their exact reviewed profile and do not ship as defaults. Installing a candidate package does not join or authorize a public network.

Upgrade with the same verified installer command and the exact new version. The installer preserves existing configuration using dpkg conffile semantics, and preserves state/cache. M2 creates schema 1; M3 migrates non-destructively to schema 2 for outgoing sequences, bans and cached peer addresses. Stop the service before a filesystem backup and copy the entire state directory. For rollback, stop the service and explicitly install a verified prior package; never downgrade across an incompatible future data migration without that version's migration instructions.

```sh
sudo dainet-uninstall          # software removal; data/config preserved
sudo dainet-uninstall --purge  # displays exact default paths and requires typed confirmation
```

Purge targets only `/etc/dainet`, `/var/lib/dainet`, and `/var/cache/dainet`. Custom paths and the service account are retained. Direct `dpkg --purge dainet` preserves state/cache; use the explicit helper for confirmed data removal. Back up config and state before any purge.

Logs: `journalctl -u dainet --since '10 minutes ago'`. Health failures: check config with `dainet config validate`, directory ownership, and the journal. The node daemon retains private devices. Optional GPU access belongs to the separate restricted runtime service; follow the runtime installer instructions instead of weakening the node service.

An upgrade restarts an already-active runtime broker before restarting the node. It does not enable an inactive runtime service. Active jobs can be interrupted by upgrade; pause new submissions and let work finish before installing a new package. Identity, configuration and model data are preserved. The runtime upgrade gate checks broker process replacement and actual post-upgrade inference.

When the packaged runtime lockfile changes, rerun `sudo dainet-install-runtime` (or its offline/CUDA profile) to create and select the new hash-versioned environment. Merely upgrading the base package does not download runtime dependencies. M10 updates setuptools to 83.0.0 and restricts configuration passed to the fixed GPT-2 backend. Review SECURITY_REVIEW.md before using the runtime outside the demonstrated private profile.

Desktop-candidate online installation refreshes APT metadata after verifying the package, so GTK/Polkit dependencies can be resolved on minimal hosts. `--offline` skips that refresh and forbids dependency downloads; required packages must already be installed or cached. It does not bypass signature, checksum or platform checks.


The trained desktop candidate also uses `/var/cache/dainet-runtime` for disposable
runtime copies. Uninstall preserves it. Explicit purge lists this exact path
alongside the existing default application paths before confirmation. User model
downloads under `~/.cache/dainet/catalog` are preserved; they are not purge targets.

Offline installation stages the signature-verified local package in APT's archive
cache before invoking `--no-download`. This avoids APT's local-file pathname error.
An existing identical archive is preserved; a conflicting archive or symlink is
rejected without replacement. Only a newly created staging entry is removed on
completion. Dependencies must already be installed or present in the APT cache.
This correction is newer than the immutable Desktop19 candidate bundle.
