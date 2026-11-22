# Finite funded custody plans

Candidate source after frozen public29. This does not establish public production
acceptance, independent operators or continuous archival availability.

The Models page offers **Plan bounded storage renewals** and **Inspect or stop
storage plans**. Choose the exact model, number of provider slots, maximum lease
attempts, total and per-attempt credit ceilings, approval lifetime, lease duration
and sample response bound. A second review shows the exact chunks, allowed
provider keys, network, pinned profile and governed assignment. Both dialogs
default to Cancel. Cancelling the review saves no spending authority.

Approval permits the daemon to obtain new signed quotes and fund custody rounds
within those exact terms. Each round still requires fresh governed admission,
finalized funding, one-use provider/witness authorization and the existing timed
sample/decision quorum. No quote, advertisement or self-report pays anyone.
The total ceiling is a local authorization limit; it is not reserved all at once
on the public ledger. Other approved work can reduce the available balance and
delay a round. Concurrent manual requests still follow the shared payer sequence.

Each committed attempt consumes its full per-attempt ceiling, even when the
actual reservation is smaller or some credits are refunded. A crash, restart,
repeated confirmation or refund cannot replenish consent. At most four provider
slots, eight explicitly reviewed keys, sixteen chunks, thirty-two attempts and
seven days are allowed in one policy. A slot cannot start a replacement while
its previous request lacks a terminal outcome. Outcomes remain historical: they
do not certify current possession or independence of the provider's operator.

Providers acquire missing content only under their own existing cache-repair
consent, storage quota and resource limits. A cache can offer paid custody once
it holds the selected chunks. The coordinator rotates through the owner's
approved providers, allowing new willing peers to replace unavailable ones.
Placement bandwidth is not a paid third-party transfer. Settled rounds can leave
coverage gaps; this feature does not promise continuous archival retention or
fund arbitrary network-wide placement without recipient consent.

Stop prevents any further attempt and requests ordinary cancellation of unfinished
ones. Already-started work can still be charged according to finalized rules.
Pause prevents new attempts. Expiry, exhausted ceilings, stale finality, changed
network/pin/assignment, unavailable providers or insufficient balance prevent new
funding. Re-approving a stopped policy cannot restart it; review a new policy to
authorize more work. Historical policies and allocations follow the bounded archive policy below.

The CLI exposes the same authenticated operations. Send JSON on standard input:

```text
dainet --config CONFIG management public-replica-preview
{"root":"blake3:MODEL_DIGEST","slots":1,"maximum_attempts":2,"maximum_debit":80,"attempt_debit":40,"lease_seconds":30,"response_seconds":15,"duration_seconds":3600}

dainet --config CONFIG management public-replica-approve
{"id":"EXACT_PREVIEW_ID","policy":EXACT_PREVIEW_POLICY_OBJECT,"accept":true}

dainet --config CONFIG management public-replica-list

dainet --config CONFIG management public-replica-status
{"id":"POLICY_ID"}

dainet --config CONFIG management public-replica-stop
{"id":"POLICY_ID","accept":true}
```

Preview may additionally take `chunks` (sorted content hashes) and `providers`
(raw 64-character lowercase hexadecimal public keys). If omitted, preview
selects bounded available content/provider hints and displays the exact resulting
terms for review. Terms must be approved within five minutes. The local policy
digest binds every field; it grants no authority to another peer.

This feature requires explicit profile schema 8. Existing profile and custody job
identities are unchanged. The additive work-journal schema 7 stores finite
approvals and attempts; older binaries reject the newer schema. Do not downgrade
by editing schema numbers or deleting budget rows. At most 128 active/recent policies are retained. Automatic maintenance preserves
sixteen recent policies and all unfinished requests, then archives eligible older
terminal policies after their five-minute confirmation window. A global owner-bound
clock floor prevents replay after retirement. Thirty-two signed chained batches
remain available for explicit export; older audit detail requires an exported
copy. This compaction never deletes public requests or their settlement evidence.
Public request and signed settlement archives remain the authoritative evidence
for outcomes. Export and verify the local consent audit with:

```text
dainet --config CONFIG node custody-plans-export NEW_OUTPUT.json
dainet --config CONFIG node custody-plans-verify ARCHIVE.json EXPECTED_OWNER_KEY_HEX
```

Archive verification supplies local audit evidence only, never a replacement
public trust root, new funds or authority to resume old approvals.

Local verification uses `tests/public-transfer-loopback.py --custody --replicas
--replica-repair --desktop --state .build/NEW_CAMPAIGN_DIRECTORY`. It launches actual same-host
CometBFT validators and daemons with generated content and registry fixtures.
See the status ledger for results; it is not installed or independent evidence.

The harness accepts `--binary-dir DIRECTORY` to select rebuilt binaries and
examples explicitly, including a release build. The recorded executable hashes
and GUI CLI path follow that selection. This is still a source/loopback campaign,
not an installed-package test. Never rebuild its selected binaries during a run.
