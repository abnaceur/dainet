# Account and hold inclusion proofs

Combined genesis schema version 3 adds a SHA-256 Merkle index and its leaf count
to the canonical application commitment. The existing complete governance and
settlement roots remain included. Versions 1 and 2 preserve their earlier roots
and reject these queries. No stored journal, private balance or model identity
is migrated. The genesis schema version is separate from the governance upgrade
application version; this is an explicitly new experimental network identity.

Leaves contain canonical protobuf fields: kind (1 account, 2 hold), the 32-byte
account key or hold intent, and the complete canonical object bytes. Accounts
are sorted by key, followed by holds sorted by intent. Tree hashing uses the
pinned upstream Tendermint implementation's SHA-256 0x00 leaf / 0x01 inner domain
separation and largest-power-of-two subtree split. The leaf count is committed
explicitly; verifiers require the supplied total to match. Model chunk hashes
and existing content-addressed manifests are unchanged.

An inclusion response contains the complete application commitment, selected
leaf, index, total and sibling hashes from leaf to root. The client must already
possess the expected application genesis identity, state height and a fresh
consensus-verified root. It checks canonical encoding and size, scope, object
kind/key, every path hash and the complete application commitment. An RPC response
cannot choose its own trusted root. Account/hold fields are returned only after
verification; wrong-height, foreign-network, tampered and malformed proofs fail.
A proof authenticates historical state. Worker-side cancellation, expiry, payee,
job, policy and remaining-budget checks are still required before paid execution.

The experimental ABCI adapter exposes `/dainet/account/v1` and `/dainet/hold/v1`.
Requests require `prove=true`, exactly 32 data bytes and height 0 (latest committed)
or the current committed height. Other paths, historical heights and missing
objects reject explicitly. Staged FinalizeBlock state is never queried. The
canonical proof is in ResponseQuery.value under codespace `dainet-inclusion-v1`;
standard Comet ProofOps are not supplied. Callers must use this application proof
verifier, not assume the RPC proxy automatically understands that value.

Limits are 300 KiB encoded proof, 256 KiB object bytes, 5,120 total leaves and
13 sibling hashes. There are no absence proofs; a missing object is unavailable,
not authenticated zero balance. Account/hold collection limits and replay-history
limits remain those of the experimental application. Rebuilding the index from
bounded current state is intentionally simple; incremental updates, pruning,
authenticated historical snapshots and long-running capacity remain unfinished.

Focused tests check odd-sized trees, account/hold separation, changed data,
wrong network/height/key/count, missing/extra paths, and committed-only ABCI views.
The real engine scenario obtains account and closed-hold proofs over ABCI and
checks them against the signed H+1 header after primary/witness verification.
Closed-hold inclusion proves an ordered refund, not permission to execute work.
These checks do not complete public paid-worker authorization or work verification.

The next boundary is implemented in [paid-work admission](PAID_WORK_AUTHORIZATION.md):
it combines fresh durable history with hold/job/quote checks and a one-shot start
journal. Integration into a public runtime and independent work verification remain
unfinished; proof APIs alone still provide no permission to launch arbitrary work.

Combined genesis v4 uses the same bounded index with settlement v2. Commitment
field 7 (`settlement_rules`) is 2 for ordered starts and remains absent/zero for
legacy versions. The field is inside the signed application-root commitment, so
removing it cannot turn a v4 proof into a legacy proof. Older canonical decoders
reject the unknown field. The legacy runtime admission API explicitly requires
zero; generic hold inspection is not authorization to apply legacy credit rules.

`verify_started_hold` additionally checks the locally expected provider, complete
line, nonce and claim deadline; committed start height; remaining funds; and an
unused, open claim window. Cancellation after a start does not invalidate that
bounded window. The helper requires an already verified expected root and does
not issue a runtime grant. Durable local nonce generation and binding before
submission are still required: accepting a peer-selected nonce proves no causal
request by the provider. The experimental engine fixture supplies its own explicit
local trust and nonce, separately from any public profile or runtime service.
