# Durable client verification

`dainet-finality-verifier::journal::DurableVerifier` preserves experimentally
verified consensus progress in a separate owner-only SQLite database. It does
not modify the installed node, establish a public profile, or prove any account,
hold or work result. The initial checkpoint and trust policy must come from an
independently authenticated source, as required by the upstream
[light-client specification](https://github.com/cometbft/cometbft/blob/v0.38.25/spec/light-client/verification/README.md).

Creation verifies the exact pinned chain, height, block hash, signature quorum,
validator sets and trust time before writing the first record. The original pin
and precise trust/drift durations are immutable database metadata. Opening an
existing journal re-verifies the original header and every adjacent successor at
its recorded local verification time, checks stored roots/heights/byte totals,
then requires the latest trusted header to remain fresh at the current time.
Neither an expired checkpoint nor an endpoint response causes an automatic reset.
A changed policy or initial pin requires a separate explicit recovery procedure.
That production recovery procedure remains unfinished.

Advance takes two bounded next-header inputs and verifies both against the same
previous trusted state. Matching signed header hashes permit a durable commit;
invalid data leaves progress unchanged. Two valid different signed headers cause
both inputs and observation time to be retained in a conflict table. New root
checks, advances and reopen fail until independent recovery; this implementation
has no clear-conflict command. Comparing two caller-supplied inputs does not prove
that they came from independent sources. A future network client must bind them
to authenticated configured endpoints and reviewed operator independence. The
local engine test retrieves them from two separate controlled processes.

Updates use SQLite immediate transactions and verify the current head and
conflict state before writing. Memory advances only after durable commit. Stale
writers must reopen; root queries also reject a stale local view or conflict.
Files require a private owner directory and mode 0600, reject symlinks at the
checked path, and use a distinct application ID. Existing private journals and
foreign databases are rejected. A malicious local owner who can replace all
files and clock state is outside this storage protection; it is not hardware
rollback resistance. Input signature verification and the original authenticated
pin remain necessary even when local files exist.

Bounds are 256 KiB per input header, 4,096 retained headers, 64 MiB of retained
header payloads and a three-second database lock timeout. Capacity exhaustion
preserves evidence and stops advancement. Scalable retention, reviewed checkpoint
rotation, production recovery and persistent network-source configuration remain
required before a sustained public testnet. The numeric trust window in tests
is a fixture, not a selected public-network parameter.

Focused tests cover restart, stale writers, original-pin and policy substitution,
clock rollback, expiry, invalid witness data and durable contradictory-header
latching with real Ed25519 signatures. The actual engine fixture also verifies
two-source headers, application roots and restart from the original pin. These
are local implementation checks, not independent Internet or security evidence.
