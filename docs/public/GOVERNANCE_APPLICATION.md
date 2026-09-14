# Draft governance application v1

Status: implemented local application rules, **not network consensus or public
authorization**. `crates/governance` is included in workspace security checks.
The daemon, scheduler, registry, private accounting and installed application do
not consume its state as authority. P02 and P13 remain open.

This is an executable specification of the owner's selected membership model:
open resource contribution with community-approved validators. It does not
introduce a blockchain, token, monetary asset, public genesis or new contributor
allowlist. Contributor identity, model identity and private balances are unchanged.

## Trust and encoding

The caller supplies the exact genesis bytes as a local trust input. A journal or
bootstrap address cannot select genesis for the caller. Genesis commits to schema
version, a 32-byte network commitment, explicit governance policy and the initial
committee. Policy has no public defaults: deployment must publish and review its
review interval, voting interval, activation delay and committee bounds. Local
tests use deliberately short intervals and generated keys; they establish neither
independent operators nor a public genesis.

`wire.rs` defines bounded canonical Protobuf messages. Decoding requires identical
re-encoding, rejecting unknown fields, duplicate fields and alternate encodings.
Draft signing/commitment domains are separate from every POC domain. They remain
draft-only until the finality adapter and public protocol review establish the
actual supported network protocol. No released content/identity format changes.

Each transaction binds the exact genesis, committee commitment, epoch, issuer,
strict per-issuer sequence and inclusive block-height validity interval. There
is no wall-clock dependence. Commands expire and cannot cross committees or
networks. Successful commands consume the sequence; rejected commands have no
state or sequence effect. Conflicting signed commands with the same sequence need
an authoritative order; this library does **not** choose a chain or infer that
order from signatures. A real finality layer must provide it.

## Membership and independence

A committee has 4–64 members within the narrower configured bounds. Each admitted
operator has one key and one vote. Keys are strictly sorted and unique. Operator
record commitments are nonzero, 32 bytes and unique within the committee. Ed25519
keys and signatures are checked strictly, including rejection of weak keys.

An operator record is reviewed evidence. Someone inventing a different operator
record can bypass a uniqueness check unless reviewers detect the common control.
The code does not claim cryptographic proof of operator independence or Sybil
resistance. Public operator admission, ongoing independence review and the chosen
Byzantine voting-power bound remain operational/security requirements.

Only a current validator can sponsor a governance proposal or vote. Anyone may
seek sponsorship; contributing resources does not grant a governance vote.
An admission or replacement requires the candidate's signature over the exact
command under a separate consent domain. Sponsors cannot install an unwilling
or mistyped candidate, reuse consent for another network, or substitute another
operator record after consent. Candidates must use separate governance keys;
the future onboarding integration must enforce separation from contributor keys.

Membership actions are admission, removal, or atomic replacement. Replacement
may retain the outgoing operator record with a new key, or introduce a different
reviewed operator. The candidate cannot already be a member. Removal cannot
reduce the committee below policy; replacement permits rotating a four-member
committee. An outgoing member cannot vote on its own removal/replacement. The
threshold is calculated from the **whole current committee**, including that
member: `floor(2*N/3) + 1`. Abstention or conflict of interest never lowers it.

## Proposal lifecycle

A proposal accepted at application height H opens voting at
`H + review_blocks`. Voting ends exclusively at
`vote_start + voting_blocks`. Activation is
`vote_end + activation_delay_blocks`. Every interval must be positive and at most
one million blocks. Overflow and heights outside the durable range reject.
Blocks are not seconds: a finality integration must define its time assumptions
and minimum human review duration before these intervals are production policy.

Each validator may have one pending proposal, bounded to 64 total. Proposals
store only fixed-size evidence commitments, not arbitrary documents. Votes are
immutable and distinct by validator key. A proposer may vote on its proposal
unless it is the affected outgoing member. One proposer cannot supply a quorum.
Voting before review or after the voting window rejects. Reaching a quorum early
does not shorten review, voting or activation intervals.

At the end of voting, insufficient approvals expire the proposal. Approved
proposals wait through the activation delay. At activation, changes are validated
again against current state. Concurrent proposals are evaluated in ascending
proposal-ID order. This ordering is deterministic, not a fairness or randomness
claim. A successful membership change increments the epoch and invalidates every
other pending proposal and prior-committee vote. They must be proposed and
reviewed anew; old votes cannot be combined into an unreviewed committee. Sequences
restart within the new epoch, whose commitment prevents old-command replay.

This committee is the **application governance view**. It must not be confused
with a consensus engine's validator set at the same numeric height. The future
adapter must demonstrate the engine's activation offsets, authenticated update
continuity and client trust verification. No engine is adopted by this module.

## Upgrades

Upgrade proposals commit to increasing release sequence, minimum application
version, exact artifact root and specification root. They use the same review,
quorum and activation process. Application version cannot decrease. Release
sequence must still increase when the proposal activates; a concurrent obsolete
proposal is invalidated.

This implementation supports application version 1. If an approved upgrade needs
newer rules, the old application stops before applying its activation block and
retains the previous state. It does not silently ignore the upgrade or guess new
rules. Compatible release commitments can activate without downloading or running
anything. This is not a software updater: production artifact verification,
release-key custody and installed upgrade/recovery remain P05/P16 requirements.

## Durable ordered replay

`apply_ordered_block` is a deterministic application input API. It accepts only
the next height, at most 64 transactions, at most 4 KiB per valid transaction and
at most 270,336 bytes per block. Invalid transactions produce explicit rejection
events and remain available in the ordered input. Malformed blocks and unsupported
upgrade activation leave the complete previous state unchanged.

`journal::Journal` owns a dedicated SQLite database with a distinct application
ID, explicit genesis, FULL synchronous commits and WAL. File and parent must be
private and owned by the calling user. Symlink leafs, foreign databases and unknown
schema versions reject. It does not open/migrate the private accounting journal.

Each append uses a transaction, verifies that the previous durable head matches
the in-memory state and saves the exact ordered block plus deterministic root.
Another writer cannot overwrite a stale head. Reopening replays the ordered
history and checks every root and cumulative byte count. Corrupt, discontinuous,
foreign-genesis or over-budget history rejects. There is no automatic deletion,
rollback, credit reset or last-write-wins repair.

Replay is capped at 100,000 blocks and a caller-selected payload budget between
1 MiB and 1 GiB. Indexed head reads avoid repeated full-history scans on append.
Rows stream during startup; individual payloads are bounded before allocation.
SQLite page/index/WAL overhead is additional to this payload budget. Exhaustion
stops append and preserves evidence; authenticated snapshots, archival rotation
and physical disk enforcement are necessary before long-lived public operation.

The local root detects inconsistent replay. It does not protect against a hostile
database owner rewriting all history and roots, and is **not finality evidence**.
No public account, spend certificate, validator authority or reward can be derived
from this journal without the still-missing consensus/proof integration.

## Focused verification

Run `cargo test --locked -p dainet-governance` in the pinned development environment.
The tests sign real commands and exercise review/quorum boundaries, consent/domain
binding, membership changes, vote replay, stale epochs, conflicting proposals,
unsupported upgrades, malformed inputs, bounded storage and actual SQLite reopen,
concurrent writers and corruption rejection. The workspace CI runs these through
`cargo test --workspace --locked`; local runs are recorded separately.

Remaining gates: finality/validator-update integration and trusted state proofs;
verified work, conserved credit holds and scoped disputes; governance transport
and GUI; candidate/contributor key separation at onboarding; human independence
review and actual operators; consensus-safe snapshots; independent audit and
Internet observation. No unit scenario is evidence that those gates passed.
