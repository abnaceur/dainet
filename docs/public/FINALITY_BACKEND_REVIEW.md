# P02 upstream finality integration review

Review date: 2026-09-13. Status: implementation research and local integration
experiment, **not public-backend acceptance or an independent security audit**.

## Recommended experimental boundary

Reuse pinned CometBFT for ordering and consensus rather than implementing a new
BFT protocol. Keep the AI application deterministic and separate: governance,
funded reservations, settlement and disputes execute against its finalized order.
The engine does not establish that inference, storage or delivery was useful or
honest. Do not issue earned credits merely because validators agreed to include
a receipt. Do not import provisional private balances.

For Rust, use upstream `tendermint-proto = 0.40.4` wire types and
`tendermint-light-client-verifier = 0.40.4` cryptographic verification. A bounded,
owner-authenticated Unix ABCI transport is appropriate for the local adapter.
Leave the engine's remote RPC and ABCI unavailable publicly until the dedicated
exposure gates pass. The consensus engine is a validator component, not a
permanent scheduling or model registry authority.

The engine assumes less than one third Byzantine voting power and eventual
network synchrony for progress. A partition without quorum must stop new credit
authorization; it must not mint a provisional substitute. Membership therefore
still needs independently controlled operators and accountable replacement.
[Pinned consensus specification](https://github.com/cometbft/cometbft/blob/v0.38.25/spec/consensus/consensus.md).

## Exact reviewed inputs

| Input | Pin / evidence |
|---|---|
| Engine | CometBFT `v0.38.25`, released 2026-07-27 |
| Engine commit | `baaa61e6398fa71349f7a1e7f5d3eb17711a584b` |
| Annotated tag object | `330e3d9a1bbd2e92ff67c6e0958582e132849ca3` |
| GitHub-reported tag signer | `34E07D0C95A4643DB9937263E2B366778DC37650` |
| Commit source archive SHA-256 | `4110a7843762ced5d5b7bc759b90a7c5c7ab50e543bc4b981a2ed1312baaccbf` |
| Go module sum | `h1:jtGSyssudmkjED2fk9wFGfd/fNyPKvLIinW62ELxZH4=` |
| Go module manifest sum | `h1:jtH//cs5e2U5dNiaYIPMBwWXZsedXJfIie77gVhuRaA=` |
| Declared Go minimum | `1.22.11` |
| Rust upstream | `tendermint-rs v0.40.4`, released 2025-05-05 |
| Rust tag archive SHA-256 | `e07496fdbe4b3fb9fe7b507f1cec53d7ad3371685f38e69282c8e1c922cc87af` |
| Licenses | Apache-2.0 for engine and reviewed Rust crates |

Resolved Cargo registry artifact checksums (version 0.40.4, retained in
`Cargo.lock`):

| Crate | SHA-256 |
|---|---|
| `tendermint` | `fc997743ecfd4864bbca8170d68d9b2bee24653b034210752c2d883ef4b838b1` |
| `tendermint-proto` | `d2c40e13d39ca19082d8a7ed22de7595979350319833698f8b1080f29620a094` |
| `tendermint-light-client-verifier` | `548421907264a3a580634d71459a6ceda0dc569f24c9675adfab17465edf8511` |
| `tendermint-testgen` (test only) | `80eba190acf9b586f14ac19bd234589b4abd241ba63765e3de793785ee5c19ec` |

The engine archive is the exact HTTPS
[commit archive](https://codeload.github.com/cometbft/cometbft/tar.gz/baaa61e6398fa71349f7a1e7f5d3eb17711a584b),
locally downloaded and hashed, 50,738,507 bytes. The Rust
[tag archive](https://codeload.github.com/cometbft/tendermint-rs/tar.gz/refs/tags/v0.40.4)
is 2,607,805 bytes. Downloaded archive hashes identify the observed bytes; they
are not independently established publisher identities. GitHub's verified-tag
display is not a substitute for a reviewed release trust root.

Primary metadata: [engine release](https://github.com/cometbft/cometbft/releases/tag/v0.38.25),
[tag API](https://api.github.com/repos/cometbft/cometbft/git/tags/330e3d9a1bbd2e92ff67c6e0958582e132849ca3),
[Go checksum database](https://sum.golang.org/lookup/github.com/cometbft/cometbft@v0.38.25),
[engine go.mod](https://github.com/cometbft/cometbft/blob/v0.38.25/go.mod),
[engine license](https://github.com/cometbft/cometbft/blob/v0.38.25/LICENSE),
[Rust release](https://github.com/cometbft/tendermint-rs/releases/tag/v0.40.4),
[Rust verifier manifest](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/light-client-verifier/Cargo.toml).

The release API returned no binary assets for this engine version. Do not invent
a Linux binary URL or checksum. Build `./cmd/cometbft` from the pinned module/source
with a separately verified Go toolchain and retained dependency sums; record
`go version -m`, binary checksum and license/dependency output. An OCI image must
have an independently checked digest if adopted; none was selected in this review.

## Rust compatibility and transport findings

Despite the repository README's old Tendermint 0.34.21 compatibility statement,
the **pinned** Rust ABCI implementation imports `tendermint_proto::v0_38::abci`
and dispatches `FinalizeBlock`, `PrepareProposal`, `ProcessProposal` and vote
extension methods. The schema is usable for a 0.38 adapter. Real engine
interoperability still needs testing; matching version numbers alone mean nothing.
[Application source](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/abci/src/application.rs).

The stock server opens TCP and starts a thread for each connection. Its configurable
read buffer is a read **window**, not a maximum frame size; the codec accumulates
data until the declared length arrives. It does not supply peer authentication,
connection limits or read deadlines. Its dispatcher also unwraps a missing request
variant and traces complete request values. Therefore do not expose that stock
server to untrusted local users or network peers.
[Server](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/abci/src/server.rs),
[codec](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/abci/src/codec.rs).

Reviewed crates declare edition 2021 but no Rust minimum. ABCI uses `prost 0.13`;
the verifier uses `time 0.3`. The repository's Rust 1.85 build and pinned compatible
lockfile must establish actual compatibility. Keep the existing compatible
`time 0.3.44`; a future dependency resolution is not automatically safe.
[ABCI manifest](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/abci/Cargo.toml).

## Height, durability and verification traps

1. `FinalizeBlock(H)` computes application state H. `Commit` must durably persist
   it before acknowledging; `Info` describes the last persisted height/root.
   A crash between finalize and commit must never make an uncommitted state appear
   committed. Replay of a committed height must reproduce its exact response.
2. Application root H is included in **header H+1**. A commit for header H alone
   does not prove root H. Credit authorization must wait for the corresponding
   verified root, or reconstruct and independently validate the state with an
   explicitly justified protocol.
3. Validator updates returned at H change the consensus set at **H+2**. Header
   H+1 commits the changed next-validator set. Do not use the immediately updated
   application committee to verify signatures for H+1.
4. `CheckTx` is a local mempool filter, not authorization. Every state-changing
   transaction must revalidate against ordered state. Proposal selection may vary
   locally; proposal acceptance and final execution must be deterministic.

These are requirements from the pinned
[ABCI methods](https://github.com/cometbft/cometbft/blob/v0.38.25/spec/abci/abci%2B%2B_methods.md)
and [application requirements](https://github.com/cometbft/cometbft/blob/v0.38.25/spec/abci/abci%2B%2B_app_requirements.md).

Application-specific consequences: keep SQL commit boundaries aligned with ABCI
durability; do not call wall clocks, inference workers or remote probes from
deterministic final execution. Reference previously verified work evidence through
bounded commitments. Store evidence before returning state that depends on it.
Disable state snapshots initially until authenticated snapshot import and crash
recovery are implemented. Never prune the only replay history.

Use an explicitly pinned chain ID, checkpoint height and header hash. A bootstrap
address or a downloaded header is not a trust root. Never silently refresh an
expired checkpoint from the same peer that supplied it. Verify validator set
hashes, commit signatures, chain continuity and trust time. The upstream verifier
requires the caller's trusted next-validator set to match its committed hash.
[Verifier implementation](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/light-client-verifier/src/verifier.rs),
[trust options](https://github.com/cometbft/tendermint-rs/blob/v0.40.4/light-client-verifier/src/options.rs).

`crates/finality-verifier` provides an experimental bounded adjacent-header wrapper:
4–64 distinct equal-power Ed25519 validators, explicit initial checkpoint, 256 KiB
JSON cap, upstream cryptographic verification, clock/expiry checks, previous hash
continuity and state-H/header-H+1 binding. It deliberately provides no skipped
header synchronization, durable anti-rollback store, independently witnessed fork
detection, network-profile authentication or per-account Merkle proof. Those remain
required before scheduler or public balance authorization relies on it. A signed
root authenticates state commitment, not inference correctness or availability.

## Advisory review

Checked upstream advisory listings on the review date. No claim is made that this
is a complete dependency audit or that unpublished vulnerabilities do not exist.
[Engine advisories](https://github.com/cometbft/cometbft/security/advisories),
[Rust advisories](https://github.com/cometbft/tendermint-rs/security/advisories).

- CometBFT's timestamp vulnerability affects through 0.38.20 and was patched in
  0.38.21. Do not downgrade to an earlier 0.38 build.
  [CSA-2026-001](https://github.com/cometbft/cometbft/security/advisories/GHSA-c32p-wcqj-j677).
- Rust light verifier through 0.40.2 could count spoofed duplicate votes; 0.40.3
  patches it. Pin 0.40.4 and retain duplicate-vote rejection regression coverage.
  [ISA-2025-003](https://github.com/cometbft/tendermint-rs/security/advisories/GHSA-6jrf-4jv4-r9mw).
- Engine default evidence windows remain an application configuration concern;
  both age-in-blocks and age-in-time must cover the reviewed accountability period.
  There is no monetary unbonding period here, so define the replacement/evidence
  retention analogue explicitly rather than copying staking constants.
  [ASA-2024-004](https://github.com/cometbft/cometbft/security/advisories/GHSA-555p-m4v6-cqxv).
- Default block size can harm propagation and participation. Cap block bytes,
  transaction count and per-transaction work, then measure proposal timeouts.
  [ASA-2023-002](https://github.com/cometbft/cometbft/security/advisories/GHSA-hq58-p9mv-338c).

Other listed engine patched issues include blocksync, block parts, BitArray,
vote extensions and state-sync validation. The chosen version is newer than their
listed 0.38 fixes. The 0.38.25 release additionally includes mempool heap amplification
and blocksync sender/signature-count fixes. Entire Go/Rust dependency graphs and
build/runtime configurations still require scanning and disposition.

## Required acceptance evidence

The following is the integration checklist; items are not marked passed by this
review document:

- Four actual engine processes with independent generated test keys agree on
  signed governance transactions, root H, proof header H+1 and delayed committee
  activation at H+2. These are controlled tests, not independent public operators.
- One unavailable validator permits progress in a four-member set; a 2/2
  partition cannot finalize new spending on either side. Rejoin converges without
  conflicting finality, duplicate settlement or administrator history rewriting.
- Restart/crash at each finalize/commit boundary, including replay after engine
  state lags application state. Persisted head, result and committee updates agree.
- Duplicate/wrong-chain/stale transactions, conflicting reservations and expired
  escrows reject against committed state, irrespective of mempool acceptance.
- Verify real signed headers with the Rust wrapper, then reject altered root,
  committee, signatures, height, chain, expired checkpoint and insufficient quorum.
- Oversized/noncanonical/absent ABCI frames, slow senders and excess connections
  fail within bounded resource limits; unsupported upgrades halt without mutation.
- Misbehavior evidence, operator key replacement, witness disagreement and expired
  checkpoint recovery have explicit policies and tested incident procedures.
- Independent security assessment, reviewed production trust roots, actual
  Internet operators and the required 30-day testnet remain external acceptance
  gates. Generated keys, local process tests and this agent review cannot replace
  them.
