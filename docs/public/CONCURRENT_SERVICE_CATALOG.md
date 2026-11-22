# Concurrent governed service catalog

This source increment follows frozen public28. It is candidate development,
not public production acceptance. External operators, signing, review and
deployment acceptance remain tracked in `../PUBLIC_IMPLEMENTATION_STATUS.md`.

Profile schema 8 explicitly selects application 9 and reservation rules 8.
Genesis specification schema 7 creates that application. The profile retains
`/dainet/identify/7` epoch announcements and the bounded `/dainet/finality/1`
transport. Existing profiles keep their original rules and fingerprints; there
is no automatic migration of an existing network or private balances.

Up to 64 governed policy slots can each name a current assignment. Each assignment
has its own epoch, model, service runtime, review suite, committees and registry
policy. New funding requires exact current approval. Replacing or retiring one
slot does not retire the others. Existing funded requests keep their original
authority, deadline, budget and dispute path.

`dainet-public-bootstrap status GENESIS JOURNAL` lists the current assignments
and their enablement. A new assignment uses `propose-assignment`, quorum voting
and the existing review/activation delays before `publish-assignment`. Matching
registry bytes must also be published where required. `retire-policy GENESIS
JOURNAL SIGNER_KEY POLICY` creates a proposal to retire that exact current slot;
it still requires quorum voting and delayed activation. The older `retire`
command addresses the genesis default slot.

The CLI management actions `public-model-catalog` and `public-model-select`
provide the available services and review an exact assignment. Selection takes
JSON `{"assignment":"<64 hexadecimal characters>"}` on standard input. The
desktop Models page offers a model/service chooser before download review; Use AI
can select an available community inference model. Selection and previews do not
fund work. Paid transfer, custody and inference retain separate budget approval.

Catalog pages contain at most eight slots. Balances, historical reservations and the complete catalog publish atomically
under one authenticated head, bounded to 64 slots. A separate catalog cache
supplies only bounded IDs for fetching fresh inline proofs on the next refresh;
it cannot change a published authority projection. Missing pages,
stale finality, disabled policy or conflicting registry authorities for one model
make the affected operation unavailable. Advertised providers are discovery
hints; content hashes, current admission and funded authorization are checked
separately. Two service slots for the same model must agree on its current registry
authority for generic model operations.

The privileged runtime broker independently verifies the complete catalog and
every current assignment, policy and registry proof against its own durable,
fresh, witnessed head. It does not trust the daemon's display cache. Control
messages retain the 2 MiB bound and are never forwarded to model workers. Funded
runtime requests separately prove the original assignment and exact role, prompt,
executor and one-use admission. Retired current slots cannot authorize new work.

The initial local four-validator check covers concurrent funding, source proofs,
isolated retirement, restart and deadline refunds. Broker checks use those
captured signed headers. See the status ledger for daemon/desktop verification
and retained failures. Paid validation/pipeline and funded network-wide replica
placement are separate unfinished work; this catalog does not implement them.
