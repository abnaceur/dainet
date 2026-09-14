# Atomic governance and credit application

The experimental `dainet-public-application` composes two deterministic state
machines under one ordered history and one application commitment. It is wired
to the real engine through `dainet-consensus-adapter --combined`. The installed
private node, private balances and model identities are unchanged.

The canonical genesis contains a version, network seed, governance genesis and
settlement genesis. Both supplied component network seeds must match. Hashing the
complete combined genesis derives the actual component signing context: the
application replaces each component's network field with that complete hash
before initializing its state. Thus either committee/policy or allocation changes
produce different governance and credit signing identities. No cyclic hash or
peer-selected mutable registry is involved. The combined chain ID derives from
this same identity. A downloaded genesis still needs independent authentication;
content addressing establishes identity, not approval.

Each bounded transaction envelope selects governance (kind 1) or settlement
(kind 2) and contains its signed canonical component transaction. Domain-separated
inner signatures and combined-genesis binding prohibit relabeling or reuse across
otherwise similar network profiles. Unknown/malformed envelopes receive rejected
transaction outcomes. Relative order within each component is preserved.

At each height, governance activation and credit payment/expiry precede their
respective commands. Both modules advance exactly once on a clone. An unsupported
upgrade, malformed block or failed invariant preserves the entire previous state.
Individual rejected commands do not mutate their component or account sequence.
Version 2 applies the governed committee/epoch to work verification after governance
activation and before settlement advances. All genesis verifier policies must name
that same initial committee. Version 1 retains static policy and original roots;
existing journals are not migrated. An incompatible genesis fails before startup.

The application root hashes a canonical commitment containing combined genesis
ID, height, governance root and credit root. A separate SQLite journal uses a
distinct application ID, rejects foreign/legacy databases, checks its durable
head inside the write transaction and persists one input/root pair atomically.
It replays both states on startup and checks the combined root at each height.
ABCI stages the evaluated root in FinalizeBlock and persists it at Commit. Header
H+1 anchors application state H, and emitted validator updates remain active at
H+2. The retained governance-only test mode has separate genesis/database semantics.

Limits: 288 KiB genesis, 384 KiB encoded block, 64 transactions, 16,400-byte envelope,
existing per-component bounds, 100,000 journal blocks and an explicit replay-byte
budget. Exhaustion fails closed, preserving history. Scalable archival, snapshots,
scalable historical proofs and recovery from an expired trust checkpoint still
need implementation before a public observation network can rely on this store.

Five focused tests establish deterministic competing-spend outcomes, binding both
signature domains to the complete genesis, whole-state halt on unsupported upgrade,
durable replay/stale-writer rejection, and versioned governed verifier replacement. The real local engine scenario also
queues two competing sixty-unit holds against a one-hundred-unit test account
through two entry peers while quorum is unavailable. Neither holds funds until
consensus resumes; exactly one then commits. Replay rejects and a signed
cancellation refunds through ordered state. The test follows with real governance
admission, combined-root header verification and restart recovery. It does not
mint a newcomer balance, claim any useful computation occurred, or measure an
independent Internet partition. An additional actual local communication test now
keeps every engine alive, cuts their opaque P2P links into two validator minorities,
submits competing holds on opposite sides, and verifies safe halt and convergence
after the link partition heals. Its finite test allocation is explicit.

Version 3 additionally commits a bounded typed Merkle index and leaf count for
account/hold inclusion. The actual local engine retrieves proofs through its
committed-only ABCI query and the client verifies them against fresh signed H+1
roots. Versions 1/2 remain unchanged. See [application proofs](APPLICATION_PROOFS.md).

Remaining authority integrations: executable verifier suites and governed suite
admission, real earned claims/disputes, paid-worker checks on authenticated account/hold proofs, independently
operated witness selection/recovery, public profiles and paid-worker authorization. A verified
whole-state root does not by itself prove a spendable balance or useful work.
