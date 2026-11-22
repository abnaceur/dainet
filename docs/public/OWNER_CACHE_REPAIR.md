# Owner-approved public cache repair

This candidate feature maintains selected, already imported model manifests as
verified local copies. It is volunteer storage: enabling it neither spends public
credits nor creates earnings. Paid transfer and sampled storage leases use their
separate quote and funding reviews. Public27 predates this feature.

In Models, select a stored admitted model. Review storage sharing, allocate
resources and enable contribution, then choose **Maintain selected local copy**.
The review lists every selected model, the response budget and check interval.
Cancel is the default. Saving requires explicit restart acceptance. Check that
saved settings match the running daemon before relying on the new policy.

Storage sharing exposes metadata and content from all stored models to connected
peers within the network limits; the repair selection does not restrict that
serving inventory. Enabling storage sharing alone does not enable compute,
allocate resources or set paid service prices. Repair requires sharing, resource
allocation and storage serving to be enabled separately.

The response budget is 65,540–16,777,216 bytes per cycle, including reserved full
response frames for failed or corrupt attempts. The interval is 5–300 seconds;
selected roots take turns, so each root may wait several intervals. Every cycle
also obeys the owner's bandwidth, time, disk, RAM reserve, schedule, battery,
idle and pause policy. The cycle deadline is at most 30 seconds and never exceeds
the owner's configured work duration. Repair shares one content-work capacity slot
with paid content operations.

Current fresh governed admission is required before and after every fetch. Stale
finality, revocation, exhausted allocation or unavailable donors stops progress.
Verified chunks and resumable partials remain on disk. Donor advertisements are
hints: a peer may advertise a model manifest without holding its chunks. Repair
rotates after failed attempts and retains a successful donor for later cycles.
No remote inventory count is treated as proof of an independent replica.

Use **Pause** to suspend repair. **Stop maintaining selected copy**
removes that model from the repair selection; **Stop automatic cache repair**
disables repair while retaining the selection. Neither action deletes files.
Disabling storage sharing also disables repair. Saved policy changes require a
restart; short cache protection expires within two minutes after repair stops.
Ordinary pins and separately funded chunk leases retain their existing behavior.

The authenticated management API exposes `storage-sharing-preview/apply` and
`public-cache-preview/apply`. Direct CLI calls read an edit object from stdin;
the desktop bridge wraps it in `{"edit": ...}`. Every edit requires version 1 and
the exact `saved_revision` from `management snapshot`. Apply additionally requires
`accept_restart: true` when changing settings. Unknown fields, duplicate roots,
stale revisions and values outside the bounds are rejected. At most 16 roots may
be selected. Preview does not write configuration or start repair.

The `cache_repair` snapshot is an object keyed by model root. It reports a local
target of one, verified local completeness, attempted donors, received/repaired
bytes, last check and errors. These are local observations, not payment evidence
or a network-wide replica guarantee. No private reward/custody message is emitted
or accepted by this path. Network-wide funded placement and renewal, independent
churn/partition evidence and public persistence acceptance remain unfinished.
