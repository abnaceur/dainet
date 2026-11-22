# Operating the open preview network

The public download page and the signed join profile are hosted on the operator-selected server. The network ID is `dainet-open-testnet-1`. All four equally weighted validators belong to one operator. Genesis allocated one test credit to the registry proposer. There are no automatic grants, public model admissions or enabled compute workers.

- [Download and installation](https://dainet.187-53-128-171.sslip.io/)
- [Current signed network profile](https://dainet.187-53-128-171.sslip.io/network/current/)
- [Checkpoint publisher authorization](https://dainet.187-53-128-171.sslip.io/network-authority.json)

The service account is `dainet-open`. Four CometBFT engines and their application adapters run on loopback. DAInet peers listen publicly on TCP and UDP 30401–30404. All twelve services share the systemd slice `dainet-open.slice`, capped at 1500 MiB RAM and zero swap. The static HTTPS origin is a separate read-only container capped at 32 MiB behind the server’s existing reverse proxy.

The operator scripts live in `/opt/dainet-open/sbin`. Public files live in `/srv/dainet-downloads`. Private identities, journals and genesis state live in `/var/lib/dainet-open`. Keep consistent private backups of these directories, the checkpoint signing authority under `/opt/dainet-open/checkpoint-signing` and the systemd units. Restoring a stale validator signing state while its original instance runs risks double signing.

The checkpoint timer checks every five minutes so fresh clients can start close to the head. Each issued profile has a 30-day trust period. Existing clients keep the pin selected by their owner. Immutable height-specific join files remain available under `/network/HEIGHT/`. Check the status of the network with the following commands on the server.

```sh
systemctl list-units 'dainet-open-*@*.service'
systemctl show dainet-open.slice -p MemoryCurrent -p MemoryMax
systemctl list-timers dainet-open-checkpoint.timer
journalctl -u dainet-open-checkpoint.service -n 20
```

The preview release signing key has fingerprint `CF7A873EBECCDAFD70B3D09CC0A728F1C267C595` and expires December 22, 2026. Renew the release signature and public key distribution before expiry. The signing home remains on the release workstation under `~/.local/share/dainet-open-testnet-candidate-signing`. The server checkpoint key has fingerprint `F0947DE545BFDEE61FD097C9399AFB7BBF819837`. Authenticate its delegation against the release key. A production release requires separate custody.
