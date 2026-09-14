# Experimental governance consensus adapter

`crates/consensus-adapter` connects the draft governance application to real
CometBFT 0.38.25 through ABCI 0.38. `crates/finality-verifier` verifies adjacent
signed engine headers with upstream tendermint-rs 0.40.4. Neither is enabled by
the installed daemon, public scheduler, model registry or private credit ledger.
The integration uses non-monetary governance state; it introduces no monetary
asset, transferable token or private-balance migration.

## Engine and local authority boundary

The adapter uses the upstream versioned protobuf definitions, not a reconstructed
consensus protocol. The [backend review](FINALITY_BACKEND_REVIEW.md) records exact
source pins, upstream security advisories and integration assumptions. The engine
must satisfy its less-than-one-third Byzantine voting-power assumption. Four
locally generated keys in a test are not four independently controlled operators.

ABCI is an authority-bearing local interface, not a proof of consensus. Its Unix
socket and containing directory are owner-only; it has no TCP listener. At most
eight connections exist. Frames are capped at 1 MiB before allocation with a
ten-second deadline after the first byte; idle engine connections may wait.
Unsupported or malformed requests return a fixed exception and close that
connection. Logs do not dump transaction payloads. The local owner/engine is
trusted at this boundary and could supply arbitrary order; external clients must
verify signed headers and application state independently.

Startup requires an explicit canonical governance genesis and a separate journal.
It rejects foreign journals and incompatible ABCI versions. InitChain requires
exact app genesis, chain ID, height one, the same distinct Ed25519 committee and
equal voting power one. Engine block size is limited to 512 KiB; vote extensions
are disabled. The test profile has a four-operator genesis and fifth observer.
The test's short review intervals and generated operator records are not public
network parameters.

CheckTx and proposal processing evaluate bounded transactions against committed
state without mutation. PrepareProposal selects at most 64 valid commands within
the engine's byte allowance. FinalizeBlock evaluates a cloned state and stages
its input and response. An identical repeat is idempotent; a different pending
block is rejected. Commit atomically appends the input to the governance journal
and only then exposes its height/root through Info. Crash before Commit replays;
crash after Commit recovers the durable height. State sync and unverified queries
are explicitly unsupported. Journal payload/count limits remain draft limits;
production snapshots, archival and recovery have not been implemented.

## Two different activation heights

At governance activation H, the application changes its committee and emits
validator updates. CometBFT applies those updates to its consensus committee at
H+2. The application root for H is committed by the signed header at H+1. The
application's role epoch, consensus signing set and proof header therefore cannot
be treated as the same object or same height. The real engine test checks these
offsets across an actual four-to-five-member admission.

## Client verification

A verifier starts from an explicit externally authenticated chain/height/header
hash checkpoint. It does not infer trust from an RPC endpoint or chain name.
It bounds decoded light blocks, validates four to sixty-four equal-power
Ed25519 validators, key/address correspondence, canonical ordering, strict quorum,
header/commit roots, expiry and clock conditions using the upstream verifier.
It advances only to the next linked header with the committed validator-set
transition. Failed verification leaves its in-memory checkpoint unchanged.

A verified root authenticates the entire application commitment. It does not
prove a particular account, payment, model or useful computation. The caller
must durably preserve progress, compare independent witnesses, stop on conflict,
and verify account/model inclusion against the root. These integrations are
still required. The local integration test reconstructs roots from its own
governance journal and verifies them against real signed engine headers; its
initial checkpoint is explicitly trusted from that test's full-node fixture.
This is not a public profile distribution mechanism.

## Reproducible checks and observed result

Build the application with the repository Rust toolchain:

```sh
cargo build --locked --workspace --examples --bins
python3 scripts/build-consensus-engine.py
python3 tests/consensus-engine.py --engine .build/tools/cometbft-v0.38.25 --verifier target/debug/examples/verify-engine-fixture
```

The build script verifies Go 1.26.8 and pinned engine source archive SHA-256,
uses the upstream locked Go module graph, verifies downloaded modules and writes
build metadata/license beside the experimental binary. It installs no service.
The same commands are in `.github/workflows/finality.yml`.

The first local real-engine scenario passed initial committee agreement,
five-process replication, minority halt after two of four validators stop,
recovery on restart, invalid-command rejection, reviewed quorum admission of
the observer, H+2 membership, H+1 application roots, durable app/engine restart
and client verification of the real signed headers including tamper rejection.
Application tests additionally cover uncommitted crash/replay, conflicting
finalization, unsupported proof requests and bounded socket framing. Eight
cryptographically signed verifier unit fixtures cover trust/expiry/continuity,
wrong network/height/root, insufficient and duplicate signatures and committee
bounds. They remain synthetic unit fixtures; the engine scenario is actual
local process integration. Neither substitutes for independent operators,
partitioned Internet validation, security review or the public observation gate.

Next: combine governance and credit transitions atomically under one committed
root, implement governed work-policy execution and disputes, durable client trust
and state proofs, and only then connect verified authorizations to paid workers.

## Combined application integration

`--combined` loads `dainet-public-application` with its own bounded replay journal
and canonical genesis. InitChain uses `application_genesis`, while the retained
governance-only experiment uses `governance_genesis`; the modes cannot silently
open one another's databases. The full combined genesis derives both modules'
signing contexts and the chain identifier, binding allocation/policy changes as
well as the committee. The application commitment contains the two module roots,
height and combined genesis ID. A canonical transaction envelope selects governance
or settlement; the inner signatures remain mandatory and cannot be relabeled.

Both states commit atomically. Invalid commands have per-transaction rejected
results; unsupported upgrades or malformed blocks leave the whole prior state
intact. At most 64 commands and 384 KiB of encoded block input are accepted. The
same 100,000-block and bounded-payload draft journal limits apply. The new local
engine scenario queues competing funded holds through two entry nodes while quorum
is unavailable, verifies unchanged balances, restores quorum, observes exactly one
hold, rejects replay, and finalizes cancellation/refund. It then performs governed
membership change and verifies combined roots against real signed headers.

This is not yet earned-work settlement: work-policy execution/rotation, per-account
proofs, durable independently witnessed checkpoints, public network profiles and
paid-worker integration remain incomplete. The test uses explicit finite test
allocations; no private user receives a public balance. Stopping two validators
proves quorum-unavailable behavior, not an independently operated Internet partition.
