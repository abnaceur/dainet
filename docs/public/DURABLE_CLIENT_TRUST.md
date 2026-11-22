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

Bounds are 256 KiB per input header and a three-second database lock timeout.
Identity-aware schema-12 journals retain a recent 4,096-header/64 MiB window plus
the original pin and referenced work hashes, as described below. Unsigned callers
retain the original bounded full-replay behavior. Signed-work capacity, reviewed
checkpoint rotation and expired-trust recovery remain required before a sustained
public testnet. The numeric trust window in tests is a fixture, not a selected
public-network parameter.

Focused tests cover restart, stale writers, original-pin and policy substitution,
clock rollback, expiry, invalid witness data and durable contradictory-header
latching with real Ed25519 signatures. The actual engine fixture also verifies
two-source headers, application roots and restart from the original pin. These
are local implementation checks, not independent Internet or security evidence.

## Daemon restart seals — 2026-10-09

The additive schema-8 path accepts the same original pin/policy and the configured
local node identity. Every 256 active headers it signs a local-only restart record
binding that original metadata, the exact already-verified descendant header, its
historical verification time and cumulative byte count. Startup authenticates the
record, checks its matching retained header, verifies the anchor's consensus commit
and validator set, replays only the following bounded tail, then checks current
trust freshness and durable clock/conflict latches. All original header rows remain
append-only. No peer can introduce a local seal or cause the original pin to change.
Unsigned/legacy callers still use the original bounded full-replay path.

An identity-aware open also seals a fully replay-verified live legacy head when
its active history reaches 256 records. This happens only after current freshness
and clock checks, so a legacy journal at its old capacity can continue without
requiring an impossible extra append. An expired legacy head still rejects; the
migration neither substitutes a checkpoint nor erases evidence.

This permits continuous verified daemon operation and bounded restart beyond the
old 4,096-header lifetime limit. It does not recover an already expired head,
authorize a changed profile, give fresh users a rotated public trust root, delete
archive data, remove work-history caps or snapshot the consensus application.
Those production migration/retention and network checkpoint-distribution tasks
remain pending. Local signatures assume the node key and local owner are trusted;
this is not protection from a malicious owner or hardware rollback.

Profile schema 3 explicitly pins reservation rules 4. Signing capabilities retain
that local rule selection through provider start admission/result signing; proofs
do not choose it. Each funded hold authenticates immutable assignment history,
and archived closed holds retain their original assignment for late delivery.
Retirement or missing replacement publication disables new funding without
preventing observation of original obligations. The application-6 registry core
is separate: existing profiles do not select rules 5 until runtime reconciliation is
integrated. Explicit verifier APIs now authenticate current registry proofs and
require their inclusion for rules-5 funding; these APIs do not select a profile.

## Bounded raw-header retention — 2026-11-06

Schema 12 supersedes the raw-header append-only behavior described above for
identity-aware journals. It retains the original pin, the recent bounded header
window, and the two latest authenticated local restart seals. Sealing also occurs
at half the byte budget so large valid headers cannot exhaust capacity before a
seal. Retirement occurs atomically behind a verified seal after trust freshness,
clock and conflict checks. Referenced hashes for prepared starts, work starts and
runtime admissions remain immutable even when their raw headers age out. They
are located by hash, since application heights and successor-header heights differ.

Funding, result and execution tombstones are not retired by this change. Their
existing capacity limits still apply. Neither an expired head nor a latched
conflict can be repaired by pruning or replacing the pin. Application replay
[archives](APPLICATION_ARCHIVES.md) are a separate storage facility and cannot
authenticate a client checkpoint. The focused 4,100-header local check covers
retention/reopen, original pin, referenced hashes, wrong identity, expiry and
tampered seals; it does not constitute independent network acceptance.

## Scoped work retirement and audit export — 2026-11-06

Schema 13 adds retirement for explicitly pinned rules 7 and scope-derived
funding v3. A fresh terminal inclusion or post-deadline absence proof retires only
that scope's local authorization records. Absence does not determine a charge or
refund. The transaction preserves a locally signed archive of removed rows and
their proof, with the latest 32 records retained (each bounded to 2 MiB). Export
regularly when exact older audit history is required. Legacy arbitrary work IDs
retain their previous lifetime limits.

The node and broker verify these proofs independently. Broker execution markers
also span profiles: cleanup first persists an application-wide header anchor,
then removes matching markers and acknowledges a signed durable cleanup outbox.
An interrupted cleanup retries without reauthorizing work. Every later admission
must prove the anchor belongs to its verified history. A later independently
chosen checkpoint cannot implicitly bypass that requirement. One signed local
ancestor record survives ordinary raw-header retirement.

The CLI exports node work history using its configured identity and original
profile pin. Run as the node owner, with an existing fresh verifier journal and
the original checkpoint light block. The output directory must be private; the
destination must not exist:

```sh
dainet --config CONFIG public work-archive-export CHECKPOINT.json NEW_OUTPUT
dainet --config CONFIG public work-archive-verify ARCHIVE EXPECTED_PUBLIC_KEY_HEX
```

Verification takes the expected local signing key independently and derives the
original trust metadata from the pinned configuration. It checks the bounded
stream, signatures, audit chain and checksum. It does not import anything,
authenticate network finality, recover an expired client, or replace accounting
evidence. The broker uses its separate restart-seal key and protected journal;
node archives do not stand in for broker history. Expired-trust recovery is described separately below.

