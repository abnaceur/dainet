# Validator operator

Run CometBFT, the DAINet consensus adapter and application state under separate
unprivileged accounts where practical. CometBFT P2P is the only validator-facing
public service. Bind ABCI to its owner-only Unix socket. Bind transaction RPC to
loopback/private administration only; never expose unrestricted RPC publicly.

Keep the contributor identity, validator consensus key, application data and
release credentials separate. Back up validator/application state through the
documented recovery process, not by cloning live signing identities. Admission,
rotation and removal use governed delayed transitions; stale epochs fail closed.
Inclusion receipts are not finality. Query witnesses should be independently
administered and serve bounded authenticated header/proof responses.
