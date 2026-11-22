# Start a network with separate validator operators

The public operator package places the preparation utilities in `/usr/lib/dainet/operator`. Put that directory on your command search path. Validator operators also need the project's pinned CometBFT v0.38.25 binary. The source build helper is `scripts/build-consensus-engine.py`. Use an unprivileged account and a new private state directory on each host.

## Enroll and agree on genesis

1. Each validator initializes its own fresh CometBFT home with `cometbft init --home "$COMET_HOME"`. Initialize a fresh DAInet node with `dainet --config "$PRIVATE_CONFIG" init --user`. Run enrollment as the owner of those identities. Reserve the advertised ports and configure inbound connectivity on that host.
2. Run the command below on each validator. Use the operator commitment agreed by the participants, the actual reachable IP, and the operator's actual ports. Add `--relay` on the hosts that agree to serve relays. Share and independently authenticate the resulting public enrollment records. Keep private validator, governance and node keys on their respective hosts.

```sh
public-network.py enroll --home "$COMET_HOME" --config "$PRIVATE_CONFIG" \
  --operator "$OPERATOR_COMMITMENT" --ip "$ADVERTISED_IP" \
  --comet-port 26656 --peer-port 30333 --output enrollment.json
```

3. Review one genesis specification with the participants. Use specification schema 8, a new network seed, finite allocations and the agreed registry. Set the governance members to the enrolled operator commitments and Ed25519 consensus public keys. Set the assignment's reviewers and adjudicators to the participating DAInet identities. Derive the assignment's model, runtime and suite fields with `dainet-work-commitments inference "$ADMITTED_MODEL_ROOT"` for whole-model inference. The model root comes from the signed manifest. The matching model artifacts, admission certificate, price settings, and opt-in provider and verification roles must be available for a paid request. The same tool accepts `validation` and `pipeline` for their respective assignments.
4. Select one public CometBFT genesis template with the agreed time and parameters. Assemble the shared files once. Operators can repeat assembly with the same inputs and compare the hashes of both genesis files, the specification, the public enrollments and their peer lists through independent channels.

```sh
public-network.py assemble --spec spec.json --template comet-genesis-template.json \
  --output network operator-enrollments/*.json
sha256sum network/genesis.json network/application-genesis.pb network/*.peers
```

## Start consensus

Each operator installs the agreed `network/genesis.json` in the **fresh, unused** Comet home for its enrolled key. Retain the generated node and validator keys. Protect the local socket and journal with a mode-0700 state directory. Start the adapter and engine under supervision as the operator account. The registry and assignment approvals use the same genesis on every host.

```sh
dainet-consensus-adapter --reference network/application-genesis.pb "$STATE/app.db" "$STATE/abci.sock"
```

Once the adapter socket exists, start the engine in a second service. Use the port from this operator's enrollment and the peer list named for its Comet node ID.

```sh
cometbft start --home "$COMET_HOME" --proxy_app "unix://$STATE/abci.sock" \
  --rpc.laddr tcp://127.0.0.1:26657 --p2p.laddr tcp://0.0.0.0:26656 \
  --p2p.persistent_peers "$(cat "network/$COMET_NODE_ID.peers")"
```

Use `dainet-public-bootstrap propose` and `vote` from the corresponding local journals and owner-only governance signing keys. The bootstrap signer reads a mode-0600 file containing the raw 32-byte Ed25519 seed for the corresponding governance public key. Provision it in the local operator's protected state directory. Submit each transaction to the operator's loopback consensus RPC. Wait for `dainet-public-bootstrap status` to report an enabled policy. Independently compare the chain ID, finalized block height and block hash across operators and confirm availability of application proofs. Choose a recent finalized checkpoint within the agreed trust period.

## Publish and join

Create the public profile for the intended network. Run this on an operator host with its local consensus RPC available. The utility recomputes the pinned header hash and verifies the initial assignment, its enabled approval and the registry against the committed application root. Supply --signer with the full fingerprint of the existing release authority to produce a detached profile signature. An invited profile binds its participant roster into the fingerprint. Include every invited contributor, proposer, reviewer and adjudicator beyond the enrolled validator peers using repeated `--invite NODE_ID`. Permissionless and production profiles use open contributor membership. Create separate deployments with their own genesis and trust state when changing networks.

```sh
public-network.py profile --network network --kind invited-testnet \
  --height "$FINALIZED_HEIGHT" --checkpoint "$VERIFIED_BLOCK_HASH" \
  --trust-seconds "$TRUST_PERIOD_SECONDS" --invite "$CONTRIBUTOR_NODE_ID" --output profile
```

Each enrolled validator generates its own daemon settings. Use the independently compared profile fingerprint, the enrollment for this machine, and the initial private configuration from enrollment. The generated file binds the fixed advertised peer port and the local consensus RPC. Run the daemon with the new configuration as the same node owner. Review it before starting the service. Enable serving, pricing and resources separately on participating nodes.

```sh
public-network.py validator-config --record enrollment.json --bundle profile/desktop-join.json \
  --private-config "$PRIVATE_CONFIG" --pin "$VERIFIED_PROFILE_FINGERPRINT" \
  --rpc-port 26657 --output validator.toml
dainetd --config validator.toml
```

Publish the exact release checksum, detached release signature, public join bundle and signed profile fingerprint. Authenticate the release key independently. On a fresh installation, the root installer option `--trust-for-updates` enrolls the same keyring used to verify the package for subsequent desktop updates. Existing trust requires explicit administrator rotation.

A fresh contributor uses **Settings → Join a peer network candidate…** and selects `desktop-join.json`. Enter the independently compared profile fingerprint and review the network mode before approving. Validate actual reachability, checkpoint freshness, model discovery, a paid request, restart recovery and release update from external contributor hosts before opening participation.
