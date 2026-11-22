# Verified public account totals

Application version 10, selected by bootstrap specification version 8 and public
profile version 9, commits lifetime credit totals with each account. This is an
explicit candidate network choice. Existing networks, application roots, profile
pins and private balances are not migrated.

The Credits page shows initial allocation, earned service credits, settled spending,
returned unused holds and currently reserved credits. Each amount comes from a
fresh independently witnessed account proof. Reserving a maximum debit does not
count as spending; a refund does not count as earnings. Completed provider,
reviewer and adjudicator payments contribute to the recipient's earned total.
The account obeys `initial allocation + earned = available + reserved + spent`.

Lifetime counters survive retirement of recent terminal reservations. They use
checked 128-bit integers and exact decimal strings; overflow rejects the state
transition. Available balances, allocations and current holds retain their existing
64-bit bounds. Checkpoint restoration validates counter shape, account coverage,
allocation supply and the sum of each account's outstanding holds.

An authenticated absent account has zero economic totals. A zero-balance account
with any allocation, earned credits, spending or refund history is retained.
The application still has a 4,096-account limit; this feature does not provide
unlimited economically active identities. Accounts with no economic history may
retire under the existing sequence-floor rules. Proof freshness, funding authority,
work quorum and authorization rules remain unchanged.

Older network profiles show lifetime totals as unavailable. Their bounded recent
request history cannot reconstruct lifetime spending. Use AI retains recent request
outcomes and charges separately. A cached display never authorizes spending.

Focused local checks cover payout/refund conservation, replay rejection, terminal
history retirement, zero-balance history preservation, checkpoint restart, legacy
separation, proof height/root rejection and exact counter encoding. Actual peer,
desktop and candidate checks are recorded in the implementation ledger; no
production upgrade or independent acceptance is implied.