## Scheduler settlement archives — 2026-11-06

Explicitly enabled rules-7 scheduler schema 2 retains the 256 newest terminal
scopes, plus unfinished requester outcomes and queued/running work. Older terminal
records become eligible after the final deadline plus 64 blocks. The archive
transaction rechecks their signed inclusion/absence proof, captures exact request,
result, dispatch, vote, delivery and assignment rows, signs the audit record, then
removes active rows. A durable deadline floor and scope guards reject stale writes
or re-registration. Absence never supplies a missing charge/refund/result.

The latest 32 archive records are retained, each bounded to 8 MiB. Export before
they roll out if longer exact history is needed. Recent closed provider evidence
continues delivery retries with its original assignment after the hold leaves live
state; automatic delivery ends when that older record is archived. Pending local
requester outcomes remain visible and are never silently discarded. Legacy/private
history uses its existing rules and limits.

```sh
dainet --config CONFIG public settlement-archive-export NEW_OUTPUT
dainet --config CONFIG public settlement-archive-verify ARCHIVE EXPECTED_PUBLIC_KEY_HEX
```

The export requires the node owner, its existing journal and a private output
directory. Publication is atomic and never overwrites a destination. Verification
uses the independently supplied local key and configured pinned application
genesis; it checks signatures, chain, framing and checksum. These are local audit
files, with no trust-import or accounting-import command.

## Explicit recovery after the trust window expires — 2026-11-06

Schema 14 adds recovery for an **existing expired journal with its original local
identity and profile**. In Settings choose **Recover expired network trust…**.
Obtain a recent checkpoint height and its lowercase 64-character hash through an
independently authenticated channel. Connected-peer agreement alone does not
establish this trust. Preview shows the node and broker's existing heights/hashes,
the proposed checkpoint and its time. Confirm that exact target to begin.

The daemon fetches bounded historical headers from two distinct configured peer
identities. Each expired verifier independently checks a backward chain to its
saved head; the broker also proves its protected execution-history checkpoint.
Approval/progress is quarantined until that bridge is complete and the target
remains fresh. The original profile pin, clock floor, conflicts, signed work and
credits are preserved. A current node can continue while only its expired broker
recovers. The system broker requires separate root authorization through the
existing administrator helper. The node courier cannot grant that approval.

**Check recovery status** displays progress and offers explicit discard of the
shown pending IDs. Interruption or daemon restart resumes durable progress. A
stalled bridge needs reachable peers retaining the exact old headers; an expired
new target requires discarding that pending recovery and independently verifying
a newer one. Discard leaves expired trust halted and cannot undo completed trust
or clear a conflict. Missing/corrupt journals or lost identities are rejected;
this command never deletes or reinitializes them. Preserve backups and contact
network operators for authenticated historical data. Do not replace these files
with another node's journal.

The corresponding local management commands use bounded JSON on standard input:

```sh
dainet --config CONFIG management recovery-preview
dainet --config CONFIG management recovery-apply
dainet --config CONFIG management recovery-status
dainet --config CONFIG management recovery-discard
```

Preview fields: `version: 1`, `expected_revision`, `target_height`, `target_hash`.
Apply additionally includes the preview's `origin_height`, `origin_hash` and
`accept_checkpoint: true`; if the system broker is expired, include its previewed
`broker_origin_height` and `broker_origin_hash`. Status needs no input. Discard
requires `node_id`, `broker_id` and `accept: true`; use an empty string for a domain
without pending recovery. The system configuration requires administrator approval
for broker changes. Partial approval remains visible in status if a later step
fails; inspect it before retrying or discarding. No execution is authorized by a
preview, a transported header, or an incomplete bridge.

The verifier keeps the latest 32 locally signed recovery audit records and their
cumulative digest. These record exact original/new checkpoints, approval/completion
times, bridge digest/header count and any protected execution ancestor. They are
local audit evidence, not proof of independent approval or a public launch gate.

## Discovery capability epochs — development, 2026-11-06

Profile 7 explicitly selects identify/DHT/capability namespace 7 and a separate
signed capability-envelope v2. It retains application 8/reservation rules 7.
Genesis specification 6 reports these selections; use its returned `protocol`
and `profile_schema_version` when preparing a new independently approved profile.
Existing profiles and saved pins keep their original behavior. Editing a saved
profile or deleting its journals is not a migration procedure.

Capability v2 is only a discovery hint. Each announcement lasts at most 60 seconds
and ends within its signed five-minute epoch. Replay state retires only after the
whole epoch becomes invalid. The separate `node.capabilities.sqlite3` journal
keeps monotonic clock/sequence/nonce checks and 32 node-signed aggregate epoch
archives. Archives contain a count and chained transcript digest; they do not
contain every announcement or prove independent peers, useful work or credits.
An identity flood can still exhaust the current epoch's capacity. Clock skew at
an epoch boundary can temporarily delay discovery; old announcements never gain
payment authority.

As the node owner, export to a new file in a private directory:

```sh
dainet --config CONFIG node capabilities-export NEW_FILE.json
dainet --config CONFIG node capabilities-verify FILE.json OWNER_PUBLIC_KEY_HEX
```

Export is bounded to 512 KiB, sealed to the existing owner key and verified before
atomic publication. Existing destinations, unsafe permissions, altered signatures,
trailing bytes and mismatched owners reject. There is no capability-history import
or trust-reset command. No production profile/default exposure is enabled.
