# Prepared-start signing boundary (experimental implementation)

A provider signs only the exact request returned by its durable preparation API.
The signer receives a local identity object, not a peer-controlled key filename.
The complete canonical combined genesis must match the pinned WorkPolicy and
ordered v4 rules; this establishes the correct component signing domain. Fresh
account and hold inclusion proofs must bind to the same witnessed local head.
Opening a funded hold already creates the provider's account with zero balance,
so its first sequence can use normal account inclusion without a credit faucet or
an unauthenticated missing-account response.

The signer checks that the hold is still unused, uncancelled and within claim
lead, verifies the exact prepared line/job/quote, and derives the next sequence
from the authenticated provider account. Its deadline is the payer-approved claim
deadline. Signing does not admit execution; confirmation still requires the exact
committed nonce through the existing one-use ticket.

Before exposing transaction bytes, an immediate local journal transaction reserves
(provider, sequence), records the exact signed combined transaction and binds it
to one business work ID. Another prepared job cannot consume that same local
sequence. Repeating a check with the same current proof can return only identical
bytes. A newer account sequence cannot silently re-sign an old job with a fresh
sequence. Schema v5 is additive and keeps all previous trust,
clock, preparation and execution records; no installed node data is migrated.

These reservations are conservative: a lost or unsubmitted command may block
later commands until independently reconciled. No automatic deletion, sequence
replacement, crash ticket reconstruction or multi-journal key sharing is provided.
Stored signatures are public transaction data; keys and prompts are not stored.
The local root administrator and full-file rollback remain outside this guarantee.
The bounded experimental signing history does not yet support indefinite service.

This interface is not a public signing endpoint or transport service. Public
profile admission, independent witnesses, transaction gossip/reconciliation,
funded verifier execution and claim/dispute services remain required. Tests must
cover incorrect identity/genesis/account/hold, stale heads, another journal,
concurrent sequence reservations, identical retransmission, restart retention,
no prompt/key persistence and actual engine acceptance of client-signed starts.

The focused security/migration test and actual-engine prepare/sign/commit/confirm
scenario pass locally. The example signer uses an explicit local test key path;
installed execution uses the disposable VM node's fixed identity path. The full
six-scenario engine workflow and installed signing run are in progress. These are
controlled integration checks, not independent operation or paid-work acceptance.
