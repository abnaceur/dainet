# Public production implementation status

Updated: 2026-11-07. Objective: public production network plus Linux desktop app. **Not production-ready.** The accepted private M0–M10 POC is preserved.

## Current public-V1 candidate work

Latest freeze: **public33**, unsigned source-review candidate, with committed
lifetime account totals (application 10/profile 9). Full local baseline, optimized
build, extracted-package checks and actual same-host peer/GTK/restart transfer
pass. [Exact evidence](public/evidence/completion-20261107-public33-verification.json).
Paid pipeline stages (ADR 0097) are now source-integrated after this freeze;
full baseline and the next candidate build are in progress. Actual installed
paid pipeline execution remains unrun. Private financial history retention and the separately recorded installed/operational gates remain
open. The chronological entries below retain prior results and failures.

### Finite funded custody coordination — source work after public29

ADR 0094 adds immutable local owner consent for exact network/pin/assignment,
chunks, provider keys, finite lease attempts, expiry and total/per-attempt debit
ceilings. Scheduler schema 6 initially inserted an ordinary approved public request and its
ceiling allocation atomically; refunds, restart and repeated approval cannot
replenish authority. Stop prevents new attempts and requests ordinary cancellation.
CLI, authenticated management and default-Cancel GTK review/inspection/stop are
wired. Existing scoped custody jobs, fresh proof checks and quorum settlement
remain unchanged. [Operator semantics](public/FUNDED_CUSTODY_PLANS.md) distinguish
consenting volunteer byte placement from funded sampled retention, current live
copies and independent operators.

All 20 scheduler tests pass locally, including concurrent attempt allocation,
rollback, restart, finite ceiling, exact scope, stop, receipt and migration checks.
Strict lint and native builds pass for the initial implementation. The first
actual same-host campaign preserved approval/one-use intent through requester
SIGKILL but several witnesses missed existing sample deadlines, so it was
interrupted after diagnosis with its journals/results retained. No successful
custody or renewal is claimed from that run. The correction reuses only a recent
synchronized proof bundle after independent current-durable-head verification;
a focused two-second/scope isolation check passes. The fresh peer/GTK run and
full baseline/package verification remain pending. The next run completed all four
witness observations and finalized charge 6/refund 4, then failed a harness
assumption of exactly three paid reviews. Inspection now derives charges from the
actual finalized certificate and quoted lines. The following run also completed
the first lease, but its replacement cache could not obtain two remote proof
sources: the selected source peer had only one other source. Its recorded error
is `fewer than two remote finality peers`. The next fixture exceeded the existing eight-bootstrap limit before daemon
startup. After correcting that fixture, three controlled proof sources increased
refresh traffic and hit bounded queues; the first lease missed witness deadlines.
Both failures are retained. The current fixture uses a separate thirteenth
contributing peer with the original two proof sources. The two-source rule,
queue bounds and sample deadlines remain unchanged. Replacement/renewal is not
yet accepted.

Work schema 7 adds automatic bounded consent archival behind a global owner clock
floor. A focused check retires 560 policies in 35 signed batches, retains 32,
preserves unfinished/public request evidence and rejects stale confirmations,
clock rollback, wrong-owner verification and tampered exports across restart.
A separate fresh-head check confirms that cached proofs fail after the durable
head advances. All 20 scheduler regressions, strict workspace lint and native compilation pass.
A prepared custody batch now reuses one durable verifier handle under the existing
synchronization lock; every operation still performs its own transactional
freshness/conflict/one-use checks. The fresh four-validator/13-daemon
replacement/GTK campaign f completed the first lease (charge 5/refund 5),
repaired all three replacement chunks under recipient consent and stopped the
old provider. The second lease had only two completed witnesses: two others
aborted on a two-second range transport timeout. It was interrupted after
diagnosis, preserving data. Separate actual GTK cancel/unchanged-balance,
confirm and Stop checks passed against those live peers. A range request now
retries the same offset within its original sample deadline and existing
twice-chunk serving budget; fresh replacement verification is pending. The focused custody rerun exposed
a stale migration fixture that removed schema 5 while leaving schema 7 declared;
it now removes later version markers and checks migration through schema 7.
The failed check is retained; the corrected rules-7/rules-8 check passes,
including actual timed rounds, twice-chunk read limits, replay rejection and
schema-7 migration. Campaign g still missed quorum: a full range deadline and grant freshness
expiry left only two completed observations. It was interrupted after diagnosis.
The source service now processes at most four requests concurrently, matching
the existing ingress limit, and cancels abandoned RPC construction under the
existing seven-second ceiling. The actual loopback RPC bound/cancellation check passes: four builders run,
a fifth waits, abandoned work frees its slot and shutdown closes all blocked
connections. Strict workspace lint and native rebuild pass. Campaign h with the bounded concurrent source completed crash recovery,
consenting replacement copy, original-provider loss and two leases, each with
charge 5/refund 5 and three paid witnesses. Exact 80-credit ceiling allocation,
no third attempt, account/sequence conservation and Stop assertions passed.
Individual witness misses remain recorded. The subsequent GTK preview could not
obtain all role quotes, so the combined campaign failed. Its retained journal
inspection confirms both finalized outcomes and the stopped exhausted policy.
The earlier separate actual GTK check passed. The full local baseline passes. Offline optimized musl workspace binaries and
examples build successfully. Public30 packaging, static compilation and extracted-package verification later
passed as recorded below. Combined release-binary campaign i then failed on
replacement capacity contention. Public29 and earlier immutable artifacts do not
include this work. No installed or external gate is accepted.

### Paid validation — typed scope kernel started (ADR 0095)

A separate read-only validation job binds the exact proposal digest, proposer,
model, adapter, network/assignment and payer/provider. It funds exactly one suite
execution and rejects proposer execution/review, self-work and cross-scope
substitution. Existing worker and persisted runtime/model identities remain
unchanged. Two focused scope/accounting checks pass, along with strict workspace lint. No broker purpose, peer quote,
dispatch, payment or desktop validation route is enabled by this kernel;
those integrations and real executed validation remain unfinished.

After the public30 freeze, source work adds a bounded typed validation transcript
and a separate purpose-6 broker envelope parser. A complete positive or negative
verdict is derived from the existing fixed event collector; proposal, job, intent,
work line and start nonce are bound separately. These bytes are not registry or
execution authority, and existing ingress still rejects them. Two focused protocol checks pass. The explicit local broker route and independent
daemon proof preparation are now implemented with owner opt-in and signed-proposal
checks. Fifteen existing/new admission checks pass, including actual application
transitions under signed synthetic headers, proposal/scope substitution rejection
and one-use persistence across restart/profile changes. A first test failed because
it moved its durable clock forward before returning to an earlier time; that test
ordering was corrected and the failure retained. No model was executed by these
checks. Strict workspace lint passes. The full local baseline, including the new hint
checks, passes. Peer quotes, provider/reviewer
execution, payment and desktop integration remain unfinished. All of this continuation
is outside public30. The custody capacity cancellation/timeout check also passes. Offline optimized
musl workspace binaries and examples build successfully (2m59s). Public31 is
being packaged with the capacity correction and local validation broker route;
the full baseline remains running and no installed/combined-peer success is claimed.

### Frozen public31 capacity/broker candidate — 2026-11-07

Unsigned `dist/dainet_0.2.0~public31+source20261107_amd64.deb` is frozen with
SHA-256 `7a676c2b28cf2f635fc63a9c9090aadff220bb5a34c3d1900930fba9a2d0796a`.
Its [freeze manifest](public/evidence/completion-20261107-public31-freeze.json)
binds 1,326 files to source tree
`3d410916a6b34f804fe90b446f9faf9368daf87abe0bf6d62cf6d60f8ff433e6` and dirty HEAD
`ca97d008931ba77a8fb786a81d8dcd47f5b64336`. Source archive SHA-256:
`ec35556bc4a45878f0d797ee7b73d0e3acffa6f89f5e8af5f99731f0ecaf12af`.
This adds the bounded pre-start custody capacity wait and typed validation
transcripts/local broker authorization to public30. Focused checks, strict lint
and offline static compilation pass. The [full local baseline](public/evidence/completion-20261107-public31-baseline.log)
and [extracted-package checks](public/evidence/completion-20261107-public31-extracted.log)
pass. The [combined replacement-custody/GTK campaign j](public/evidence/completion-20261107-replica-peer-j-result.json)
passes against these frozen optimized binaries. Four local validators and 13
daemons complete requester crash recovery, consenting three-chunk replacement
copy, original-provider loss and two 70,001-byte/30-second leases, each charged
5/refunded 5 with three paid reviewers. Exact allocated ceiling 80, no third
attempt, balance/sequence conservation and Stop pass. Actual GTK default Cancel
preserves balances and consent; confirm/inspection/Stop pass. Individual witness,
transport and post-settlement continuation errors are retained in node logs. This
is same-host candidate evidence, not independent/installed/public acceptance.
Public30 and earlier frozen packages/source archives are preserved.

### Frozen public30 finite-custody candidate — 2026-11-07

Unsigned `dist/dainet_0.2.0~public30+source20261107_amd64.deb` is frozen with
SHA-256 `52f5eca0d7c19ed866ad1948e0a523dc367bde6075c198ad05582f444c1f7f38`.
Its [freeze manifest](public/evidence/completion-20261107-public30-freeze.json)
binds 1,309 files to source tree
`5b22ae1fa984162da8cdc20c117ea26c7963337f36b0fd94290524c2566f5f60` and dirty HEAD
`ca97d008931ba77a8fb786a81d8dcd47f5b64336`. Source archive SHA-256:
`0143009b58964f1b96cb7e11d51ed9d15e3b24ea114fd57039ee77ff853bd4af`.
It includes finite custody consent/archive/CLI/GTK coordination, bounded source
concurrency and read-only validation scope. Static build and focused checks pass.
The [extracted-package check](public/evidence/completion-20261107-public30-extracted.log)
passes. The [full local baseline](public/evidence/completion-20261107-replica-baseline.log)
passes. Combined release-binary peer/GTK campaign i failed after its first finalized
lease (charge 5/refund 5) and actual three-chunk replacement copy. The replacement
provider collided with volunteer cache work on the single local permit; its
claimed dispatch failed before custody admission. No combined GTK success is
claimed. The [retained result](public/evidence/completion-20261107-replica-peer-i-result.json)
binds the frozen public30 binary hashes. After the freeze, a bounded pause-aware
capacity wait is being verified; it never resets failed dispatches or admissions. Installed and external gates
remain unaccepted. Public29 and earlier frozen artifacts are preserved.

### Concurrent governed service assignments — consensus/proof kernel, after public28

ADR 0093 implements explicit application 9 / rules 8 with the existing bounded
64 governance policy slots. Each has its own current assignment and monotonic
epoch; exact delayed governance approval and matching registry bytes gate new
funding. Replacing/retiring one slot leaves others intact. Original funded
assignment/committee/registry authority drains unchanged. Current slots and their
epochs survive terminal-state retirement and canonical checkpoint recovery.

A kind-7 proof commits the complete sorted slot index. Fresh durable verification
binds it to the existing pin, network, authenticated root, age and monotonic clock;
this is discovery only. Assignment/policy/registry proofs remain separate. ABCI
catalog/current-slot registry queries and explicit optional peer/source catalog
requests are wired. Empty query tag 7 preserves legacy encoding; requested catalog
responses use bundle schema 5. Recovery-only queries reject catalog state.

[Application regressions](public/evidence/completion-20261106-catalog-application-local.log)
pass all 10 cases including two-slot concurrent funding, isolated retirement,
historical proof substitution, finite refunds, exact restart and replay rejection.
[Adapter](public/evidence/completion-20261106-catalog-adapter-local.log) (7),
[settlement](public/evidence/completion-20261106-catalog-settlement-local.log) (23),
[fresh catalog](public/evidence/completion-20261106-catalog-fresh-catalog-local.log)
and [peer query bounds](public/evidence/completion-20261106-catalog-query-bounds-local.log)
checks pass. [Workspace compilation](public/evidence/completion-20261106-catalog-workspace-check-local.log)
and [strict lint](public/evidence/completion-20261106-catalog-workspace-clippy-local.log)
pass. [Evidence](public/evidence/completion-20261106-catalog-evidence.json) retains
two test compilation mistakes. These use local ordered application execution and
signed synthetic headers, not live finality, paid ML or independent operation.

[Authorization continuation](public/evidence/completion-20261106-catalog-authorizers-evidence.json)
now adds explicit rules-8 funding/start/result/cancellation/runtime authorization,
shared payer sequence exclusion, signed terminal archives and scheduler retention.
Typed transfer/custody grants retain their original rules through renewals, actual
timed sampling, offers and decisions. Focused old/new-rule checks and strict
workspace lint pass. Daemon service contexts, retirement and operator tools carry
the explicit rules. Two fixture construction failures and a missing test accessor
are retained. Source per-reservation policy routing uses bounded unverified hints;
consumer proofs remain mandatory. Actual cross-slot transport is not yet checked.

[Catalog integration continuation](public/evidence/completion-20261106-catalog-integration-evidence.json)
adds bounded eight-slot transport pages, complete exact-head discovery caching,
model-specific current registry selection, selected-slot funding, CLI/GTK model
selection and independent broker catalog verification. Profile schema 8 now
explicitly selects application 9/rules 8 with identify/7 epoch announcements;
genesis specification schema 7 creates this opt-in candidate. Legacy pins remain
unchanged. The complete broker cache requires every current slot proof under its
own fresh durable witnessed head; disabled, unknown and ambiguous model authority
fails closed. Original funded authority remains separate.

The [four-validator catalog run](public/evidence/completion-20261106-catalog-live-result.json)
passed concurrent funding in two slots, exact scoped source proofs, isolated
retirement, restart and finite deadline refunds. The broker check additionally
verified the captured actual signed headers and rejected incomplete/reordered/
corrupt proofs and retired model authority. The run uses same-host validators,
not independent public operators. Old-rule broker, real private daemon registry
routing and actual GTK regression checks pass. Initial compilation and publication
failures are retained. Subsequent schema-8 daemon/P2P/GTK, baseline and candidate results follow below.
Installed catalog evidence has not run.
The [actual schema-8 four-validator/12-daemon GTK run](public/evidence/completion-20261107-catalog-peer-gtk-result.json)
now passes discovery/review of two service slots, default-Cancel selection,
cancelled funding with unchanged account/history, a 70,001-byte transfer through
the nondefault slot, final charge 5/refund 5 from a 10-credit reservation, exact
outcome recovery after restart, and quorum retirement of that selected slot while
custody remains available. Previously completed history survives retirement.
The content and registry admission are generated fixtures; this is not paid ML,
installed, independent or Internet evidence.

The first peer run timed out during catalog synchronization; the second reached
one-use admission but hit the unchanged provider execution deadline while readers
mixed catalog and account heights from separate files. Both were interrupted
after diagnosis, preserving journals/logs and no completion claim. Fresh inline
proof reuse removes a fetch round. Balances, reservations and the verified complete
catalog now publish atomically, with the separate cache used only for routing.
The fresh third run passes without relaxing deadlines or admitting twice.
[Focused projection/cache, admission and strict lint evidence](public/evidence/completion-20261106-catalog-integration-evidence.json)
is retained. The offline static workspace build and
[full local baseline](public/evidence/completion-20261107-catalog-baseline.log) pass.
Public29 is frozen; installed catalog checks have not run. Paid validation/pipeline, complete public totals,
private paid-history retention, funded network-wide persistence and external gates
remain open.

### Frozen public29 concurrent-catalog candidate — 2026-11-07

Unsigned `dist/dainet_0.2.0~public29+source20261107_amd64.deb` is frozen with
SHA-256 `41fa8ab3e9e97241a8a816d3da76b708b3ef204dd2207c7ffce4ec96fc2f401c`.
Its [freeze manifest](public/evidence/completion-20261107-public29-freeze.json)
binds 1,236 source files to tree SHA-256
`5302a8353d7b5d407bc19de7b48ae3855ce99cc716b3c1028e5285413ef5d69e`
and dirty HEAD `ca97d008931ba77a8fb786a81d8dcd47f5b64336`.
The source archive SHA-256 is
`83424ea16bebac13c966781a4f832f6e6a16f20a37905aafd8fa5bf509618feb`.
Static workspace build, focused/local peer checks, the full local baseline and
[extracted-package verification](public/evidence/completion-20261107-public29-extracted.log) pass. The package includes catalog, cache
repair and assignment-rotation guides. It is not installed, production signed or
externally accepted. Earlier frozen candidates remain preserved.

### Owner-approved public cache repair — integrated source, after public27

ADR 0092 implements a separate unpaid owner-local repair path. It uses current
fresh governed admission, explicit root/storage/resource consent, a bounded
response budget including failed attempts, one content-capacity slot and owner
pause/schedule/battery/idle/RAM/disk/bandwidth/time limits. Donor advertisements
are only hints; failed donors rotate and successful donors are preferred. Existing
verified partials survive interruption. Public mode cannot use private reward or
custody messages. No automatic public spending or earnings is enabled.

The [actual four-validator/12-daemon CLI check](public/evidence/completion-20261106-cache-cli-result.json)
passes donor loss, Pause, resumed verified repair of 70,001 generated bytes and
unchanged public account/sequence with no paid requests or custody observations.
The [actual source GTK run](public/evidence/completion-20261106-cache-gtk-result.json)
passes default-Cancel/unchanged configuration, explicit enable/restart consent,
verified repair, stop/remove-selection/storage-disable reviews and preservation
of files/credits. These are same-host generated-content runs with synthetic
registry admission, not installed or independent public evidence.

[Focused authorization](public/evidence/completion-20261106-cache-authorization-local.log),
[full response-budget reservation](public/evidence/completion-20261106-cache-frame-budget-local.log)
and [affected strict lint](public/evidence/completion-20261106-cache-clippy-local.log)
pass. The offline static rebuild, extracted public28 package checks and
[full local baseline](public/evidence/completion-20261106-cache-baseline-local.log)
pass for the compiled cache source before ADR 0093 changes. The
[evidence manifest](public/evidence/completion-20261106-cache-evidence.json)
retains the initial donor starvation, incomplete API fixture, overlong GTK socket
path and one 120-second resumed-repair timeout. The fresh diagnostic GTK run passed
without extending its deadline or runtime limits; no recovery SLA is accepted.

[Owner controls and limits](public/OWNER_CACHE_REPAIR.md) are documented. Storage
sharing exposes all stored model metadata/content; selecting repair roots does
not narrow that serving inventory. Disable/remove retains files and short local
cache protection expires. Network-wide funded placement/renewal, installed repair
and independent P11 acceptance remain open. These changes are outside public27.

### Frozen public28 cache-repair candidate — 2026-11-06

Unsigned `dist/dainet_0.2.0~public28+source20261106_amd64.deb` is frozen with
SHA-256 `9514ce050e3a0c444f6e0b215f8daf1514491ccadd2f3b561fc9871a2eaa1bbf`.
Its [freeze manifest](public/evidence/completion-20261106-public28-freeze.json)
binds 1,146 source files to tree SHA-256
`bd792b53ca2c1f47ca4a61ee53ce126710b5e4c9d844d954bdf6815f448ab026`
and dirty HEAD `ca97d008931ba77a8fb786a81d8dcd47f5b64336`.
[Extracted checks](public/evidence/completion-20261106-public28-extracted.log)
pass binary hashes, Python compilation, contents and the actual controlled
operator decision workflow. The offline static build and focused cache
CLI/GTK/authorization/budget/lint checks pass. The full local baseline passed before the later ADR 0093 source changes.
Public28 has not been installed or production signed. It does not supply public
infrastructure, funded automatic placement, validation or pipeline completion.
Prior frozen artifacts and owner state remain preserved.

### Frozen public27 custody candidate — 2026-11-06

Unsigned `dist/dainet_0.2.0~public27+source20261106_amd64.deb` is frozen with
SHA-256 `d1ec392fc9298d6e0670c4cc68c342aa5fee79077bed4e7f6629fbae66249ea9`.
Its [manifest](public/evidence/completion-20261106-public27-freeze.json) binds
1,126 exact source files to source-tree SHA-256
`6c5293081e9b5052fd19c1242a897d7b87e57216f8b452e3b3fe5d6b2c9debca`,
retaining dirty HEAD `ca97d008931ba77a8fb786a81d8dcd47f5b64336`.
The [extracted-package check](public/evidence/completion-20261106-public27-extracted.log)
passes binary hashes, Python compilation, package contents and the actual controlled
operator decision workflow. The full local source baseline and offline static
build pass; source custody CLI, GTK and pre-vote witness crash/recovery pass as
detailed below. Public27 has not been installed or production signed. Earlier
frozen candidates, owner keys/journals/VMs and the installed host service are
preserved. Remaining source requirements and all external gates stay open.

### Funded custody — source implementation in progress, 2026-11-06

ADR 0091 now has canonical exact-byte-seconds jobs, separate custody runtime/suite,
three signed challenge/response rounds, an actual monotonic timed observer, and
expiring exact-chunk cache leases. Focused settlement and store checks pass,
including real 30-second observation, corruption/clock shortcuts, schema-1-to-2
migration, restart, expiry and GC/lease concurrency. Cache leases confer no
execution or financial authority.

Typed provider starts, one-use provider/reviewer admission, immutable offer
publication, retained revocation checks and same-live-grant renewal are implemented.
The original transfer/inference provider boundary still rejects execution after a
result. Only an existing custody provider grant can continue after its exact offer.
Reviewer signing consumes its private actual observer; arbitrary signed wire
transcripts cannot substitute for local execution. Provider sample reads require
an exact finalized assigned witness/start, bound rounds and nonces, and cap bytes
including retries. The [reference checks](public/evidence/completion-20261106-custody-authority-reference-local.log)
pass all 15 cases, including actual 30-second custody observation from the verified
store with mid-session fresh proofs, nonce replay/byte limits and restart denial.
They use actual application proofs under signed synthetic headers, not live peers.
[Evidence and preceding fixture failures](public/evidence/completion-20261106-custody-evidence.json)
are retained. Affected strict lint passed before the last provider-test expansion.

Historical quorum observation/adjudication and durable transcript retention are
now implemented. [Focused checks](public/evidence/completion-20261106-custody-history-adjudication-local.log)
pass actual timed observer history save/restart, immutable schema-4-to-5 migration,
unknown-scope rejection, original historical quorum binding after governance
rotation, replay denial across restart and ordered-book adjudicated payout from
finite payer funds. The historical quorum signatures are generated fixtures,
not independently observed storage. [Scheduler regressions](public/evidence/completion-20261106-custody-history-scheduler-local.log)
and [affected strict lint](public/evidence/completion-20261106-custody-history-clippy-local.log)
pass. Separate opt-in byte-second prices, canonical quote specification v4 and
revision-bound CLI/GTK pricing review are implemented. [Real private daemon management](public/evidence/completion-20261106-custody-prices-management-local.log)
and [actual GTK review/cancel/save/restart/disable](public/evidence/completion-20261106-custody-prices-gtk-local.log)
checks pass without enabling sharing or changing inference prices. These checks
precede peer execution integration.

The custody peer handler, provider lease/session, timed witness client, historical
retrieval, settlement worker, payer approval/history and desktop storage review
are now wired in source. Initial affected strict lint passed before the final
approval/UI/continuation changes. Owner pause, schedule, battery, RAM reserve,
time, bandwidth, content capacity and exact cache leases remain required.
The [actual four-validator/12-daemon custody campaign](public/evidence/completion-20261106-custody-live-result.json)
now passes three timed full-chunk observations spanning 33–39 seconds for a
30-second lease of 70,001 generated bytes (2,100,030 byte-seconds). Actual quorum
settlement charged 5/refunded 5 from 10 reserved under a maximum debit of 40;
payer restart preserved the identical result. One of four witnesses hit a
transport deadline and did not vote; the other three completed the funded quorum.
This is same-host execution with generated content and synthetic registry admission,
not independent physical custody, useful ML validation or public acceptance.

Failed campaigns a–g are retained in the [evidence manifest](public/evidence/completion-20261106-custody-evidence.json).
They exposed quote height skew, ambiguous offer submission, proof preparation in
a one-second handler, and blocking refreshes during finite sample deadlines.
Exact offer retries, bounded sample preparation/polling, four-task public handler
isolation and between-sample reviewer refreshes preserve one-use authorization,
owner limits and all signed timing requirements. Every sample operation still
rejects expired authority and retained revocation. The three focused custody
authority checks and [26 daemon regressions](public/evidence/completion-20261106-custody-daemon-regression-local.log)
pass. The complete [local scripts/check.sh baseline](public/evidence/completion-20261106-custody-baseline-local.log)
now passes build, format, workspace tests, strict lint, controlled decisions,
version commands, identity/discovery/store and management integration for this
source, including the final sample scheduling changes.

The [actual source GTK campaign](public/evidence/completion-20261106-custody-gtk-result.json)
also passes default-Cancel with unchanged balance/history, explicit funding,
all four timed observations, charge 5/refund 5, displayed result/history and payer
restart. [Witness crash/restart/drain](public/evidence/completion-20261106-custody-restart-b-result.json)
also passes: kill after saving observation but before staging a vote; reuse the
exact observation and admission before quorum; complete charge 5/refund 5; verify
the exact admission in its node-signed terminal archive. The preceding restart-a
run settled but failed a test assumption that terminal admissions remain live;
its failed result is preserved. Installed custody and cancellation/dispute campaigns
have not run. The [offline pinned-container static build](public/evidence/completion-20261106-custody-static-build-local.log)
also passes. The unsigned public27 candidate above is frozen and its extracted checks pass.
Installed public27 checks have not run. Automatic public funded replica repair remains unimplemented; the old replication
loop uses private lease/evidence messages and is not public payment authority.
Public persistence is not accepted. All custody work follows frozen
public26 and is included in public27. Later repair work is outside that freeze.


### Funded transfer daemon integration — 2026-11-06, locally verified candidate source

Following ADR 0090, separate opt-in byte prices and quote specification v3 now
bind exact content, recipient and byte units. Actual private-daemon management and
GTK pricing review/cancel/apply/disable checks passed before delivery integration
(`.build/transfer-quotes-20261106-management.log` and `-gtk.log`). Transfer quotes
can cache authenticated model metadata without downloading content or funding.
The Models page now offers a separate exact-byte/max-debit review and confirmation.
The new approval, peer range session and immutable receipt journal are wired into
the existing requester and provider workers. Scheduler schema 4 preserves exact
receipts until authenticated terminal retirement. It does not reset trust or
migrate old profile pins. Receipt recovery requires the original durable one-use
admission; it cannot restore an execution grant. Owner sharing/storage, pause,
schedule, battery, RAM reserve, free disk and transport limits remain enforced.

Local affected protocol/scheduler/daemon regressions pass, as do focused typed
wire/receipt integrity, migration, restart and immutable-history checks. The
finality transfer fixture now also verifies committee decision signing, malformed
input rejection and one-use persistence across restart using real application
proofs and signed synthetic headers. Affected strict lint passed before adding
the last resource-limit wiring. These checks are development evidence only.

The [actual four-validator/12-daemon loopback campaign](public/evidence/completion-20261106-transfer-integration-live-small.log)
now passes exact peer delivery of 70,001 bytes, explicit consent rejection,
repeat-identical approval, funded committee settlement, charge 5/refund 5 from
10 reserved under a maximum debit of 40, verified recipient content and identical
outcome after payer restart. [The result](public/evidence/completion-20261106-transfer-integration-live-small-result.json)
records exact binary hashes. Its registry votes and content are generated fixtures,
not useful ML validation or independent operators. The earlier attempts a–j are
retained in the [integration evidence manifest](public/evidence/completion-20261106-transfer-integration-evidence.json).
They exposed fixture readiness, finality contention, ambiguous start submission
and subsecond clock handling. The daemon preserves and resubmits exact signed
start bytes, retries bounded pre-admission proof failures, and retains one-use
execution protection. Committee attempts remain retryable before verifier admission.

A subsequent source increment adds continuation of the same live transfer grant
under fresh original proofs and its exact durable admission. It cannot revive an
expired session, enlarge its freshness policy or extend the owner's absolute time
limit. Focused scope/expiry/retained-revocation checks and affected strict lint pass.
The [larger live case](public/evidence/completion-20261106-transfer-integration-large-result.json)
passes 4 MiB in approximately 57 seconds across the 30-second header-age window,
charge 7/refund 5 and identical payer restart. A preceding 12 MiB attempt reached
the 120-second owner limit, stopped without a receipt, and is retained as a failed
completion run. The [actual source GTK flow](public/evidence/completion-20261106-transfer-integration-gtk-result.json)
passes default-Cancel review with unchanged balance/sequence/history, confirmed
70,001-byte delivery, charge 5, result display and saved history/restart. These runs
precede a final retry-byte-boundary tightening. The [provider receipt-crash run](public/evidence/completion-20261106-transfer-integration-provider-crash-result.json)
also passes: SIGKILL after immutable acknowledgment storage and before result
staging, restart with the same admission journal, charge 5/refund 5 and identical
payer outcome after restart. No range grant is recreated. The [full baseline](public/evidence/completion-20261106-transfer-integration-baseline.log)
passes workspace build/tests/strict lint, controlled decisions, versions and real
daemon identity, TCP/QUIC discovery, storage and management checks. The two public
capability transport tests remain intentionally ignored by this baseline, with
their separately recorded isolated-container evidence retained. A subsequent
per-range check now stops delivery on a locally observed revocation under the
original authenticated registry scope. Its [focused checks](public/evidence/completion-20261106-transfer-integration-live-revocation-tests.log),
[affected strict lint](public/evidence/completion-20261106-transfer-integration-live-revocation-clippy.log)
and [final actual GTK/settlement/restart run](public/evidence/completion-20261106-transfer-integration-gtk-final-result.json)
pass. The [offline static workspace build](public/evidence/completion-20261106-transfer-integration-musl.log)
also passes. Frozen unsigned [public26](public/evidence/completion-20261106-public26-candidate.json)
includes this transfer increment. Package SHA-256 is
`9433216c0faca65e4639283214cc7f9b836a98f4706ee917109beb33ddb6838f`;
its [extracted package/operator workflow](public/evidence/completion-20261106-public26-extracted-local.log)
passes. This candidate annotation follows its source freeze. Installed transfer
checks have not run; public25 and earlier artifacts remain unchanged. Custody,
validation, pipeline, complete public account totals and external acceptance remain
open. No public milestone is marked accepted by this local development evidence.

### Typed funded transfer authorization — 2026-11-06, integration in progress

ADR 0090 adds distinct transfer job/runtime/suite and recipient-signature domains.
Jobs bind paying destination, distinct provider, admitted manifest, sorted unique
content hashes and exact byte limits. The recipient streams actual bytes through
existing content-ID hashes before acknowledging the exact intent/work/start nonce.
The [delivery/accounting checks](public/evidence/completion-20261106-transfer-delivery-settlement-local.log)
pass corruption, truncation, duplicate/oversized/reordered frames, self-work,
wrong keys/scopes and canonical encoding rejection. An actual rules-7 book accepts
the signed result and exact committee certificate: 70,001 generated storage bytes
pay 68 provider credits plus 3 reviewer credits, leaving the payer 29 of its
original finite 100. Checkpoint restoration and replay preserve conservation.
This is local library/accounting evidence with synthetic participants, not public
finality, an admitted useful ML model, or independent transfer verification.

The [finality authorization checks](public/evidence/completion-20261106-transfer-admission-local.log)
use real application proofs with signed synthetic headers. They pass typed start
scope, unchanged legacy role rejection, restart-identical saved signatures,
stale/rollback rejection, exact manifest/content and registry checks, durable
one-use admission, recipient-bound result signing, and preservation of a locally
observed revocation when an older certificate is supplied. The [earlier shared
reference regression](public/evidence/completion-20261106-transfer-reference-regression-local.log)
passed 12 tests before adding the admission fixture; affected [strict lint](public/evidence/completion-20261106-transfer-clippy-local.log)
passes on the complete increment. Initial fixture compile errors and a deliberately
incorrect restart clock are retained in the [evidence manifest](public/evidence/completion-20261106-transfer-evidence.json);
the passing reruns above correct the fixtures without relaxing the guards.
The [full workspace baseline](public/evidence/completion-20261106-transfer-baseline-local.log)
passes build, all workspace tests (including the final 13 reference proof tests),
strict lint, version commands, controlled decisions and actual daemon identity,
TCP/QUIC discovery, storage and management checks. The two public capability
transport tests remain deliberately ignored here and retain their separately
recorded network-disabled-container evidence. This baseline covers the typed
authorization increment before the subsequent transfer-quote integration.

These changes follow frozen public25 and are not in that artifact. The later integration entry above supersedes its source-only dispatch, quotes,
receipt and committee wiring gaps; the small verified loopback transfer is recorded above. No transfer endpoint/default
or automatic assignment change is enabled. Custody, validation and pipeline
public paths remain incomplete; private receipts still confer no public authority.


### Explicit discovery replay epochs — 2026-11-06, source integration

ADR 0089/profile 7 adds domain-separated discovery envelopes whose authenticated
five-minute epoch and at-most-60-second lifetime permit safe replay-state retirement.
Legacy profiles/envelopes/security journals and application 8/rules 7 remain
unchanged. The separate owner-bound capability journal retains active nonce/sequence
floors and 32 signed aggregate archives, with bounded sealed export/verification.
There is no history import, credit authority or automatic profile-pin migration.

The [focused protocol/replay checks](public/evidence/completion-20261106-capability-epoch-focused-local.log)
and [refreshed archive checks](public/evidence/completion-20261106-capability-epoch-archives-local.log)
pass 4,096 generated identity records, capacity exhaustion/recovery across controlled
clock epochs, 34 archive batches/32 retained, stale writers, replay, nonce reuse,
wrong owner, restart, clock rollback, altered archives and sealed export tampering.
These are local security fixtures, not 4,096 deployed peers or an observation period.
The [actual TCP/QUIC checks](public/evidence/completion-20261106-capability-epoch-transport-local.log)
pass profile-7 capability exchange and legacy namespace separation inside a
network-disabled container. The [first container loader failure](public/evidence/completion-20261106-capability-epoch-loader-failure-local.log)
used an incompatible libc; the passing rerun uses the existing compatible image.
These two tests are intentionally ignored by the ordinary workspace command to
prevent public-mode AutoNAT/UPnP from probing outside a development container.
[Affected strict lint](public/evidence/completion-20261106-capability-epoch-clippy-local.log)
passes. The [actual bootstrap/profile generator](public/evidence/completion-20261106-capability-epoch-bootstrap-result.json)
selects profile 7 with a different pin while preserving byte-identical rules-7
genesis. The [combined baseline](public/evidence/completion-20261106-capability-epoch-baseline-local.log)
passes workspace build/tests/strict lint, version commands, controlled decisions,
identity restart and actual legacy TCP/QUIC/storage/management smoke checks,
including explicit profile-7 first-join pin/privilege rejection. The separately run
epoch transport checks above cover the two intentionally ignored tests.
The [static workspace build](public/evidence/completion-20261106-capability-epoch-musl-local.log)
also passes. Frozen unsigned [public25](public/evidence/completion-20261106-public25-candidate.json)
has package SHA-256 `1b38dece469ee22a5badf1405aa40215e0e7e20be86e954f199c2785d21bc63f`
and includes this increment. Its [extracted package/operator workflow](public/evidence/completion-20261106-public25-extracted-local.log)
passes. Public25 installed/profile-7 operation has not been tested; public24's
installed paid GUI evidence does not claim coverage of these new bytes. This
candidate/result annotation was added after the public25 source freeze.

Current-epoch identity flooding can still exhaust bounded capacity; no Sybil,
Internet, independent-operator or production acceptance is claimed. Existing
public24 artifacts remain frozen. Additional paid contribution classes, installed
rotation/recovery and GPU broker isolation remain open.

### Frozen public24 — 2026-11-06, installed rules-7 GTK paid flow passes

ADR 0088 now retries exact signed advisory requests at most three times per role,
with original expiry checks, unchanged transport bounds and a 30-second total
peer-quote limit. No retry reserves funds or changes the terms. The [focused checks](public/evidence/completion-20261106-quote-retry-focused-local.log)
pass exact-byte reuse, attempt exhaustion, expired-request rejection and immediate
failure on malformed successful replies. [Daemon all-target strict lint](public/evidence/completion-20261106-quote-retry-clippy-local.log)
and the [static build](public/evidence/completion-20261106-quote-retry-musl-local.log)
pass. The first focused invocation used the binary name as a Cargo package name
and failed before compilation; its log is retained.

Frozen unsigned [public24](public/evidence/completion-20261106-public24-candidate.json)
has package SHA-256 `f51ece8e7388c448926928f6fa963debb9f327998644597982c1433c8a966687`.
The [exact payload comparison](public/evidence/completion-20261106-public24-payload-comparison.json)
finds only the daemon and status document changed from public23; 64 regular payload
files are identical. This is not a new installed-matrix acceptance.
The [first public24 paid GTK attempt](public/evidence/completion-20261106-public24-paid-failure-local.log)
exhausted quote retries before approval. Provider/reviewer offers were persisted;
some adjudicator offers were absent. Separate signed-inventory requests reached
the peers. Host RAM was nearly full and swap exhausted. The ten controlled VMs
were cleanly rebooted with [3 GiB RAM each](public/evidence/completion-20261106-public24-vm-memory-change.json),
retaining disks, identities, profiles, journals, ports and the 2 GiB worker limit.
The [same-package/same-journal rerun](public/evidence/completion-20261106-public24-paid-gtk-local.log)
passes the actual installed rules-7 GTK workflow: cancel before approval preserves
credits/sequence/request history; confirmed signed quotes fund real trained CPU
execution; the answer is “The capital of France is Paris.” The reviewed maximum
is 40, the finalized charge is 11 and refund 29. The provider GUI displays 8 earned
credits; requester result/history/finalized debit and daemon restart recovery pass.
The [result](public/evidence/completion-20261106-public24-paid-gtk-result.json)
records all ten preserved identities/configurations/journal inodes. This uses real
systemd/Polkit with scoped disposable test authorization, four local validators and
ten same-host peers; it is not independent Internet or production evidence.
The [extracted candidate/operator workflow](public/evidence/completion-20261106-public24-extracted-local.log)
also passes. No peer-operated or production gate is accepted. This entry is after
the public24 source freeze. Installed assignment rotation, completed expired-trust
recovery, CUDA broker isolation and the additional public contribution classes
remain open. The combined baseline predates the retry change; focused retry tests,
affected strict lint, static build and actual installed paid work cover this increment.

### Frozen public23 candidate — 2026-11-06, installed baseline passes

Unsigned `dist/dainet_0.2.0~public23+source20261106_amd64.deb` has SHA-256
`960d8ec0f1a76a8b209070e52ee9c2e2783bd9104fd17190387f5be1e15d3f69`.
Its [frozen manifest](public/evidence/completion-20261106-public23-candidate.json)
binds 955 source files, the preserved dirty tree and the exact source archive.
The [static build](public/evidence/completion-20261106-public23-musl-local.log)
and [extracted operator workflow](public/evidence/completion-20261106-public23-extracted-local.log)
pass. This candidate includes rules-7 retirement, schema-14 trust recovery,
scheduler schema-3 local history, CUDA allocation/adapter and verified resumable
runtime downloads. It is not accepted production.

Only isolated copies under `.build/completion-20261106-public23-packages` were
signed with a newly generated disposable test key. The frozen candidate and all
previous releases remain unchanged and unsigned by this test process. Clean Ubuntu 22.04/24.04 and Debian 12 installation/GTK/signed-update/restart/
uninstall/purge checks pass in the [local installer matrix](public/evidence/completion-20261106-public23-installer-result.json).
A separate [clean Ubuntu 24.04 trained-CPU check](public/evidence/completion-20261106-public23-trained-local.log)
also passes actual setup failure/retry/dedup/disconnect, exact catalog-selected
cached-wheel verification, marker repair, useful CPU model activation, GUI result
and cancellation, isolation/limits, active upgrade and broker-crash recovery.
These are local installed candidate checks with real systemd/Polkit and disposable
scoped test authorization; no human password-dialog or independent operator claim.
The [private-clone attempt](public/evidence/completion-20261106-public23-paid-failure-local.log)
correctly rejected old fixtures that already contained public trust. A separate
[fresh ten-VM run](public/evidence/completion-20261106-public23-paid-fresh-failure-local.log)
installed all roles and admitted the actual model, but failed before quote
approval. A [same-journal resume](public/evidence/completion-20261106-public23-paid-resume-failure-local.log)
preserved every identity, configuration and journal and isolated a peer transport
timeout. Read-only inspection found issued quotes on some roles: delivery/reply
loss was ambiguous, not permission to fund. Neither run passed paid GUI work.
ADR 0088 adds exact-envelope bounded advisory retries, currently under focused
verification; this source change is after the frozen public23 snapshot.
Installed rules-7 paid GTK, rotated assignments, completed trust recovery and CUDA
broker isolation are not yet verified. External gates remain peer-owned/pending.
This ledger entry was added after freezing and does not claim to be inside the
archived source snapshot.

### CUDA onboarding and bounded local activity — 2026-11-06, in progress

ADR 0086 adds a separate trained CUDA adapter/environment, UUID-bound whole-device
allocation and reviewed GTK controls. CPU paid-runtime files are unchanged from
HEAD. Exact wheel catalogs cover Python 3.10/3.11/3.12; private resumable downloads
check pinned lengths/hashes before publication. The [actual HTTPS interruption/resume check](public/evidence/completion-20261106-runtime-downloader-local.log)
passes cached corruption, unsafe path and changed-URL rejection. The first catalog
check needed the official CPU download-r2 host added to its allowlist.

The [real GTK/native-GPU allocation check](public/evidence/completion-20261106-cuda-gtk-allocation-local.log)
passes review/cancel, exact UUID/full-capacity allocation, restart, disable and
unchanged sharing against a disposable daemon. The [helper boundary](public/evidence/completion-20261106-cuda-helper-local.log)
and [GTK regression](public/evidence/completion-20261106-cuda-desktop-local.log) pass.
The first regression invocation lacked the Xvfb path; the recorded passing rerun
uses the existing isolated X server. These checks do not establish GPU inference
or installed isolation. All 3,955,842,553 pinned CUDA wheel bytes downloaded with verified resume after
HTTPS timeouts and [installed offline](public/evidence/completion-20261106-cuda-development-install-local.log)
into a separate development environment. The [actual GTX 1650 Ti check](public/evidence/completion-20261106-cuda-hardware-reference-local.log)
passes upstream token equality, repeated useful output/EOS, GPU allocator bounds
and process cancellation (163 ms). Both runs allocated 596,947,456 GPU bytes and
reserved 618,659,840; measured generation/loading inside the adapter was 2.777 and
2.816 seconds, excluding process/import time. The reference runs use a read-only,
network-disabled container limited to two CPUs and 4 GiB RAM; the [single-request 2 GiB RAM check](public/evidence/completion-20261106-cuda-hardware-2g-local.log) also passes (2.716 seconds inside the adapter). A second [kernel-limit capture](public/evidence/completion-20261106-cuda-hardware-kernel-limits-local.log) confirms memory.max 2,147,483,648, memory.peak 1,045,225,472, zero swap, two CPU equivalents and 128 tasks, with matching output (2.657 seconds). This is constrained direct hardware evidence, not installed
broker isolation or paid CUDA authority.

The [actual pinned-artifact import](public/evidence/completion-20261106-cuda-catalog-import-local.log)
confirms distinct CPU/CUDA manifest IDs, identical artifact bytes, unchanged CPU
catalog description and no implicit execution/sharing. Forty exact dependency
[notices](public/evidence/completion-20261106-cuda-notices-local.log) were extracted
from verified wheels; the full 1,471,709-byte CUDA notice now displays in the
[real GTK check](public/evidence/completion-20261106-cuda-gtk-notices-local.log).
The frozen public23 installed results above supersede the earlier pending package
check. Native musl compilation first failed because the host lacks its compiler;
the pinned build container completed the static build.

ADR 0087/scheduler schema 3 separates local activity admission from private paid
history and archives only expired terminal zero-budget/zero-unit local jobs without
receipts. It retains 256 recent terminal jobs, active/disputed work and 32 signed
batches, with explicit node-key export/verification and a persistent clock floor.
The [focused integration checks](public/evidence/completion-20261106-local-history-integration-local.log)
pass 1,300 local storage records, 33 archive batches/32 retained, preserved active
and receipt-bearing records, stale writes, wrong key, restart and tampering. These
are history fixtures, not executed ML or financial evidence. Daemon/CLI checks and
[strict workspace lint](public/evidence/completion-20261106-local-history-clippy-local.log)
pass. An initial compile needed a missing Read trait import; no failed run is
represented as passing. The refreshed [combined workspace baseline](public/evidence/completion-20261106-cuda-local-history-baseline-local.log) passes build, all workspace tests including 4,100-header retention, strict lint, controlled decisions, version commands and actual local daemon smoke checks. The [updated real GTK allocation regression](public/evidence/completion-20261106-local-history-gtk-local.log) also passes. The installed rules-7/GTK paid-work runner reached quote collection but failed as
recorded above. It supports upgrading newly cloned private-only disposable fixtures while checking identity/configuration preservation; existing public trust can never be reset/re-pinned by that shortcut. Private paid
receipt/accounting lifetime limits remain unchanged and require separate work.

No installed host service, production key or frozen package was changed. External
launch gates remain peer-owned and pending. Remaining paid contribution classes,
complete public GUI lifecycle and installed rules-7/recovery campaigns remain open.

### Explicit expired-trust recovery — 2026-11-06

ADR 0085/schema 14 now implements signed quarantined recovery, independently
approved fresh checkpoints, resumable backward header ancestry, original-pin and
conflict preservation, and a bounded signed recovery audit. The broker separately
requires root Unix-peer approval and proves its application-wide execution floor,
even when older than the profile pin. Header-only peer transport carries no trust
approval or work authority. Management, CLI and GTK preview/confirm/status/discard
are wired, with background resumption and the new desktop module included in the
package recipe. Current node trust can remain active while an expired broker
recovers. [Usage and limits](public/DURABLE_CLIENT_TRUST.md) are documented.

The focused [broker check](public/evidence/completion-20261106-recovery-broker-local.log)
passes unauthorized approval rejection, wrong target, protected old ancestry,
restart, tampered approval rejection and preserved execution markers using signed
synthetic headers. The [component checks](public/evidence/completion-20261106-recovery-components-local.log)
pass daemon, API and P2P checks, including configuration/confirmation and bounded
historical query controls. The [desktop helper checks](public/evidence/completion-20261106-recovery-desktop-boundary-local.log)
pass confirmation, revision/origin shape and exact pending-ID discard controls.
The existing [real GTK/daemon regression](public/evidence/completion-20261106-recovery-gtk-local.log)
passes; it does not exercise completed expired recovery through the GUI.

The actual [four-validator run](public/evidence/completion-20261106-recovery-live-local.log)
passes rules-7 retirement, replay rejection, restart, exact archive recovery and
historical header transport without application proofs or an available configured
checkpoint RPC. [Result metadata](public/evidence/completion-20261106-recovery-live-result.json)
labels these controlled loopback peers and synthetic work commitments precisely.
This is transport verification, not independent approval or an installed paid-ML
recovery campaign. The full [workspace baseline](public/evidence/completion-20261106-recovery-baseline-local.log)
passes build, tests (including the actual 4,100-header retention check), strict
lint, controlled decisions, version commands and local daemon smoke checks.

Missing/corrupt journals and lost local identities remain explicit errors, with no
reset shortcut. Peers must retain the historical bridge and the approved target
must remain fresh. Installed recovery, a refreshed frozen package, remaining
contribution classes, full GUI lifecycle and GPU integration are still pending.
External deployment, review, signing custody and observation gates are peer-owned
and remain unaccepted. No installed host service or frozen package was changed.


### Bounded scheduler settlement history — 2026-11-06

ADR 0084/schema 2 adds independently scoped scheduler archival for explicitly
pinned rules 7. Exact terminal proofs and local signatures gate retirement after
the final deadline plus 64 blocks. It retains 256 recent terminal scopes, pending
requester outcomes and queued/running dispatches, plus 32 signed archive records.
The deadline floor and database scope guards reject stale writers and attempts to
re-register removed work. Recent closed provider results continue delivery retries
with original assignment history after consensus removes their live holds.

The 300-scope [capacity check](public/evidence/completion-20261106-scheduler-capacity-local.log)
passes archival, pending/running preservation, second-connection stale replay,
new-scope admission, restart, exact export, wrong-key/network rejection, corruption
and trailing-byte rejection. These are never-funded storage fixtures with real
rules-7 absence proofs, not accounting or paid ML. The
[terminal integration](public/evidence/completion-20261106-scheduler-terminal-local.log)
uses actual application transitions and signed synthetic headers, including funded
terminal inclusion and broker cleanup. All 23 daemon and 13 then-existing scheduler
[checks](public/evidence/completion-20261106-scheduler-integration-local.log) pass;
the subsequent [migration check](public/evidence/completion-20261106-scheduler-migration-local.log)
passes all 14 scheduler checks and preserves legacy requests without enabling
retirement. CLI [publication checks](public/evidence/completion-20261106-scheduler-cli-local.log)
reject overwrite, symlink destinations and unverified output. Strict workspace
[lint](public/evidence/completion-20261106-scheduler-clippy-local.log) passes.
Initial capacity-fixture construction exceeded the intentional 64-active-request
cap; the fixture was corrected to complete requests as they are created. A Rust
query temporary lifetime/lint issue was also corrected before these passing logs.

Both [archive command families](public/DURABLE_CLIENT_TRUST.md) are available in
source. The preceding full baseline covers schema 13; the focused checks above
cover this later scheduler increment. No refreshed frozen installer, installed
rules-7 lifecycle, independent review or public acceptance is claimed. Legacy and
private job/receipt history retain their existing semantics and limits. Expired
trust recovery is next; other paid contribution classes, full GUI lifecycle and
GPU integration remain source work. External gates remain peer-owned and pending.

### Scoped client and broker work retirement — 2026-11-06

ADR 0083/schema 13 adds proof-gated retirement of rules-7 signed authorization
records, bounded locally signed audit archives, CLI export/verification, and
independent broker proof delivery. A signed cleanup outbox and application-wide
ancestor guard preserve execution replay protection across interruption, restart
and profile changes. Legacy work identities retain their previous limits.

The [broker check](public/evidence/completion-20261106-work-broker-local.log)
passes actual application transitions with signed synthetic headers, terminal
cleanup retry and old-profile rejection; no worker or public peers are involved.
The [verifier checks](public/evidence/completion-20261106-work-verifier-local.log)
pass premature/stale proof rejection, exact retirement, wrong-key rejection,
audit export/corruption checks and migrations. The full
[baseline](public/evidence/completion-20261106-work-baseline-local.log) passes
build, workspace tests, strict lint, controlled decisions, version commands and
local daemon smoke checks. Initial broker fixtures needed the rules-7 account
sequence and correct proof selectors; those failures were corrected before the
passing run. Additional [archive-window and pruned-ancestor checks](public/evidence/completion-20261106-work-capacity-local.log) pass
separately after this baseline: 32 retained signed records and a cached ancestor
whose raw header and ordinary retained hash are both absent.

The CLI commands are documented in [durable client trust](public/DURABLE_CLIENT_TRUST.md).
No new frozen package or installed rules-7 campaign is claimed. The scheduler's
separate provider/decision/delivery/closed-request lifetime limits were identified
and are now being implemented under ADR 0084; that module is not covered by this
baseline. Expired client recovery, other paid contribution classes, complete GUI
lifecycle and GPU integration remain development work. Peer-owned external gates
remain pending.

### Explicit terminal-state retirement and client integration — 2026-11-06

ADR 0082 adds separately selected application 8 / reservation rules 7 / profile 6.
Existing profiles and persisted rules are unchanged. Funding v3 and quote v2 bind
intent/work IDs to payer sequence and exact work scope. Closed holds retire only
after their final deadline plus 64 blocks, with an audit commitment. Unreferenced
zero-balance accounts retire at block boundaries; recreated accounts start above
all possible prior sequences. Positive balances and retained obligations remain.
Current and still-funded assignment/registry authority stays available; unused
authority can retire. Registry network scope remains pinned even if the retained
registry map is temporarily empty before replacement publication.

[Settlement/application checks](public/evidence/completion-20261106-retirement-application-local.log)
pass, including 1,030 funded scopes beyond the former 1,024-hold lifetime limit,
refunds, earned-balance conservation, old signed-start rejection after account
recreation, exact checkpoint restart and governed authority retirement. These are
signed local accounting checks, not executed paid ML. Explicit profile/quote
[checks](public/evidence/completion-20261106-retirement-protocol-local.log), eleven
fresh-proof/funding/cancellation/runtime [verifier checks](public/evidence/completion-20261106-retirement-verifier-local.log)
and the daemon's rules-7 historical signing/management/broker
[check](public/evidence/completion-20261106-retirement-daemon-local.log) pass.
The [actual four-validator run](public/evidence/completion-20261106-retirement-live-local.log)
passes rotation, retirement, exact proofs, terminal hold/account/authority
retirement, replay rejection, restart and archive recovery. Its
[result](public/evidence/completion-20261106-retirement-live-result.json) explicitly
uses synthetic commitments and controlled loopback peers.

Absence of a retired funded hold cannot establish that it was never funded.
Rules-7 `EXPIRED_UNFUNDED` reconciliation additionally requires an included payer
account whose original sequence remains unconsumed; otherwise authenticated
historical evidence is required. The focused check rejects both consumed-sequence
and absent-account substitutions. The first profile check exposed a missed schema
match, the first daemon check exposed the broker's old rule allowlist, and initial
helper/test builds exposed a custom profile method and test helper mismatch;
all were corrected before the passing logs above.

Strict workspace/all-target lint [passes](public/evidence/completion-20261106-retirement-clippy-local.log).
[Source/evidence hashes](public/evidence/completion-20261106-retirement-evidence.json)
bind this increment. The preceding full baseline covers the archive/header
increment, not these later rule edits. No installed rules-7 paid campaign, new
frozen package or independent approval is claimed. Client signed-work capacity,
authenticated expired-trust recovery, additional contribution classes, complete
GUI lifecycle and GPU integration remain development work. External gates remain
peer-owned and pending.

### Bounded replay, header retention and archive recovery — 2026-11-06

ADR 0080 preserves the exact existing consensus roots while migrating governed
application journals to canonical checkpoints and two bounded replay segments.
The local window is configurable from 64 to 100,000 blocks, with the existing
payload byte budget. Both checkpoints retain all account sequences, reservations,
used-work identities, conflicts and governed authority. Stale concurrent writers
reject across compaction. Older unavailable history is reported explicitly.
Streaming [archive commands](public/APPLICATION_ARCHIVES.md) export, verify and
restore retained replay history against a separately supplied expected root.
Recovery never overwrites an existing destination or changes client trust; it
flushes the WAL and reopens the restored journal before publication.

Seven focused application checks [pass](public/evidence/completion-20261106-archive-roundtrip-local.log),
including repeated compaction/restart, original-schema migration, held balances,
replay rejection, refunds/conservation, checkpoint corruption and archive rollback.
The [actual four-validator run](public/evidence/completion-20261106-archive-live-local.log)
passes the 64-block boundary, governed replacement/retirement, old funded history,
fresh proofs, restart and deadline refund. It then matches the exported application
root against successor headers from two controlled validators, restores a new
journal and rejects corrupted input and overwrite. The [result](public/evidence/completion-20261106-archive-live-result.json)
is controlled loopback evidence with synthetic work commitments, not paid ML or
independent operators. Affected archive/operator strict lint [passes](public/evidence/completion-20261106-archive-clippy-local.log).

ADR 0081/schema 12 bounds raw client headers and retains two authenticated local
restart seals, the original pin and immutable hashes referenced by existing work.
Clock floors, conflicts, expiration and all signed-work tombstones remain intact.
The 4,100-header verifier check passed locally, including restart, wrong identity,
expiry and tampered seals. Old migration test fixtures initially retained the new
tables while claiming an older schema; corrected fixtures pass the focused
[header](public/evidence/completion-20261106-verifier-migration-local.log) and
[work](public/evidence/completion-20261106-work-migrations-local.log) migrations.
The complete [workspace baseline](public/evidence/completion-20261106-baseline-local.log)
passed locally, including all workspace tests, strict lint, version commands and
real identity/discovery/storage/management integration. Later versioned retirement
development is not covered by this baseline.
[Source and evidence hashes](public/evidence/completion-20261106-retention-evidence.json)
bind this increment. It is not included in frozen public22.

This removes replay-log and raw-header lifetime growth, not all capacity limits.
Account/reservation/authority capacity, signed-work retirement, expired client
trust recovery, additional paid contribution classes, full installed governance/
GUI flows and GPU integration remain open. Peer-owned external acceptance remains
pending and does not block continued source development. No installed host state,
production key or public default profile was changed.

### Rules-6 installed paid inference and verified desktop updates — 2026-11-05

Owner requested completion of all remaining development and public-launch tasks.
Preserved the dirty working tree and host installation. No public gate is accepted.
The [workspace baseline](public/evidence/completion-20261105-baseline-local.log)
passed locally, including rules-6 settlement/finality checks, strict lint and real
daemon integration. This is not CI or independent operation evidence.

Rebuilt the missing pinned consensus engine with identical expected binary hash.
The new explicit application-7 option passed a
[four-loopback-validator run](public/evidence/completion-20261105-rules6-live-local.log)
covering delayed assignment/registry replacement, retirement, old funded controls,
authenticated historical/current proofs, durable client restart, consensus quorum
loss/recovery and deadline refund. The [result](public/evidence/completion-20261105-rules6-live-result.json)
binds source hashes and explicitly states that work commitments are synthetic and
no earned payments are demonstrated by that synthetic scenario. A separate
[installed paid CPU run](public/evidence/completion-20261105-rules6-paid-local.log)
now passes with ten controlled same-host Ubuntu VMs, four actual validators,
application 7/rules 6 and the real pinned SmolLM2 model. It returned “The capital
of France is Paris.” The [bounded result](public/evidence/completion-20261105-rules6-paid-result.json)
records maximum debit 40, charge 11, refund 29, total conserved supply 1000 and
exact result recovery after daemon restart. This used the public20 package and
offline verified model-cache staging; no peer-download or independent-operation
claim is made. The first run failed because freshly downloaded model fixtures
were mode 0600; the harness now grants read access only to the four public model
files and resumed the same private VM identities before any public trust existed.
Installed cancellation deadline refunds, disputes and paid governance rotation
remain unverified; this successful request does not close the whole lifecycle row.

ADR 0079 adds the desktop signed-package update path: bounded private snapshot,
fixed administrator-owned trust keyring, exact plan confirmation, separate Polkit
authorization, systemd-owned installation and visible status. Candidates ship no
production key. [Real signature/package rejection checks](public/evidence/completion-20261105-updates-local.log)
and [actual GTK/daemon regression](public/evidence/completion-20261105-desktop-local.log)
pass locally. The public20 Debian installed update scenario passed. Public21
replaced a Python-3.11-only hash helper with streaming hashing for Ubuntu 22.04.
Public22 additionally fixes stale bytecode under reproducible timestamps: package
configuration validates protected cache paths and compiles checked-hash caches.
The [regression](public/evidence/completion-20261105-bytecode-local.log) reproduces
stale same-size/same-time code and rejects unsafe links.
The exact [frozen public22 candidate](public/evidence/completion-20261105-public22-candidate.json)
passes [extracted operator checks](public/evidence/completion-20261105-public22-extracted.log)
and [installed signed-update lifecycles](public/evidence/completion-20261105-public22-installer-result.json) on Ubuntu
22.04, Ubuntu 24.04 and Debian 12, including real GTK/daemon checks, separate Polkit
authorization, unauthorized caller rejection, helper disconnect, preserved identity/
configuration/state, checked-hash caches, restart, uninstall and confirmed purge.
These use scoped disposable Polkit policies and a disposable signing key; they
do not prove a human password-dialog flow or production signing custody. The
[artifact comparison](public/evidence/completion-20261105-public20-public22-binary-comparison.json)
confirms public20/public22 have identical node, operator and runtime payload bytes;
that comparison is not an additional execution campaign. The first
Ubuntu 22.04 fixture failed because its Polkit uses `.pkla` rather than JavaScript
rules; the platform-aware fixture retry passed. The package bytes were unchanged.
Source files added after the baseline have Python compilation and focused checks;
the baseline is not claimed to cover later edits.

Restored missing VM/runtime fixtures: exact pinned CPU wheels, starter model and
all three OS images verified. Ubuntu archive URLs were corrected without changing
hashes after 404 responses; the bounded resumable downloader has real local HTTP
range/restart/checksum rejection checks. Host Xvfb was downloaded/extracted inside
`.build`, with no host package installation. A first GUI check lacked Xvfb and
did not execute; the extracted-Xvfb rerun passed. A static build invocation
incorrectly selected `stable` and was stopped; the retry explicitly uses the
repository's Rust 1.85.1 and completed the static workspace/binary/example build.
The [public22 trained-runtime check](public/evidence/completion-20261105-public22-trained-result.json)
passes on Ubuntu 24.04: actual pinned model verification/GUI activation, local
streamed inference, EOS, cancellation with zero charge, isolated resource limits,
active-runtime upgrade and forced-broker-crash cleanup/recovery. The first attempt
passed protocol-runtime checks but rejected the rebuilt model tar with an extra
parent directory. The documented flat fixture layout fixed that preparation error;
the unchanged package passed the rerun. GPU execution remains untested and the
useful model adapter remains CPU-only. Candidate artifacts remain
unsigned in `dist`; only isolated `.build` copies use disposable signatures.
Later evidence-ledger/test-fixture edits are not inside the earlier frozen archive.
The owner assigned external operation, custody and review to the peers; no concrete
independent evidence has been supplied, so those gates remain pending.
Retention/archives/offline recovery, additional paid contribution
classes, complete installed governance/earn-spend flows and GPU integration remain
open source work. Peer-owned release custody and independent public acceptance
gates remain pending; they do not block continued development.

### Rules-6 public integration resumed without host reboot — 2026-10-30

Owner requested continued public integration and explicitly prohibited restarting
the computer. Preserve the host services and the existing rules-5 VM chain,
identities, configuration and journals. No production gate is accepted.

The working tree already contains ADR 0078's application-7 / reservation-rules-6
equivalent-decision fix and explicit profile schema 5. The public19 diagnostic
in `.build/public19-certificate-conflict-20261030.json` records identical accepted
review decisions with three versus four valid voters, followed by a false conflict
under rules 5. This supersedes the earlier quote-timeout-only diagnosis; it is not
a successful settled paid lifecycle. The original chain must not be repinned or
silently reinterpreted under new rules.

The installed campaign now has a separate `--equivalent-quorums` option requiring
`--governed-registry`, selecting a new application-7 chain explicitly. Existing
flags retain their old meaning. Verifier funding/cancellation and durable snapshot
checks now also exercise application 7 while preserving application-6 coverage.

Seven focused settlement decision checks passed locally, including alternate
quorum subsets, forged signatures, unchanged payout recipients and deadlines,
real conflict retention and legacy-rule behavior
(`.build/integration-rules6-settlement.log`). Broader local verification and static
candidate rebuilding are in progress. The first broad test invocation failed
linking with signal 9 under memory pressure; static build attempts encountered
root-owned generated fingerprint files. Generated release-artifact ownership was
repaired and builds retried with one Cargo job; no source or node data was deleted.
These failures are retained in `.build/integration-rules6-core.log` and
`.build/integration-rules6-musl*.log`. Full baseline, new installed lifecycle,
retention, remaining paid contribution classes, GPU, verified updates and external
acceptance remain pending. No host reboot was performed.


### State-preserving upgrade verified; quote timeout under investigation — 2026-10-30

[Public18 candidate and installed upgrade evidence](public/evidence/completion-20261030-public18-upgrade.json)
records a separately frozen package whose [extracted operator checks](public/evidence/completion-20261030-public18-extracted.log)
passed. All ten existing disposable VMs upgraded offline while preserving identity
and configuration hashes and journal inodes. The original profile/chain resumed,
and the repaired management reader displayed a fresh finalized balance. The run
then failed its advisory quote deadline before funding; no paid execution or
settlement result is claimed. Original VM/trust/consensus state remains preserved.

ADR 0077/P077 removes unconditional network refresh from advisory quotes when the
existing protected projection is fresh, retaining signed payee terms, current
preview and mandatory proof refresh at payer signing. Missing fresh state permits
only a six-second refresh attempt. The courier now reuses only a broker-accepted
immutable checkpoint and fetches from the broker's freshly queried durable head;
current authority/conflict/freshness checks remain independent. Phase/duration-only
quote logging will identify any remaining installed delay without user payloads.

[19 daemon tests](public/evidence/completion-20261030-quote-relay-focused.log) and
[strict workspace lint](public/evidence/completion-20261030-quote-relay-clippy.log)
pass. [Source/evidence scope](public/evidence/completion-20261030-quote-relay-evidence.json)
is recorded. Latest installed quote/courier behavior, paid lifecycle/rotation,
retention, other paid classes, GPU, verified updates and external gates remain open.
The full baseline was not repeated after these latest changes. Host services,
configuration, keys and models remain unchanged.

### Installed schema-4 projection defect fixed in source — 2026-10-30

The [public17 installed campaign](public/evidence/completion-20261030-governed-paid-a.log)
installed ten disposable VMs and their CPU runtimes, verified the model and actual
validation decisions, and produced schema-4 finalized snapshots using four local
validators. It then failed before paid funding: management's strict snapshot
reader omitted the new registry/history fields. Preserve this as a failed campaign;
it does not prove the paid governed lifecycle. Original profiles, identities,
journals, model caches and VMs remain available for a state-preserving upgrade.

ADR 0076/P076 adds explicit bounded fields plus canonical registry/assignment and
historical funding relationship checks. It also permits displaying inactive-policy
accounts/old holds while retaining policy_enabled=false and spendable=false.
[All 19 daemon tests](public/evidence/completion-20261030-management-projection-focused.log)
and [strict workspace lint](public/evidence/completion-20261030-management-projection-clippy.log)
pass; regression cases feed actual verifier-written snapshots to management across
legacy, rotation, rules-5 and retirement states and reject substituted histories.
The static daemon rebuild passed. [Source/evidence scope](public/evidence/completion-20261030-management-projection-evidence.json)
is recorded. Format/diff and resume-harness Python checks pass. The preceding full
baseline predates this fix and was not repeated.

`scripts/resume-public-paid-vms.py` prepares an offline candidate upgrade and
continues the exact existing chain/profile, checking identity/config hashes and
journal inodes without repinning/resetting. Its installed result is pending.
No host service/configuration/key changes occurred. Further paid lifecycle,
rotation, retention, other paid classes, GPU, signed updates and external acceptance
remain open. Public17 is frozen and will not be overwritten by the fix.

### Public17 source candidate frozen — 2026-10-30

Built and froze unsigned candidate `0.2.0~public17+source20261030`, containing the
governed registry broker, funded handoff/recovery and explicit schema-4 client
integration. The [static workspace build](public/evidence/completion-20261030-public17-musl.log)
and [extracted package/operator checks](public/evidence/completion-20261030-public17-extracted.log)
passed. [Candidate metadata](public/evidence/completion-20261030-public17-candidate.json)
binds 835 source files from the preserved dirty tree, package checksum, source
archive and build metadata. The source freeze predates this status entry.

A separate identical package copy is signed only by the existing disposable VM
key for local installer testing. The frozen candidate remains unsigned and has no
configured public profile or production trust root. The schema-4 paid CPU campaign
has started in ten disposable same-host VMs with four loopback validators planned;
no campaign result or installed governed lifecycle acceptance is claimed yet.
Verified offline model seeding does not test peer download. The host installation,
configuration and keys remain unchanged. Only disposable Rust debug incremental and dependency
caches were cleared to provide disk space; evidence and packaged artifacts remain.

### Explicit governed-registry profile integrated — 2026-10-30

ADR 0075/P075 adds explicit schema 4 / rules 5 to pinned client profiles, peer
finality/submission routes, candidate first join and bootstrap metadata. Schema 4
requires an initial registry pin; current authority then comes from fresh finalized
state. Older profiles/fingerprints and installed configurations remain unchanged.
First join preserves identity paths and disables contribution and local validation.

[The full baseline](public/evidence/completion-20261030-profile4-baseline.log)
passed with exit 0, including build, workspace tests, strict lint, version commands,
controlled decision workflow and real CLI/daemon schema-4 first join/restart checks.
[API checks](public/evidence/completion-20261030-profile4-api-focused.log) passed
13 unit plus 10 profile/config tests. [Focused daemon checks](public/evidence/completion-20261030-profile4-daemon-focused.log)
verify application-6 current projection, original funded signing after rotation,
retirement draining, missing/substituted registry rejection and unavailable-current
handling using actual application transitions with signed synthetic headers. The
first retirement fixture incorrectly changed the retired assignment hash; it was
corrected to retire the exact existing assignment before final checks passed.
[Evidence/source hashes](public/evidence/completion-20261030-profile4-evidence.json)
identify the final checked bytes. Python compilation, workflow help and format/diff
checks pass. The installed workflow now has explicit `--governed-registry` selection.

Not yet run: live governed peer-to-broker funded execution/recovery, installed
rotated paid ML, GPU hardware, Internet/independent operators, CI, external review,
release signing or P07–P18 acceptance. Static candidate preparation is in progress;
public16 still predates this integration. No host service/configuration/key/model
state changed. Next: build the candidate and exercise the installed governed paid
lifecycle; retention, remaining paid classes, GPU and signed updates stay open.

### Original funded certificate recovery wired — 2026-10-30

ADR 0074/P074 recovers missing original model certificates from exact-digest peer
histories after fresh funded proof verification. Complete histories are bounded,
validated and merged atomically without changing current registry authority or
losing retained revocations. Preparation and recovery share the existing 45-second
budget. The independent broker remains the final execution authorization boundary.

[Focused tests](public/evidence/completion-20261030-historical-certificate-focused.log)
passed: 18 daemon and 8 registry tests. A valid-signature batch that fails its last
nonce constraint rolls back completely; corrupt/substituted histories, stale
current authority, retained revocations and pagination/size failures are covered.
[Strict workspace all-target lint](public/evidence/completion-20261030-historical-certificate-clippy.log)
and [rebuilt real private-loopback CLI/P2P routing](public/evidence/completion-20261030-historical-certificate-build-routing.log)
passed, as did format/diff checks. [Exact source/evidence scope](public/evidence/completion-20261030-historical-certificate-evidence.json)
is recorded. The earlier current-registry full baseline predates this increment;
it was not repeated after the recovery/batch changes.

Not run: active rules-5 funded recovery, peer-to-broker paid ML, installed rotated
paid lifecycle, GPU hardware, Internet/independent operators, CI, external review,
signing or P07–P18 acceptance. Source profile validation still stops at schema 3 /
rules 4; no active profile or installed package has been changed. Next: explicit
schema-4 profile/first-join/bootstrap integration, then integrated paid lifecycle
validation. Retention, additional paid work classes, GPU and signed updates remain.

### Fresh registry admission and exact history sync — 2026-10-30

ADR 0073/P073 connects rules-5 daemon admission, validation eligibility, local
runtime certificate construction and quote admission to a fresh finalized registry
reader. Unavailable/retired/stale/foreign authority fails closed without reverting
to startup policy. Certificates resolve policy and records together; owner-local
validation consent remains separate. CLI signing and sync get current authority
from local control and request peer histories by exact policy digest. Historical
reads preserve prior certificates without selecting current authority.

[Focused Rust checks](public/evidence/completion-20261030-current-registry-focused.log)
passed (17 daemon and 7 registry tests), including actual signed records across
rotation/restart and failure paths. [Two real private-loopback daemons](public/evidence/completion-20261030-current-registry-routing.log)
passed proposal signing and exact-scope peer sync with a deliberately different
CLI startup policy; the artifact was non-executable and remained pending admission.
[The full scripts/check.sh baseline](public/evidence/completion-20261030-current-registry-baseline.log)
completed with exit 0: build, workspace tests, strict lint, controlled decision
workflow, versions and configured local smoke checks. Format and diff checks pass.
[Source hashes and evidence scope](public/evidence/completion-20261030-current-registry-evidence.json)
record the exact checked source. These are local engineering results only.

Not run: active rules-5 profile/first-join, governed peer-to-broker paid ML, installed
rotated paid lifecycle, GPU hardware, Internet/independent operators, CI, external
review/signing or P07–P18 acceptance. Profiles still stop at schema 3/rules 4;
public16 packages predate this source. Next: authenticated historical certificate
recovery, then explicit profile activation and integrated paid lifecycle checks.
Remaining retention, paid work classes, GPU and signed update work stays open.
No host configuration, installed service, keys or model cache changed.

### Funded provider/decision handoff wired — 2026-10-30

ADR 0072/P072 connects reference provider and review/adjudication execution to
purpose-4 local requests for explicit rules 5. Callers send metadata-only hints;
the daemon rejects injected proofs/certificates and a foreign executor. It fetches
fresh paired peer proofs, authenticates the exact original funded role/job with
its own verifier, reads the original certificate namespace without switching the
shared current policy, and forwards the completed evidence to the independent
broker. Ordinary profiles still send their prior request shape.

Broker updates are serialized through the first execution response or failure.
Preparation holds the daemon's finality synchronization lock, targets its verified
head, bounds broker catch-up to eight adjacent batches and 45 seconds, and requires
both exact height and header hash agreement. Partial verified progress can survive
failure, but no failed final update authorizes the handoff. The execution bridge's
time budget includes bounded proof preparation; owner capacity/pause/leases and
both daemon and broker one-shot tombstones remain enforced. Far-behind or unavailable
trust can still deny setup, with no automatic rerun of a consumed start.

[Focused checks](public/evidence/completion-20261030-funded-handoff-final-focused.log)
passed: 17 daemon, 6 registry and 2 reference-execution tests. New checks reject
caller proofs/certificates, foreign identities, changed fingerprints/runtime and
malformed hints; historical certificate lookup remains valid while the currently
selected namespace stays disputed and unchanged. Existing broker, funded scope,
rotation/restart and protocol checks also pass. [Strict workspace all-target lint](public/evidence/completion-20261030-funded-handoff-final-clippy.log),
format and diff hygiene passed. [Source hashes and scope](public/evidence/completion-20261030-funded-handoff-evidence.json)
identify these exact bytes. The preceding broker baseline predates this increment;
it was not repeated.

The live network-to-broker orchestration and installed paid ML handoff have not
been exercised with rules 5: public profile schemas still stop at 3/rules 4.
This is source integration plus focused evidence, not installed/public acceptance.
Next: complete fresh current-registry selection for daemon/CLI/P2P/catalog, extend
explicit profile/first-join validation and exercise the integrated rotated paid
lifecycle. Historical certificate recovery from peers, history retention, other
contribution classes, GPU support, verified updates, desktop/installer lifecycle
and external P07–P18 acceptance remain open. No new package or installed host state
changed; the frozen public16 candidate predates this source.

### Broker-bound funded execution and replay protection — 2026-10-30

ADR 0071/P071 implements the broker's purpose-4 funded execution branch. A bounded
canonical envelope carries original registry/funded proofs and the original model
certificate. The broker recomputes the actual plain prompt/token/model commitment,
permits only the fixed supported CPU runtime/suite, authenticates original funded
scope with its own verifier and checks the original registry certificate. It reloads
root-owned configuration, requires owner sharing/resources and rechecks the fresh
proof/certificate immediately before recording one-shot admission and spawning.
The actual worker receives ordinary bounded fields with all proof data stripped;
fixed installed generation checks precede and follow execution. Active work also
stops if owner sharing or the pinned profile changes.

An additive verifier schema 11 stores immutable runtime admissions keyed by
intent/work ID, preserving prior rows/pins/seals and clock/conflict guards. The
broker also creates and fsyncs an exclusive marker shared by profile directories
under the same application genesis, so repinning cannot reset execution history.
Different job IDs/nonces and restart cannot authorize another execution. Any
failure after admission denies automatic rerunning. Per-verifier/application
history remains bounded at 4096 lines, with no implicit deletion; authenticated
long-term retention is still an open source requirement.

[Focused verifier/work checks](public/evidence/completion-20261030-funded-broker-verifier.log)
passed (10 reference tests and 3 work tests), covering all three roles, exact scope,
concurrent admission, persistence across reopening and immutable tombstones.
[Daemon/broker checks](public/evidence/completion-20261030-funded-broker-complete-daemon.log)
passed (16 tests), including actual application funding/start/rotation transitions,
signed synthetic consensus headers, broker prompt/job binding, wrong request
fields, proof-free rejection, replay after restart and same-application repinning.
These checks exercise the real verifier/journal/filesystem boundaries but do not
launch an installed root worker or claim ML, Internet or independent operators.

All local baseline stages passed across [the original run](public/evidence/completion-20261030-funded-broker-baseline.log)
and [its resumed remainder](public/evidence/completion-20261030-funded-broker-baseline-resume.log).
The tool session/original shell disappeared while the workspace-test child remained
live. That exact child was observed until it terminated, with every test summary
passing through the final store doc-tests. The remaining `scripts/check.sh` stages
then ran once and exited 0: strict all-target lint, controlled decision workflow,
version commands and local identity/discovery/store/runtime/management checks.
This is not a claim that the interrupted shell returned success. [Source hashes,
commands and scope](public/evidence/completion-20261030-funded-broker-evidence.json)
retain the evidence boundary. Formatting and diff hygiene also passed.

The daemon/provider/decision handoff does not yet send purpose-4 requests, and
existing profiles do not select rules 5. Next: carry exact funded evidence and
original model certificates through that handoff with serialized broker proof
synchronization; complete dynamic daemon/CLI/P2P/catalog admission and expose the
explicit profile only after integration. Installed paid rotation/upgrade/purge,
desktop lifecycle, other contribution classes, GPU, verified updates and external
P07–P18 acceptance remain open. No package or installed host state changed.

### Historical funded runtime verification boundary — 2026-10-30

ADR 0070/P070 adds exact historical registry proofs per live reservation and a
fresh funded-runtime scope verifier for providers, reviewers and adjudicators.
The application selects the original registry via the reservation's retained
assignment. The ABCI funded-registry query and additive per-watch peer proof
preserve legacy bundle shape. The daemon authenticates any supplied historical
registry against the same finalized root and original assignment, independently
of the current registry proof.

`reference_funded_runtime` verifies the original model/runtime/suite/job, executor,
funded role/line, work ID and finalized nonce, plus the role's live state and
strict deadline. It allows original post-result review/adjudication to drain
through ordinary retirement and cancellation, while cancelled provider work,
substituted authority, missing proofs, settled holds and expired roles fail.
This API returns an authenticated observation, not an execution/payment grant.
Root-broker request binding, original model certificates and durable one-shot
admission are still required before rules-5 runtime activation.

[Focused verifier checks](public/evidence/completion-20261030-funded-runtime-final-verifier.log)
passed (10 tests), including all three roles under actual application transitions
and signed synthetic headers, rotation/retirement, substituted current registry,
wrong role/executor/start/job/model/runtime/suite, wrong namespace, cancellation,
mixed-height historical proof and deadlines. [Affected application/adapter/daemon
checks](public/evidence/completion-20261030-funded-runtime-integration.log) and
[strict workspace all-target lint](public/evidence/completion-20261030-funded-runtime-final-clippy.log)
also passed. [Operator/fixture binaries](public/evidence/completion-20261030-funded-runtime-engine-build.log)
built successfully. Formatting, diff hygiene and Python compilation passed. The
previous full baseline predates this increment; it was not repeated.

[The actual four-loopback-validator run](public/evidence/completion-20261030-funded-runtime-engine.log)
passed (exit 0): paired headers, quorum-delayed registry/assignment replacement,
retirement, historical proof retrieval through the shared peer-bundle builder,
independent durable proof verification and current-registry substitution rejection,
then restart/replay/refund. [Result metadata](public/evidence/completion-20261030-funded-runtime-engine-result.json),
[peer proof bundle](public/evidence/completion-20261030-funded-runtime-engine-peer-bundle.json)
and [client fixture](public/evidence/completion-20261030-funded-runtime-engine-reference-client.json)
retain the exact local scope. [Source hashes and checks](public/evidence/completion-20261030-funded-runtime-evidence.json)
bind this increment's evidence. All three runtime roles were exercised with real
application transitions and signed synthetic headers in focused checks; the live
engine run exercises historical proof transport with synthetic work commitments.
No ML execution, installed broker lifecycle, new package, external operator,
Internet or public acceptance is claimed. Existing
profile schemas remain unchanged and do not activate rules 5. Next: bind these
proofs to the broker's actual request and one-shot admission, carry them through
provider/decision execution, then complete dynamic daemon/CLI/P2P/catalog selection
and explicit profile activation. Other source requirements and external P07–P18
gates remain open. Host installed services, keys and data remain untouched.

### Resumable broker proof courier — 2026-10-30

ADR 0069/P069 adds the daemon-to-broker relay, separate bounded control-frame
writer, background lifecycle/shutdown and independently scoped progress replies.
It fetches from two distinct configured remote peer identities, uses their common
header prefix and the authority proofs ending at that exact tip, and preserves
conflicting successors for broker verification. Broker progress is only a fetch
hint. Interrupted proof installation and stale intermediate batches retain
verified header progress without allowing stale or missing registry authority.
Each cycle is bounded to 45 seconds and each local exchange to 10 seconds; the
broker retains its one-slot limit and ordinary worker frames remain 64 KiB.
Existing profiles do not select rules 5, so this task remains inactive for them.

[Focused daemon checks](public/evidence/completion-20261030-runtime-registry-relay-complete-focused.log)
passed (14 tests), including common-prefix selection from captured actual local
consensus headers, broker rejection/retry/progress/freshness, and real AF_UNIX
control framing with deliberately invalid response fixtures. The socket fixture
tests framing/scope; it does not claim an installed root service or live P2P-to-root
lifecycle. The actual durable verifier consumes the previously captured signed
four-loopback-validator fixture. No new consensus-engine run was required here.

Two test-development failures are preserved: [the first](public/evidence/completion-20261030-runtime-registry-relay-final-focused.log)
incorrectly expected peer-specific light-block envelopes to be byte-identical
when selecting the shorter source; [the second](public/evidence/completion-20261030-runtime-registry-relay-rerun-focused.log)
expected omitted registry bytes to reject progress, although the designed verifier
records an unavailable state and refuses execution. Corrected assertions verify
signed-header/proof selection and unavailable authority; no security guard changed.

[The full local baseline](public/evidence/completion-20261030-runtime-registry-relay-baseline.log)
passed via `CARGO_NET_OFFLINE=true scripts/check.sh`: format, workspace build/tests,
strict all-target lint, controlled decision-process checks, version commands and
identity/discovery/store/runtime-config/management checks. This also covers the
preceding broker source increment. [Source hashes and exact commands](public/evidence/completion-20261030-runtime-registry-relay-evidence.json)
bind this evidence to the dirty candidate tree; they do not attest an installed
package or independent acceptance. Diff hygiene also passed.

Next source work: historical funded runtime authorization bound to the
original assignment/model/registry and finalized lifecycle, then current governed
selection throughout daemon/CLI/P2P/catalog before enabling an explicit new
profile. Installed paid rotation, desktop/installer lifecycle, history retention,
other contribution classes, GPU support and verified updates remain incomplete.
External P07–P18 acceptance is still pending separately. No new package was built;
public16 remains the latest frozen unsigned candidate and predates these changes.
Host services, installed keys/configuration and model data remain untouched.

### Independent broker registry trust foundation — 2026-10-30

ADR 0068/P068 implements the next P08/P10/P16 source boundary: the privileged
runtime broker independently verifies governed registry authority instead of
accepting a daemon-supplied policy. It uses a separate private StateDirectory,
pinned consensus checkpoint, bounded adjacent primary/witness headers, exact
current proofs, durable conflict/clock guards and a local restart-seal key with
no network/spending role. AF_UNIX-only networking and node-state isolation remain.
Proof-update/height control messages cannot carry inference fields or launch work;
ordinary inference remains bounded to 64 KiB. The broker checks cached authority
against its durable head before governed use. Failed proof or cache installation
cannot reset the head. The explicit purge target list includes the new private
broker state; normal removal continues preserving it.

[Focused daemon/broker checks](public/evidence/completion-20261030-runtime-registry-complete-focused.log)
passed (12 tests). Broker checks cover actual signed local-engine headers,
substituted/missing authority, an actual cache-install failure, recovery without
checkpoint reset, modified cache rejection, restart, freshness and control-frame
separation. A signed synthetic-header conflict test confirms durable latching and
rejection of later attempts to replace the witness. These run in isolated local
state as the development user; they do not claim installed root-service isolation.
[Strict workspace all-target lint](public/evidence/completion-20261030-runtime-registry-complete-clippy.log)
passed. [Python compilation and systemd unit verification](public/evidence/completion-20261030-runtime-registry-static.log)
passed; the static log binds the relevant source hashes. Formatting/diff checks
also passed. The preceding full baseline predates this broker increment and was
not repeated.

[The refreshed four-loopback-validator run](public/evidence/completion-20261030-runtime-registry-engine.log)
exited 0 and captured an [active two-source registry bundle fixture](public/evidence/completion-20261030-runtime-registry-active-bundles.json)
for the broker tests, then completed retirement/restart/proof/refund checks.
[Result metadata](public/evidence/completion-20261030-runtime-registry-engine-result.json)
and [retired client proof fixture](public/evidence/completion-20261030-runtime-registry-engine-reference-client.json)
record the actual scope. This is local consensus with synthetic work commitments,
not ML execution or independent Internet evidence. The broker itself was exercised
by the focused fixture tests, not an installed live service.

Preserved failures: [the first broker test](public/evidence/completion-20261030-runtime-registry-focused.log)
incorrectly moved its clock backward after observing a later stale-header time;
the durable clock floor correctly rejected it. The test now performs that stale
observation last. [The conflict fixture initially failed to compile](public/evidence/completion-20261030-runtime-registry-final-focused.log)
until its hashes used the test generator's required AppHash type. These failures
are not counted as passes and no production guard was weakened.

Next: implement the daemon-to-broker proof relay and historical funded-work path,
connect current authority to daemon/CLI/P2P model admission and catalog operations,
then expose explicit rules-5 profile selection. Existing profiles still do not
activate this version. Installed broker/paid-ML/upgrade/purge and desktop lifecycle
checks, retention, other contribution classes, GPU support, verified updates and
external P07–P18 gates remain open. No new installer was built; public16 remains
the latest frozen unsigned package. No host service, installed data, keys or
profiles changed. See [protocol notes](public/GOVERNED_ASSIGNMENT_ROTATION.md).



### Authenticated registry client and journal foundation — 2026-10-29

ADR 0067/P067 adds the next P03/P10/P12/P13 integration: authenticated current
registry projection, exact rules-5 payer authorization and persistent separation
of old/new model admission evidence. The peer source queries the current-registry
ABCI endpoint and adds a proof only when bytes are available. Durable current-state
verification binds the registry to the current assignment, fresh witnessed root,
chain and height, with clock-floor/stale-writer protection. Missing proof disables
new spending; historical registry inclusion cannot substitute for current authority.
Rules-5 funding requires actual matching inclusion. Funded controls retain original
assignment authority. Daemon projection consumes the proof and preserves validated
registry bytes; existing profiles 1–3 remain unchanged and do not select rules 5.

The registry journal adds immutable policy-description and scoped-record tables.
Initial metadata, records, signatures and content IDs are preserved. Selection
requires freshly authenticated caller authority, retains the configured network
and local validation preference, and never derives authority from stored votes.
Reads, nonces, sequences, admission and conflicts stay within their policy namespace;
restart returns to the initial configured policy until fresh replacement selection.
The original 8,192-record capacity includes all namespaces. This is not a lifetime
archival solution. See [the integration notes](public/GOVERNED_ASSIGNMENT_ROTATION.md).

[Verifier checks](public/evidence/completion-20261029-governed-registry-client-verifier-complete-local.log)
passed for missing/substituted registry proof rejection, current funding, original
cancellation, restart, freshness/clock-floor and stale writers.
[Registry/daemon checks](public/evidence/completion-20261029-governed-registry-client-journal-daemon-local.log)
passed, including retained original admission, isolated replacement votes,
nonce rejection, durable equivocation, immutable tables and startup pinning.
[Strict all-target lint](public/evidence/completion-20261029-governed-registry-client-clippy-local.log)
passed. The [full local scripts/check.sh baseline](public/evidence/completion-20261029-governed-registry-client-baseline-local.log)
then exited 0: formatting, locked build/workspace tests, lint, controlled decisions,
versions, identity, TCP/QUIC discovery, store integrity/resume, runtime config and
actual management checks. This is local engineering evidence, not hosted CI.

[The application-6 four-loopback-validator rerun](public/evidence/completion-20261029-governed-registry-engine-rerun-local.log)
exited 0: delayed assignment/registry replacement, missing-registry funding disable,
original funded controls, policy retirement, validator restart, the actual shared
peer-bundle builder, durable historical/current proof verification and full deadline
refund. [Result metadata](public/evidence/completion-20261029-governed-registry-engine-result.json),
[client proof fixture](public/evidence/completion-20261029-governed-registry-engine-reference-client.json)
and [peer bundle](public/evidence/completion-20261029-governed-registry-engine-peer-bundle.json)
retain the executed scope. These are actual local consensus processes using
synthetic work commitments, not ML execution, Internet hosts or independent operators.
The [first engine run failed](public/evidence/completion-20261029-governed-registry-engine-local.log)
after replacement/retirement because its test passed a URL to a socket-address
API; the corrected new-directory run is the completed one.

Earlier development failures are retained: [projection struct fields](public/evidence/completion-20261029-governed-registry-projection-check-local.log),
[test insertion syntax](public/evidence/completion-20261029-governed-registry-client-verifier-local.log),
[fixture rule mapping](public/evidence/completion-20261029-governed-registry-client-verifier-rerun-local.log)
and [old fixture assertion](public/evidence/completion-20261029-governed-registry-client-verifier-final-local.log).
They were corrected; none is counted as a passed run.

Next exact source work: make the privileged runtime broker independently verify
governed registry authority, connect fresh policy selection to daemon/CLI/P2P model
admission and catalog operations, then expose an explicit new profile schema.
Do not trust a registry policy supplied by an unprivileged daemon without proof.
Installed rotated paid ML, desktop lifecycle, lifetime retention, other required
contribution classes, GPU support and verified updates remain open. No new package
was built; unsigned frozen public16 predates this work. Host services, installed
profiles/keys/models, release signing and all external P07–P18 gates are unchanged.



### Governed registry consensus core — 2026-10-29

The next unblocked P10/P13 source increment is ADR 0066/P066: exact registry
policy replacement through the existing delayed assignment quorum. Opt-in
application v6/reservation rules v5 now bind the assignment to the existing
registry policy content ID, require canonical initial policy bytes in genesis,
and accept replacement bytes only under the exact active assignment approval.
New funding waits for those bytes; old funded controls, historical authority and
refunds remain intact. Immutable kind-6 registry history proofs bind the policy
network/proposers/validators/quorum. Legacy assignment/genesis encodings and
profile rules remain unchanged. Local validation opt-in is excluded from governed
authority. See [the versioned protocol notes](public/GOVERNED_ASSIGNMENT_ROTATION.md).

[Focused registry/application/settlement checks](public/evidence/completion-20261029-governed-registry-core-focused-rerun-local.log)
passed: unapproved publication rejection, missing-policy funding rejection,
publication-before-funding ordering, old funded work draining, policy namespace
and proof substitution rejection, old approvals failing under replacement,
conservation/refunds, SQLite replay and stale-writer rejection.
[API/daemon/consensus compatibility checks](public/evidence/completion-20261029-governed-registry-compatibility-local.log)
and [existing durable verifier reference checks](public/evidence/completion-20261029-governed-registry-verifier-compatibility-local.log)
also passed. [Strict workspace all-target lint](public/evidence/completion-20261029-governed-registry-final-clippy-local.log),
formatting and diff checks passed locally. Initial compile failures from
[a missing fixture field](public/evidence/completion-20261029-governed-registry-core-check-local.log)
and [two malformed field insertions](public/evidence/completion-20261029-governed-registry-core-check-rerun-local.log),
plus [a duplicate-funding test fixture](public/evidence/completion-20261029-governed-registry-core-focused-local.log),
were fixed and retained as failed runs, not counted as passes.

[Actual operator-command checks](public/evidence/completion-20261029-governed-registry-operator-local.log)
passed for explicit specification versions 1/2/3, canonical policy preparation,
refusal before quorum approval and refusal to overwrite files. Regenerating the
previously persisted v4 genesis from its existing specification produced identical
bytes (SHA-256 `cfa3962cc5117efd7cdac0899aac6ccfc06df5a3b16145f7c027ebedfc6c4835`).
New specification schema 3 selects application 6; its output explicitly has no
supported profile schema and reports client integration unavailable. No current
profile or signing capability selects rules 5. Tools prepare bytes, not deployment.

Next: carry registry proofs through peer finality bundles and durable verification;
add pinned client selection only with policy-scoped persistent registry handling,
then reconcile runtime/catalog/desktop authority. Installed rotated paid ML,
application-6 real engine execution, new packaging and a repeated full baseline
are not run for this increment. Earlier application-5 engine checks remain scoped
to their executed bytes. Lifetime retention and the other source requirements in
[the launch ledger](public/PUBLIC_LAUNCH_REQUIREMENTS.md) remain open. Public16 is
still the latest frozen unsigned package and predates both increments. Host
services, installed state, release signing and external P07–P18 gates are unchanged.



### Governed assignment client integration — 2026-10-29

ADR 0065/P065 completes the rules-4 daemon integration described as pending in the
prior entry below. Explicit profile schema 3 selects these rules without changing
installed profiles or legacy fingerprints. Payer funding/cancellation, provider
one-use start/admission/result capabilities and review/adjudication starts retain
the pinned rules and original funded assignment. Retired policy and approved but
unpublished replacement stop new spending while existing holds remain observable.
Closed reservations and their original assignment are archived atomically before
watch removal; late result recovery uses that immutable pair. The operator tool
now prepares delayed replacement/publication and retirement transactions. The
bootstrap specification opts into application v5 explicitly, retaining v4 defaults.

Local checks passed: [daemon authorization/rotation/archive tests](public/evidence/completion-20261029-assignment-client-daemon-local.log),
[verifier signing tests](public/evidence/completion-20261029-assignment-client-verifier-local.log),
[profile configuration tests](public/evidence/completion-20261029-assignment-client-profile-local.log),
[actual daemon schema-3 management onboarding](public/evidence/completion-20261029-assignment-client-management-local.log),
and [strict workspace all-target Clippy](public/evidence/completion-20261029-assignment-client-clippy-local.log).
Formatting also passed. Synthetic signed-header tests cover original provider and
reviewer signing after replacement, one-use admission, old/current proof
substitution, pending replacement/retirement, and archive insert failure rollback.
[The archive rerun](public/evidence/completion-20261029-assignment-client-archive-local.log)
passed. Preserved earlier failures are a [fixture deadline error](public/evidence/completion-20261029-assignment-client-fixture-failure-local.log)
(corrected test deadlines only) and [missing test-only SQLite dependency](public/evidence/completion-20261029-assignment-client-devdep-failure-local.log)
(added existing workspace dependency); neither is counted as a pass.

[The real four-loopback-validator exercise](public/evidence/completion-20261029-assignment-client-engine-local.log)
also exited 0: quorum approval, rejection of unauthorized publication, delayed
assignment replacement, original hold controls, policy retirement, restart,
authenticated historical/absence proofs and full deadline refund.
[Result metadata](public/evidence/completion-20261029-assignment-client-engine-result.json)
and [proof result](public/evidence/completion-20261029-assignment-client-engine-reference-client.json)
record executed scope. This uses actual CometBFT processes with synthetic work
commitments, not ML inference, Internet peers or independent operators. The full
baseline in the previous entry predates this client increment and was not repeated.

Governed registry/runtime/catalog reconciliation, installed rotated paid ML,
desktop lifecycle and bounded lifetime retention remain open. No new installer
was built; frozen public16 predates these changes. No host service, key, installed
profile, user model/data, release signature or production gate changed. External
P07–P18 acceptance remains pending; source development continues.


### Earlier governed assignment core increment — 2026-10-29

Selected unblocked P03/P12/P13 integration: quorum-delayed replacement of work
assignments while old paid holds retain their original authority. The complete
gate is governed replacement/revocation, rejection of old authority for new work,
safe draining/recovery of existing holds, exact model/runtime/suite identity and
partition/restart safety through the actual daemon and desktop.

ADR 0064/P064 and the threat model precede the implementation. New opt-in reference
application v5 / reservation rules v4 accept canonical assignment publication
only under the exact enabled governance hash, same network/policy and next epoch.
Governance activation and publication precede new funding. The reservation state
commits immutable assignment history, and old holds retain their original
review/adjudication committees and challenge windows. Kind-5 historical proofs,
an intent-scoped ABCI endpoint, peer-bundle construction and durable read-only
verification bind history to a funded reservation. Historical authority cannot
serve as a current-assignment proof for new spending. Earlier rules and genesis
files remain unchanged. See [the wire/integration notes](public/GOVERNED_ASSIGNMENT_ROTATION.md).

[Focused application/settlement checks](public/evidence/completion-20261029-assignment-focused-local.log),
[final application rotation/replay checks](public/evidence/completion-20261029-assignment-application-final-local.log)
and [durable verifier checks](public/evidence/completion-20261029-assignment-verifier-local.log)
passed locally. They cover signed governance/funding/old-role decisions,
challenge/adjudication after replacement, original refund deadlines, new-assignment
funding, immutable history proofs, SQLite replay and stale-writer rejection.
Verifier headers are signed synthetic fixtures, not independent or Internet
consensus evidence. The [full local baseline](public/evidence/completion-20261029-assignment-baseline-local.log)
then exited 0: formatting, locked workspace build/tests, strict all-target Clippy,
controlled multiprocess decision/restart/equivocation, versions, identity,
TCP/QUIC discovery, store resume/corruption, runtime configuration and actual
management checks. These are local results, not hosted CI. An earlier overlapping
four-crate run was explicitly terminated (exit 143) to avoid duplicating the long
verifier restart test; its partial log remains in
`.build/assignment-rotation-proof-local.log` and is not counted as a completed run.

This is a partial source increment, **not an enabled end-to-end rotation path**.
The daemon signing/start/cancel paths and pinned profile still select rules 3;
per-hold historical assignment projection, worker integration and finalized
registry/runtime replacement remain next. Also correct the refresh path that
currently rejects retired top-level policy before projecting already funded holds,
with a signed retirement regression and new-spending rejection retained. Installed rotation/paid-work and desktop
checks are not run. The 1,024-assignment history bound does not resolve lifetime
retention. Public16 remains the latest frozen package and predates this source.
No host service, profile, key, user model/data or production gate was changed.
All independent-operator, review, signing, observation and P07–P18 acceptance
dependencies remain pending; further source development continues.


### Latest frozen unsigned public16 candidate — 2026-10-29

Package: `dist/dainet_0.2.0~public16+source20261029_amd64.deb`, SHA-256
`cbe16b99e8d1717114f42515d50a11b07d82753d97f0825c55fee665657c3c49`.
Exact source: `dist/dainet-source-0.2.0~public16+source20261029-candidate.tar.gz`,
SHA-256 `6adbe9ec8e7d1619c14e9ac233772ee6b65f7c6b07a67bfd9cec6737e852cfdf`.
`dist/dainet-0.2.0~public16+source20261029-candidate.json` binds the package,
build metadata and **745** source files, [all read back and verified](public/evidence/completion-20261029-public16-freeze-local.log).
Canonical source map: `42823bbb8678298728b5da3834693592a02928b2d4dea36af2b57307094b9e35`.
HEAD remains `ca97d008931ba77a8fb786a81d8dcd47f5b64336`; user changes are preserved
and the candidate is explicitly `dirty: true`. The archive precedes this artifact
entry and its package-check logs. [Extracted-package checks](public/evidence/completion-20261029-public16-package-local.log)
passed. This includes ADR 0063's exact signed-result retry; its focused tests,
strict lint and static build passed as recorded below. The earlier full baseline,
real paid VM result, model download and public15 upgrade remain scoped to their
actual executed bytes. Public16 clean-install/upgrade and installed lost-result
recovery checks are **not run**. The package is unsigned; no production release,
public deployment or P07–P18 acceptance is claimed. Required source work in
[PUBLIC_LAUNCH_REQUIREMENTS.md](public/PUBLIC_LAUNCH_REQUIREMENTS.md) remains open;
this is not completion of all Public V1 tasks or public readiness.

### Durable result resubmission after public15 — 2026-10-29

Recovery review found that an unaccepted provider result had retained evidence
but no automatic submission retry. Source now atomically retains the validated
evidence and exact signed result transaction, rejects replacement of either half,
and retries at most one existing completion per worker tick with a five-second
bound and rotating watch cursor. The ordinary completion validator rechecks fresh
funding, local signature, exact finalized nonce and transcript before submission.
It never calls inference or creates another signature/sequence. Existing closed,
conflicting or expired reservations block retries. Evidence-only older records
remain preserved; missing signatures are not manufactured. ADR 0063/P063 and the
threat model record the decision. [Focused daemon/scheduler tests](public/evidence/completion-20261029-provider-result-retry-focused-local.log)
passed, including restart, conflicting-pair atomic rejection and absence of any
new dispatch. [Strict workspace lint](public/evidence/completion-20261029-provider-result-retry-clippy-local.log)
and [offline static build](public/evidence/completion-20261029-provider-result-retry-static-local.log)
also passed. The full local baseline predates this additive recovery change;
it was not rerun. This increment follows the installed public15 evidence below; its
new retry path has not yet passed an installed lost-submission campaign.

### Frozen unsigned public15 and preserved-state upgrade — 2026-10-29

`dist/dainet_0.2.0~public15+source20261029_amd64.deb`, SHA-256
`32444beeea2893a1d72f509b7cbbbbd3ef0efcdea56034f50e8cf7e41fb8ed6b`;
source archive `dist/dainet-source-0.2.0~public15+source20261029-candidate.tar.gz`,
SHA-256 `854f981c8bcc1e17c96ff04d80f2ade6e6bc73b5c0476d1366e13d463e654d2a`.
The candidate manifest binds **737** files, all read back and hash verified.
[Package inspection](public/evidence/completion-20261029-public15-package-local.log)
and the [installed requester upgrade](public/evidence/completion-20261029-public15-paid-upgrade-local.log)
passed. [Upgrade evidence](public/evidence/completion-20261029-public15-paid-upgrade-local.json)
binds the exact package SHA, preserved identity/configuration and finalized paid
result, and all three pending cancellations with explicit block deadlines.
Only a disposable VM copy was signed; the distributable remains unsigned.
Public14's three-baseline clean-install results do not establish clean-install
coverage of these new bytes. Public15 is a candidate, not accepted production.

After the controlled runs, all ten fixture nodes were stopped and their exact
identity/configuration, registry, verifier, job/accounting data, signed manifests
and cache metadata were archived privately and every regular file hash verified.
The private archives contain keys and are not release/evidence artifacts. Only
then were this turn's disposable VM containers/backing/overlay disks removed,
recovering roughly 30 GiB; the original cloud images and user artifacts remain.
[Preservation check](public/evidence/completion-20261029-paid-vm-state-preservation-local.log).
The temporary consensus homes remain for diagnosis. No host-installed service,
production identity or production signing key was changed.

### Governed download and installed paid-work corrections — 2026-10-29

Source after public14 adds a confirmed current-assignment model catalog/download
in the desktop, cancellation with retained partial data, a bounded verified range
cache, current-head/common-tip finality refresh, and distinct payer/observer
account proofs (bundle schema 3). ADR 0057–0061 and public P057–P061 record the
boundaries. These changes are **not in the frozen public14 package**. Old query
clients reject bundle schema 3; candidate query services/clients upgrade together
while preserving identities, trust pins and journals.

Focused local checks passed for actual GTK desktop controls/cancellation,
real-daemon private rejection, store cache integrity (including large streaming
chunks), CLI/daemon/registry behavior, payer/observer proof separation, consensus
adapter behavior, and strict all-workspace lint. Logs currently remain in
`.build/catalog-*-local.log`, `.build/range-cache-local.log`,
`.build/paid-finality-overlap-local.log`, `.build/paid-payer-proof-final-local.log`
and `.build/paid-finality-payer-clippy-local.log`. The latest offline static build
passed in `.build/paid-payer-proof-static-rerun-local.log`. Earlier failed compile
commands and fixtures are retained. The [full local baseline](public/evidence/completion-20261029-catalog-paid-baseline-local.log)
subsequently exited 0 (workspace build/tests/strict lint, controlled decisions,
versions, identity, TCP/QUIC discovery, store resume/corruption, runtime and real
management checks). After the cancellation display clarification, focused daemon
checks, [GTK](public/evidence/completion-20261029-catalog-cancellation-desktop-final-local.log),
[strict lint](public/evidence/completion-20261029-catalog-cancellation-clippy-final-local.log)
and [static build](public/evidence/completion-20261029-catalog-cancellation-static-final-local.log)
also passed. These are local checks, not hosted CI.

The new `scripts/test-public-paid-vms.py` and
`scripts/resume-public-paid-vms.py` run ten installed KVM role nodes, four real
loopback CometBFT validators and two query identities, all under one operator.
Actual pinned CPU registry validation passed. The controlled invited network
reached real signed quotes, approved funding and dispatch, exposing two genuine
product errors: requesting an unavailable next block on refresh, then supplying
the observer account proof where payer authorization was required. Both now have
source corrections and focused checks. The subsequent start was accepted at
height 534 but its acknowledgment was lost; the provider now waits for exact
finalized inclusion after ambiguous submission and retries only the same signed
bytes. It never executes on acknowledgment alone. Failed runs and their existing funded
hold are retained. The failed dispatch was cancelled through normal ordered
controls; its credits remain reserved until the original final deadline under
unchanged rules. No journal reset, checkpoint replacement or second execution
was used. The next paid request continued against the same network.
The preserved-network continuation now passed actual trained-model provider
execution, funded reviewer recomputation, verified result release, finalized
accounting, requester restart/exact approval replay, no-start ordered cancellation,
and rejection of new quotes during loss of one required witness followed by
recovery. [Installed run](public/evidence/completion-20261029-paid-installed-local.log)
and [structured evidence](public/evidence/completion-20261029-paid-installed-local.json):
intent `5b0340f8108b8ed1949431970783fcf441d9f3ed63712ae3097b0c7c2d3c4100`,
answer “The capital of France is Paris.”, finalized height **840**, maximum debit
**40**, charged **14**, refunded **26**. Ten finalized account balances plus
remaining holds conserved the **1,000** genesis supply. The source binaries,
genesis and preserved profile fingerprint are bound in that evidence. Separate
cancelled holds still await their original final deadlines; that refund is **not
passed**. Adjudication was not triggered. These are same-host invited-network
VMs with four actual validators and pinned CPU execution, not independent
operators, Internet operation or production/public acceptance.

The isolated [installed model-download rerun](public/evidence/completion-20261029-model-peer-installed-local.log)
passed real peer transfer, cancellation with retained partial bytes, verified
resume, registry admission and unchanged credits/sequence. Its [structured result](public/evidence/completion-20261029-model-peer-installed-local.json)
records **244.779 seconds** for the controlled missing-4-MiB-chunk scenario,
including the model-wide checks. This is not a full-model transfer benchmark or
a performance acceptance. The earlier run failed its final freshness assertion
because it overlapped the deliberate witness outage; it is not counted as a pass.
ADR 0062/P062 retains a successful peer for the rest of a chunk while preserving
fallback and all validation/durability limits; no measured speedup is claimed.
Cancelled pending requests now show finalized cancellation separately from the
unresolved refund, including their approved block deadline and fresh current
height in both desktop and browser. No settlement rule was changed.

This increment has not completed governed assignment rotation, bounded archival
retention, expired-trust recovery, other public contribution classes, GPU support,
verified desktop release updates or the external P07–P18 gates. The contract's
remaining source rows remain actionable and open.

### Frozen unsigned public14 review candidate — 2026-10-29

Prior package: `dist/dainet_0.2.0~public14+source20261029_amd64.deb`, SHA-256
`629711ebe824dcaa14eaf0e49d28be5bfe98a5e7d0f4719d634f0435fc99419b`.
Exact source: `dist/dainet-source-0.2.0~public14+source20261029-candidate.tar.gz`,
SHA-256 `21c19c585c51bbc9c80761e34a928b94d237687a3d17053513e81541ae35932e`.
`dist/dainet-0.2.0~public14+source20261029-candidate.json` binds the package,
build metadata and **708** archived source files; every member was read back and
checked. Canonical source-map SHA-256:
`43464d5801a6dfe8ca0d46f77465334ee710c7caf0e4dc4d50b1f0be26bb8297`.
HEAD is `ca97d008931ba77a8fb786a81d8dcd47f5b64336`, `dirty: true`.
The snapshot precedes this artifact entry and its subsequent package/VM logs.
It includes the system Web AI fix and both runtime-test fixture corrections.
Public12/public13 artifacts remain preserved.

The [extracted-package check](public/evidence/completion-20261029-public14-package-local.log)
passed. Clean installer lifecycle checks passed on these exact bytes in
[Ubuntu 22.04](public/evidence/completion-20261029-public14-vm-jammy.log),
[Ubuntu 24.04](public/evidence/completion-20261029-public14-vm-noble.log), and
[Debian 12](public/evidence/completion-20261029-public14-vm-bookworm.log): installation,
unprivileged systemd daemon, desktop controls, protected local API, private TCP/QUIC,
identity/config/data-preserving upgrade, abrupt restart, uninstall and confirmed purge.
The [separate Ubuntu 24.04 CPU VM](public/evidence/completion-20261029-public14-vm-noble-cpu.log)
also passed actual pinned runtime/model setup, the root-helper Web AI URL check,
streamed inference, memory/process isolation, live runtime upgrade, GTK/Polkit model
activation, cancellation with zero charge, broker-crash cleanup and successful
trained-model inference after restart. These executions are local/private CPU work,
not the still-required paid public requester/provider/reviewer lifecycle or GPU work.
All four VM commands exited 0 and cleaned up their guests. Only copied VM fixtures
have disposable development signatures; the `dist` candidate remains unsigned.
Final package/archive/metadata hashes were reverified. No public profile, installed
host service, production signing authority or external launch gate changed.
Required source gaps remain below; the project is not complete or launch-accepted.

### Installed Web AI ownership correction — 2026-10-29

The [second public13 CPU attempt](public/evidence/completion-20261029-vm-noble-cpu-rerun.log)
passed runtime installation and reached the browser-launch check, then exposed a
real product bug: the CLI compared the system daemon's token owner with the root
helper's UID. Public13's basic installer checks did not exercise this operation.
Source now retrieves the launch URL over the existing UID-authenticated management
socket; the daemon validates its own token. File ownership/mode/link checks remain
strict and FIFO/symlink reads reject nonblockingly. ADR 0056/public decision P056
record the correction. The browser history controls also have bounded sidebar
layout. The public14 candidate above carries these fixes; public13
is retained as evidence, not presented as the final artifact for this correction.

The [updated real-daemon/Chrome check](public/evidence/completion-20261029-public14-gateway-local.log)
passed, including unsafe-mode, symlink, hardlink and nonblocking FIFO rejection for
token retrieval. The [GTK rerun](public/evidence/completion-20261029-public14-desktop-local.log),
[CLI/daemon tests](public/evidence/completion-20261029-public14-focused-local.log),
[strict workspace lint](public/evidence/completion-20261029-public14-clippy-local.log)
and [offline static build](public/evidence/completion-20261029-public14-static-local.log)
passed. The installed runtime test also now derives its control protocol version
from the real node instead of sending the obsolete hardcoded version 9. No
consensus, accounting or runtime-execution rules changed in this correction.

### Frozen unsigned gateway/reconciliation candidate — 2026-10-29

`dist/dainet_0.2.0~public13+source20261029_amd64.deb`, SHA-256
`1bf8045c027179df1be2b51c02cf996492696f29363b2a37fcc245a6b563e6f4`.
Source archive: `dist/dainet-source-0.2.0~public13+source20261029-candidate.tar.gz`,
SHA-256 `f5186a4cc67a6b1d484e26baa9c7dd8ebd3a0231513a8edf853893aca38fafe9`.
`dist/dainet-0.2.0~public13+source20261029-candidate.json` binds package,
build metadata and all **697** source files. Every archive member was read back
and verified against the packaged source map, whose canonical SHA-256 is
`e18fd30819e12c77b43c5df5b9241e31d6ea634f50feb58ac69a38a1578a1e12`.
HEAD remains `ca97d008931ba77a8fb786a81d8dcd47f5b64336`, `dirty: true`.
The source snapshot precedes this artifact entry and subsequent package/VM logs.

The [extracted-package check](public/evidence/completion-20261029-package-local.log)
passed source-map/checksum, static executable identity, defaults, packaged desktop,
permissions, documentation and controlled decision/restart/equivocation checks.
The supported installer matrix passed in clean disposable KVM guests:
[Ubuntu 22.04](public/evidence/completion-20261029-vm-jammy.log),
[Ubuntu 24.04](public/evidence/completion-20261029-vm-noble.log) and
[Debian 12](public/evidence/completion-20261029-vm-bookworm.log). Each exercised
corrupt-package rejection, fresh install, the real unprivileged systemd daemon,
installed desktop controls, protected local API, private TCP/QUIC listeners,
upgrade preserving identity/configuration/data, abrupt restart, uninstall and
explicitly confirmed purge. These are local installer checks, not P18 acceptance.
The separate Ubuntu 24.04 CPU run found a stale test setup appending a duplicate
gateway table; [that failed run](public/evidence/completion-20261029-vm-noble-cpu.log)
is retained. The fixture now replaces only its resource/gateway sections and
validates the TOML before restart. This test-only correction postdates the frozen
source archive; installed package bytes were unchanged. Its rerun found the real
web-session ownership bug described above; CPU acceptance was not established.
Detached signatures from a newly generated
one-day development key exist only beside copied `.build` VM fixtures; the `dist`
review package remains unsigned. This is not production custody or launch approval.

### Proof-based recovery and public gateway — 2026-10-29

Continued the earliest unblocked P03/P12 source integration. Existing owner edits,
installed services, keys and prior candidates remain preserved. New source is
included in the public13 frozen candidate above; it is not yet a public
launch or accepted Public V1 completion.

- Canonical adjacent-leaf absence proofs authenticate zero accounts and missing
  reservations under the existing state root, genesis, height and proof rules.
  Additive ABCI state endpoints retain the old inclusion-only endpoints. A new
  contributor no longer needs an existing funded ledger entry to verify state;
  no credit is issued by zero projection.
- Expired, never-finalized funding now reconciles only after fresh authenticated
  absence at/after its final deadline. Original signatures and retirement proofs
  remain append-only in verifier schema 10. A new explicit quote may use the
  current finalized sequence; no balance reset, refund or authority is fabricated.
- Loopback bearer-authenticated HTTP quotes, approvals, status/history and
  cancellation reuse the durable requester. Public balance display uses fresh
  finality, with no private-ledger fallback. Desktop/browser automatic selection
  checks local admission, artifact integrity, broker/capacity and resources first;
  lost local availability cannot silently authorize spending. Browser public
  request history survives page closure, and approval-response ambiguity is shown.

ADR 0054/0055, public decisions P054/P055, threat model and management/desktop
references record these boundaries. The local verifier reference tests passed
all five cases, including early/stale/forged absence, changed terms, preserved
signatures, restart and real application acceptance of a freshly approved
replacement. The six daemon tests passed, including a new zero-account admission
case and rejection of unfunded dispatch. These use signed synthetic headers.

The [controlled consensus run](public/evidence/completion-20261029-consensus-rerun-local.log)
passed using four actual loopback CometBFT 0.38.25 validators: governance quorum,
quorum loss/recovery, finalized funding, ordered controls, restart, new absence
proof queries, client verification and deadline refund. Its
[public proof fixture](public/evidence/completion-20261029-consensus-proof-fixture.json)
and [result metadata](public/evidence/completion-20261029-consensus-result.json)
are retained. The result transcript is synthetic; this is not executed paid ML.
The first attempt stopped on a pre-existing root-owned evidence directory; the
rerun used a new directory and preserved the prior outputs.

The [real daemon and Chrome check](public/evidence/completion-20261029-gateway-browser-local.log)
passed bearer rejection, exact body bounds, no unapproved work, unavailable public
balance, public history rendering, 32-token limit and address-fragment removal.
The [actual GTK rerun](public/evidence/completion-20261029-desktop-rerun-local.log)
passed after preserving the existing private-mode empty-history behavior. The
initial desktop failure and initial gateway test's incorrect expected network-mode
label are retained in their logs. The baseline found a stale migration fixture;
it now reconstructs schema 1 without the new empty tables/view and verifies the
schema-10 migration. The [focused migration check](public/evidence/completion-20261029-migration-local.log)
passed. The second baseline passed all 13 verifier checks, including the unchanged
4,100-header stress test, then found the same stale setup in three work-migration
fixtures. Those fixtures are corrected. The [workspace rerun](public/evidence/completion-20261029-workspace-rerun-local.log)
passed every other test, explicitly skipping only that already-passed unchanged
stress test. The [resumed baseline components](public/evidence/completion-20261029-baseline-resumed-local.log)
passed formatting, locked build, strict all-target lint, controlled decision workflow,
version commands, identity, TCP/QUIC discovery, storage, runtime configuration and
management. Both earlier failed baseline logs remain; neither is labeled successful.
The [locked offline static release build](public/evidence/completion-20261029-static-release-local.log)
passed. Native VM commands are absent, but the existing unprivileged
`dainet-vm-test:bookworm` container has the required tools and KVM access. The
runner now accepts an isolated package-fixture directory so disposable test
signatures need not accompany the unsigned review artifacts.

Still required source: full installed paid inference and recovery through assignment
changes; bounded application/work/archive retention and expired trust recovery;
governed assignments/catalog/roles; public custody/transfer/validation/pipeline
payments; supported GPU allocation/runtime; verified production updates. The
current candidate's three-system installer checks passed as recorded above;
actual paid ML and GPU checks have not been rerun for these changes.
Independent operators, security review, production signing custody, the required
observation period and P18 public acceptance remain pending. No required gate was
deleted or marked accepted.

### Frozen unsigned recovery candidate — 2026-10-29

Package: `dist/dainet_0.2.0~public12+source20261029_amd64.deb`, SHA-256
`1117366e3d8db216896de0575c8202dbd8489604cc9365406399ec3f642b24ee`.
Exact source: `dist/dainet-source-0.2.0~public12+source20261029-candidate.tar.gz`,
SHA-256 `4bcf4a52b579b0e564b40b0476b6e786105c94c63ae4d300fe00cf5f12a58e3d`.
`dist/dainet-0.2.0~public12+source20261029-candidate.json` binds the package,
build metadata and source archive. All **676** archived files were independently
read back and checked against the package's source map, whose canonical SHA-256 is
`76f06c2427cf468fed914a0304a8558b78abd11392f7fef3032710f896631aee`.
HEAD remains `ca97d008931ba77a8fb786a81d8dcd47f5b64336`, `dirty: true`.
The snapshot precedes this final artifact entry and package-check log. A second
freeze attempt rejected the existing version and preserved both output hashes.

The [extracted-package check](public/evidence/readiness-20261029-package-local.log)
passed checksums/source-map consistency, exact static CLI/daemon/operator bytes,
private-default configuration, desktop syntax, file permissions, included launch
documentation and the controlled multiprocess decision/restart/equivocation flow.
The final baseline, focused recovery tests, real GTK smoke and static release build
passed as recorded below. The earlier failing test fixture remains documented.

This is an **unsigned source-review candidate**, not an accepted production
installer. Previous artifacts remain preserved. The installed systemd/paid-ML/GPU
campaigns and all pending external gates were not run for these bytes. Public V1
source is still incomplete for the reasons below; no launch gate was waived.

### Public request integration and settled-result recovery — 2026-10-29

Selected unblocked work: P03/P12 ordinary public request integration. The complete
gate remains an actual quoted requester/provider/reviewer paid-ML lifecycle with
final charges/refunds, concurrent spend/replay rejection, cancellation and restart
under unavailable finality. No public milestone is accepted by this increment.
All pre-existing owner changes were preserved.

The in-progress source now connects explicit owner pricing and signed peer quotes
to desktop maximum-debit confirmation, durable payer approval/funding/dispatch,
verified result projection, history and cancellation. Each funded participant
must issue its own matching quote; transport or mempool acknowledgments authorize
no work or payment. Historical results remain separate from spending authority.
The management reference now documents the actual candidate commands and their
limits. Closing the desktop leaves approved requests durable; explicit cancel
requests an ordered stop, not an immediate refund.

The audit found that closing a finalized reservation removed its delivery watch
and rejected a late provider result, potentially stranding an already-paid answer.
The provider now retains its bounded watch until payer acknowledgment, and a
failed recipient no longer prevents attempts to others. The payer accepts late
evidence only from its funded provider, matching its approved request and exact
accepted finalized decision. Closed evidence remains outside active voting work;
restart/idempotency, current finality/conflict checks and retention caps remain.
Rejected outcomes do not retain a delivery watch. ADR 0053, public decision P053
and the threat model record the boundary.

The initial baseline failed on a pre-existing new requester test that used an
invalid Ed25519 provider key. The fixture now generates a real identity; production
signature validation is unchanged. The [failed baseline](public/evidence/readiness-20261029-baseline-local.log)
is retained. The [focused daemon/journal checks](public/evidence/readiness-20261029-request-recovery-local.log)
passed 18 tests, including changed-result/wrong-sender rejection and late-result
restart without reopening work. The [actual GTK/real-daemon smoke](public/evidence/readiness-20261029-desktop-local.log)
passed. These tests are local engineering evidence, not paid ML, independent
operators, Internet or public acceptance. The [final full baseline](public/evidence/readiness-20261029-baseline-final-local.log)
passed with exit 0: formatting, locked workspace build/tests, strict all-target
Clippy, controlled decision workflow, version commands, identity, TCP/QUIC
discovery, storage, runtime configuration and management smoke. It includes the
final accepted-outcome-only delivery-watch correction.

The [locked offline static release build](public/evidence/readiness-20261029-static-release-local.log)
passed in the existing unprivileged `dainet-check:1.85.1` container with networking
disabled. Host Rust is 1.85.1. The extracted Xvfb and existing system GTK supplied
desktop checks; no installed service, identity, model, driver or public network
configuration was changed. Locked dependency notices were regenerated, preserving
the prior generated notices/metadata. The new freeze script verifies exact source
hashes and refuses overwrite; it does not create a clean-source commit or release
authority.

Remaining source work is explicit in [strict launch requirements](public/PUBLIC_LAUNCH_REQUIREMENTS.md):
finish and exercise installed paid inference, automatic local-first/gateway routing,
authenticated expired-unsubmitted reconciliation, application/work/archive retention
and offline trust recovery, governed assignment/catalog/role transitions, public
storage/transfer/validation/pipeline payments, GPU allocation/runtime and verified
updates. The existing runtime still requires installed fixed system paths; local
fixtures cannot substitute for that boundary. The current quote/request source
does not establish the full paid-runtime gate.

Not run for these bytes: installer/systemd baseline matrix, actual paid-ML campaign,
supported GPU inference, independent security review, Internet/NAT/relay campaigns,
30-day/20-independent-host/3-region observation or production deployment. Independent
operators, reviewed real genesis, distributed production signing custody and P18
acceptance remain external dependencies; none was fabricated or waived.

### Frozen unsigned readiness increment — 2026-10-27

Final package: `dist/dainet_0.2.0~public11+source20261027.2_amd64.deb`,
SHA-256 `1fd17d5eb738ff9770d5983836b17dc65b98bffc8d104653f2d2a5cff383afff`.
Exact source archive:
`dist/dainet-source-0.2.0~public11+source20261027.2-candidate.tar.gz`,
SHA-256 `1dc2e796969d53556d6665d994a3438ee42d8826d1e6da3a3fc12ab059ddaf1c`.
All 661 archived source files were checked against `.deb.build.json`; canonical
source-map SHA-256 is
`2e4dcfc84e6480c924d412c16c33bbdfc05a966de571d72b20275e25fca678f1`.
Preserved HEAD is `ca97d008931ba77a8fb786a81d8dcd47f5b64336`, with `dirty: true`.
`dist/dainet-0.2.0~public11+source20261027.2-candidate.json` binds these artifacts.
The source snapshot precedes this final artifact/evidence entry. Owner changes
were preserved without creating a misleading clean-source commit.

The [final extracted-package check](public/evidence/readiness-20261027-package-local.log)
passed checksum/source-map consistency, exact static CLI/daemon/operator bytes,
private-default configuration validation, desktop syntax, file permissions,
packaged launch documentation and the distinct-process decision/restart/
equivocation workflow. The [final static build](public/evidence/readiness-20261027-static-release-local.log)
passed offline in the existing unprivileged development container. Earlier
public11 intermediate packages remain preserved but are superseded by `.2`,
which includes the final expiry recheck before snapshot persistence.

These artifacts are **unsigned source-review candidates**, not production
installers. The installer/systemd matrix and actual paid ML lifecycle were not
run for these bytes. No installed service, public network or external gate was
changed. The source blockers listed below and in the strict launch requirements
remain pending; producing this package does not complete Public V1.

### Funded first-contact and ordinary-peer settlement correction — 2026-10-27

Selected unblocked work: P03/P12 public funded-work integration, preserving all
pre-existing uncommitted source and owner state. Its complete acceptance gate is
an actual requester/provider/reviewer paid-inference lifecycle with final charges,
refunds, replay/concurrent-spend rejection and restart/finality-unavailable safety.
This increment completes admission/worker corrections toward that gate; it does
not accept the complete lifecycle or any P02–P18 gate.

The existing operation-67/kind-20 funded dispatch now supports first contact:
providers query a missing hold through the pinned finality sources using a
transient watch, verify signed headers and application proofs locally, then
require the exact funded provider/prompt/token commitment before saving a watch
or queue item. Settlement artifacts use the same discovery boundary with exact
funded sender/recipient authorization. Missing/corrupt/unrelated holds do not
allocate durable watches, inbox records or prompts. The bounded durable queue
survives restart; interrupted claims cannot rerun a consumed grant.
Envelope expiry is rechecked after synchronization and before watch admission;
dispatch also rechecks owner pause before enqueueing.

Settlement workers now run on peer-connected public nodes without requiring a
local consensus RPC. Vote delivery receipts use the existing durable journal.
A mempool acknowledgement no longer permanently suppresses decision retries;
the worker may resubmit until fresh finalized state ends the phase. Daemon
refreshes and watch edits are serialized, atomic snapshot writes use distinct
temporary files, and a full 64-entry watch list now fits its 16 KiB read bound.
The earlier 8 KiB bound could reject a valid full list after restart. ADR 0051,
public decision P051 and the threat model record these boundaries.

Local checks passed: `CARGO_NET_OFFLINE=true ./scripts/check.sh` (workspace
format/build/tests, strict all-target Clippy, controlled decision/restart workflow,
version commands, identity, TCP/QUIC discovery, storage, runtime configuration and
management integration); the final affected daemon suite (five tests); a separate
strict all-target Clippy run; and actual GTK smoke against a separate real daemon.
The focused daemon/protocol/scheduler run passed 25 tests. New tests authenticate
real governed application transitions and Merkle proofs under signed synthetic
headers, reject missing/corrupt proofs and changed prompt/token limits without
watch mutation, reject requests expired during synchronization, and preserve 64
concurrent watch edits. These are local fixtures,
not independent consensus sources, paid ML execution or public-network evidence.
The initial focused test failed on an old noncanonical fingerprint fixture; it
was corrected to a 64-hex fingerprint with production validation retained. The
baseline preceded the final worker retry/durable-delivery correction; affected
daemon tests and strict all-target lint passed after that correction and the final
post-lookup expiry check.

Retained local evidence: [baseline](public/evidence/readiness-20261027-baseline-local.log),
[focused suites](public/evidence/readiness-20261027-focused-local.log),
[final daemon checks](public/evidence/readiness-20261027-daemon-local.log),
[final lint](public/evidence/readiness-20261027-clippy-local.log) and
[actual GTK smoke](public/evidence/readiness-20261027-desktop-local.log).

The locked offline static release build passed in the existing
`dainet-check:1.85.1` development container, with networking disabled and an
unprivileged build user. The host still lacks `musl-gcc`; the container supplies
the compiler. A fresh read-only NVIDIA query now succeeds: GTX 1650 Ti, driver
595.99.02. This supersedes the older failed-driver probe for inventory only;
supported installed GPU inference and desktop allocation remain unverified.

Not run: installer/systemd baseline matrix for these new bytes, a new actual paid
ML requester/provider/reviewer campaign, supported GPU runtime verification,
Internet/NAT/relay campaigns, independent security assessment or public deployment.
No host service, driver, configuration, identity, model or private balance changed.
Required external operators, distributed production signing custody, observation
and deployment acceptance remain pending.

Next exact source task: integrate peer quotes and explicit maximum-debit review,
requester result verification/delivery and cancellation/refunds into ordinary
public Use AI. Then complete lifetime application/work/artifact retention and
authenticated expired/offline recovery, governed work-assignment/catalog/role
transitions, public storage/transfer/validation/pipeline payments and the remaining
desktop/update/hardware flows. See the strict launch checklist; these are source
requirements, not work blocked by external acceptance.

### Frozen unsigned source-review candidate — 2026-10-09

Final candidate: `dist/dainet_0.2.0~public10+source20261009.1_amd64.deb`,
SHA-256 `89e16d2df04fa5b6f58813efcea5387ef1679cd4c4102b73906c29dc6758a5be`.
Frozen source archive: `dist/dainet-source-0.2.0~public10+source20261009.1-candidate.tar.gz`,
SHA-256 `98414340bf0dcd74930f79064c4308c32bd4d03db75aa7ac1ea3dd75c989790c`.
The `.deb.build.json` records preserved HEAD `ca97d008931ba77a8fb786a81d8dcd47f5b64336`,
`dirty: true`, all 653 source-file hashes, the lockfile hash and actual Rust 1.85.1
version. Its canonical source-map hash is
`dcd78f225dda2f628a2cb27984e60f203811829cc21f9c349d589bf4634cadde`.
Every archived source file was verified against that exact manifest. The archive
captures source/docs before this final evidence entry; no owner changes were
discarded or committed merely to label the package clean.

The host static build failed because its musl C compiler is absent. The existing
`dainet-check:1.85.1` development container supplied the actual compiler with
networking disabled and an unprivileged build user; locked offline release build
passed. No host package, service, driver, key, configuration or model was changed.
`scripts/test-packaged-public-candidate.py` passed on the final extracted package:
checksums/source-map consistency, exact built CLI/daemon/operator bytes, private
default config validation, desktop syntax, least-privilege file modes, packaged
readiness documentation and real distinct-process decision/restart/equivocation
workflow. This is extracted-package engineering evidence, not installed systemd,
independent ML execution, operator independence or public acceptance.

The earlier `public10+source20261009` package is superseded by `.1`, which also
clears a peer bundle's local validation-execution flag on first join. Final focused
profile tests (eight), verifier tests (13), GTK smoke, strict all-target Clippy,
Rust formatting and diff whitespace checks pass. The baseline passed before the
last small migration/status/validation corrections; affected checks were rerun
afterward rather than repeating unrelated campaigns. These artifacts are unsigned
candidates; installed-baseline matrix, independent signing/approval, public
deployment and all pending gates remain unaccepted. Source requirements below
and in the strict launch checklist still prevent public-launch readiness.

### Source-based launch audit and safety integration — 2026-10-09

The owner requested completion for public launch, with code as the source of
truth and minimum required tests. Existing uncommitted submission/finality work
was preserved and integrated; its missing libp2p behaviour, service channel,
bounded workers and request routing originally prevented a workspace build.
`/dainet/submission/1` now carries canonical signed transaction bytes to
profile-pinned peers, with bans, authentication, queues, rate limits and
deadlines. A reply means mempool submission, never inclusion or finality. The
loopback consensus bridge is bounded by a six-second timeout.

Identity-aware daemon journals now retain the original pin and all historical
headers while adding locally signed restart seals every 256 adjacent verified
headers. Restart replay is bounded without the old 4,096-header lifetime stop;
current-head freshness, clock floor and conflict latches remain mandatory.
The focused test advanced 4,100 genuinely signed test headers, restarted beyond
the original checkpoint's trust period and rejected a wrong key, tampered seal
and expired head. All 13 verifier tests passed in the final baseline invocation.
This does **not** repair previously expired founder histories or implement disk
archive compaction, application checkpoints, reservation retention or local
work/signature retention. Those remain source blockers.

Compute contribution has a separate revision-bound preview/apply control;
resource edits do not enable it. The native desktop and bounded helper expose
that control. First-join preview/apply and desktop review now accept only an
explicitly pinned schema-2 peer-only permissionless **candidate** profile plus
its exact registry policy. First join preserves identity/data/cache/socket
paths, keeps storage, compute and local validation execution disabled, uses available TCP/QUIC listener
ports, requires explicit restart approval and rejects established network trust
or any retained public trust/submission state. Production enabling and profile
rotation are excluded from first join. No centrally fetched profile or
automatic trust-on-download is introduced.

The audit also found that ordinary community/pipeline requests and inbound
private work protocols could still use provisional private accounting in public
mode. Public modes now reject those legacy paid-work paths and private credit
imports/automatic grants. The separately implemented proof-finalized funded
reference execution remains available; integrating ordinary Use AI requests,
peer quotes and returned results into that path is still required. A local
private history is never a public allocation or a public reward source.

The owner reaffirmed no central authority and requested lessons from P2P and
Bitcoin. The implementation direction retains independently verified consensus,
replaceable peer discovery/relay/submission, community-governed validator roles
and user-selected funded offers. No automatic newcomer subsidy or discretionary
minting is selected; monetary assets and a replacement PoW consensus were not
authorized. Independently administered real genesis participants and finite
published genesis allocations are still required before deployment.

Local checks completed: locked offline workspace build, strict all-target
Clippy, eight API profile/config security checks, eight authenticated peer
transport checks, daemon management smoke and actual GTK desktop smoke. The
new first-join daemon smoke initially found a port collision with the existing
host listener; first join now uses OS-selected ports. The complete
`CARGO_NET_OFFLINE=true ./scripts/check.sh` invocation passed, including all
existing workspace tests, controlled decision/restart/equivocation workflow,
TCP/QUIC discovery, store/runtime/identity checks and the new daemon first-join
and public provisional-work rejection case. Final GTK smoke also passed.
API profile tests were run separately after adding first join (eight passed).
After that baseline, conflict status was corrected to override even a still-fresh
cached balance view, and live legacy verifier migration now seals its fully
replay-verified head during open so it can proceed at the old capacity. Daemon
units pass; the final affected verifier suite passed all 13 tests (315.26 seconds),
including live legacy migration, 4,100 signed headers and seal tampering/expiry.
The final actual GTK smoke additionally passed peer-join review/cancel with the
real CLI preview, unchanged configuration and no contribution opt-in. First join
also forces the local registry validation-execution flag off without changing its
authority policy ID; the focused profile/config suite covers that separation.
These are source/local integration checks only, not hosted CI, independent
operators, Internet connectivity, honest-work or production evidence. New
candidate packaging is complete; its exact artifact/check results are recorded
above. The installer matrix and deployment were not run this turn.

Current capability blocker: `/usr/bin/nvidia-smi` is present but fails to
communicate with the NVIDIA driver on this host. Earlier GPU probe evidence
does not establish present hardware availability or a supported desktop GPU
runtime. No host driver/service/configuration was changed. Independent operators,
security review, distributed production release custody, observation and actual
deployment acceptance remain pending. See [strict remaining launch requirements](public/PUBLIC_LAUNCH_REQUIREMENTS.md).

### Controlled Internet peer and immutable-checkpoint correction — 2026-09-24

The public9 package was checksum/signature verified and installed on the
founder-controlled Ubuntu 24.04 server at `2.24.122.43`. Its preserved node is
`ed25519:f5bcebe075239271531c85c84b732ef9f99a3ef65713bab09fb3f19afb46d9fd`
with peer ID `12D3KooWSMd8wp81WbQai8jejT1vug7NvcwV1T9R93czuQaMECSY`. The isolated CPU
runtime is active and the opt-in policy is bounded to two cores, 4 GiB RAM and
one concurrent job. Direct authenticated sessions to the co-located validators
were observed over the public Internet. This server remains founder-operated;
it is not independent P07/P14 evidence.

The attempted post-genesis endpoint/checkpoint replacement exposed an existing
fail-closed boundary rather than completing finality. All five existing local
verifier journals retain the immutable height-343 pin and end at height 4,438
after their 4,096-header budget; the one-day trust period is expired. Freshly
signed height-31,228 and height-31,316 profiles were therefore rejected with
`trust pin or policy mismatch; no automatic reset`. No trust database was
deleted or reset. The affected generated profiles are retained as failed
operational evidence and must not be published as valid rotations.

Source now prevents the founder apply helper from changing an established
profile fingerprint. The create-new provisioner accepts up to four explicit
public bootstrap/relay addresses, bounded finite additional genesis allocations,
a distinct network ID and a network-specific installed-node data subdirectory.
The next controlled deployment uses a new genesis that includes the known
Internet peer from its first immutable signed profile. Authenticated descendant
checkpoint migration/compaction remains unimplemented and required before any
long-lived or accepted public network. External gates remain pending.

The first create-new `dainet-public-poc1` seed is also retained only as failed
evidence. Its height-22 checkpoint preceded the first available activated-policy
proof at state height 23, so the Internet peer failed closed with `application
encoding size`. The provisioner now refuses to sign until the policy, assignment
and every allocated account return non-empty committed proofs at the exact
checkpoint. No POC1 verifier state is reused by the replacement seed.

### Bounded longer Web AI responses — 2026-09-24

The one-line response report was reproduced as configured truncation: Web AI
defaulted to 16 generated tokens and each validated runtime/network job is capped
at 32. The page now defaults to a 64-token response and permits a reviewed maximum
of 128 without weakening that job boundary. A `length` finish automatically
starts the next 32-token-or-smaller continuation with the original prompt and
response-so-far as an explicit assistant prefix; natural model completion,
cancellation, failure or the total limit stops the chain. The prefix is bound by
a distinct continuation commitment and the authenticated provider acceptance,
and the isolated runtime generates only the subsequent tokens. Progress identifies
each continuation and the final status distinguishes natural completion from
reaching the configured limit.

Automatic/community review now states the number of bounded jobs, total response
limit, total maximum charge and continuation-context disclosure. Every segment's
submitted budget is at most its own token limit, so the chain cannot exceed the
reviewed total. The pure JavaScript planner passes 1, 32, 33 and 128-token boundary
checks and rejects 129; JavaScript/Python syntax, Rust formatting and diff
whitespace pass. The full `scripts/check.sh` baseline also passes, including
locked workspace tests, strict lint, controlled multi-process decisions, peer
discovery/storage/runtime checks and authenticated management integration.

An intermediate clean **0.2.0~public8** candidate proved that the browser crossed
the first 32-token boundary, but its natural-language continuation instruction
made SmolLM repeat the opening segment. It was superseded rather than presented
as the completed fix. Clean source **9e61da6** replaces that heuristic with the
bound causal prefix and produced **0.2.0~public9**, SHA-256
`03166893c8df07abc605e16e6ae479d5c3f9258666ea429b39c2c02dbc323e4d`.
The public9 review bundle is
`dist/dainet-linux-amd64-0.2.0-public9-candidate.tar.gz`, SHA-256
`d2fac630dfc517f30f8d2a025c34ae101e1ac4dc36a066d4d2087c7d1e96f996`.
The extracted-package workflow passed, and package/bundle checksum signatures
verified with the same-host founder development fingerprint
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`; this is not production custody.

Both retained VM peers now run the exact public9 package with their identities,
configs and model state preserved. VM2 initially stopped configuration on missing
declared desktop dependencies; Ubuntu repositories supplied them and an explicit
`--force-confold` configuration retained its operator file. Both node/runtime
service pairs are active, and VM1 reports two connected peers, one compute peer
and sharing enabled. A real authenticated headless-browser request generated 64
tokens across two local bounded jobs. It observed continuation 2/2, extended the
answer from 158 to 334 characters without repeating the opening, and accurately
reported the 64-token total limit. CPU execution took 257 seconds because this
reference runtime reloads and recomputes context without a KV cache; progress and
cancellation remained active. This is installed local engineering evidence, not
independent/public acceptance. No external gate is changed or accepted.

### Web AI fenced-code display correction — 2026-09-24

A live community request confirmed that code deltas reached the authenticated
stream, but the browser view had only a plain-text append path. The 32-token test
ceiling also commonly stopped a response before its closing Markdown fence. The
Web AI renderer now recognizes complete and still-open fenced code blocks while
streaming, labels their declared language, keeps long lines scrollable and adds
a Copy control. It is deliberately not a general Markdown/HTML interpreter:
all model output remains assigned through DOM `textContent`, including content
that resembles script markup.

The focused JavaScript regression covers ordinary prose, complete Python,
truncated Rust and inert script-like code. JavaScript syntax, Python syntax,
Rust formatting and diff whitespace pass locally. The full `scripts/check.sh`
baseline also passes, including locked workspace tests, strict lint, the
controlled multi-process decision workflow, peer discovery/storage/runtime
checks, and the authenticated loopback Web AI gate.

Clean source **d08bb6a** produced package **0.2.0~public7**, SHA-256
`acbe01948b59844bda31236fd261d32019238f174cccf6a60f8e2561efd413a5`,
and review bundle
`dist/dainet-linux-amd64-0.2.0-public7-candidate.tar.gz`, SHA-256
`ca9bafecb3c17f67b5641c9c20e2d12efbe3bbe4455b8e6e478b69aa55a71f28`.
The extracted-package workflow passed. Both checksum records were signed and
verified with founder development fingerprint
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`; this remains same-host development
custody, not P16 production custody.

Retained VM1 upgraded from public6 to the exact public7 package with its
operator conffile, identity, model cache and peer state preserved. The packaged
node and runtime services are active, with two connected peers, one compute peer
and sharing enabled. The host tunnel served `response.js` byte-for-byte from the
new daemon. A real headless-browser session then opened the authenticated Web AI
page, ran the installed SmolLM2 model locally, and observed one `python` code
block containing `def print_hello()` after a completed streamed response. This
is local installed engineering evidence; the fix does not change or accept any
external public-network gate.

### Local Web AI and installable public-testing release work — 2026-09-24

The source candidate adds a responsive browser Use AI workspace served directly
by the node's loopback-only gateway. It has no hosted service or third-party web
dependency, uses the existing authenticated OpenAI-compatible streaming path,
shows model and peer state, supports cancellation and elapsed-time feedback, and
requires a privacy/budget confirmation before community or automatic execution.
The GTK desktop launches it through a fixed management allowlist with independent
loopback URL validation. New package configurations enable `127.0.0.1:8123`;
existing conffiles remain operator-owned and are not silently replaced.

The full local `scripts/check.sh` baseline passed: locked workspace build and
tests, strict all-target Clippy, controlled decision workflow, identity,
TCP/QUIC discovery, storage, runtime-configuration and real management/daemon
integration. The management gate exercised the actual loopback page, restrictive
headers, unauthenticated rejection, authenticated status and desktop launch URL.
Python/JavaScript syntax and diff-whitespace checks passed. Desktop and mobile
headless renders were inspected locally; this is a visual engineering check, not
human accessibility or external acceptance.

Clean source **550c409** produced package **0.2.0~public6**, SHA-256
`82467702565be63251e1359fbe938c9bfc34a9909723b01fefafd8247b958ced`.
The extracted-package gate passed the included desktop Python payload, exact
static binaries/operator tools and controlled multi-process decision workflow.
The review bundle is
`dist/dainet-linux-amd64-0.2.0-public6-candidate.tar.gz`, SHA-256
`54b0c05ae51490b4a610b1f9fd9e67a02554a5a90463d98f0517ef5c588e38e3`.
Package and bundle checksum records were signed and locally verified with founder
development fingerprint `7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`. That same-host key is not
production custody and does not close P16.

The exact package upgraded retained VM1 from `0.2.0~public5vm2`. Its node
identity, operator config and model/cache state were preserved; the missing
declared GTK/Polkit dependencies were installed from Ubuntu 24.04 repositories,
and the existing conffile was explicitly retained. Because upgrades correctly do
not replace conffiles, the loopback gateway was then added with a recoverable
pre-edit backup. Both services returned active and the node reconnected to its
two controlled peers. A host-local SSH loopback tunnel exposes only VM1's loopback
web port to the retained desktop client; it is not a public ingress path or
runtime dependency for normal installations.

The installed web gateway returned the compiled page and authenticated status
showing two connected peers, one compute peer and 32 provisional test credits.
It streamed a real two-token SmolLM2 community request (`cbb3aca665c4abbd9ce1e4aa1e57cd55`)
to completion with an acknowledged two-unit signed receipt. A reciprocal real
18-token request paid VM1 and restored its available test balance to 32. A live
1440x960 render showed the authorized online state. These are controlled local
host/VM checks, not a supported-OS clean-install matrix, independent operator,
Internet, production or external acceptance evidence. Public reachability,
independent operators, production signing custody, external security review and
observation remain pending.

### Controlled physical-host plus two-VM resource-sharing gate — 2026-09-23

A new repeatable harness uses the physical Linux host as one DAInet peer and two
separate KVM-backed Ubuntu VMs as compute peers. It installs the checksum-signed
node package and hash-locked offline Python runtime in each clean VM, creates
three distinct node identities, applies an explicit private allowlist and
two-validator registry quorum, and connects the guests through local QEMU port
forwarding without changing the installed public node or Astrill VPN.

The retained run at `.build/three-peer-host-vms/20260923-100554/evidence.json`
passed authenticated three-peer discovery. Both VM validators transferred and
independently executed the new exact SmolLM2 network-validation suite. VM1 then
requested community execution specifically from VM2; the real pinned 135M model
returned `Clear, sunny,` and produced an acknowledged signed work receipt. A
separate admitted reference pipeline was reduced to stage 1 on VM1 and stage 2
on VM2; hybrid local/remote execution returned `world world`, proving partial
model storage and execution only for a manifest with explicit stage boundaries.
SmolLM2 itself remains whole-model-only and was not represented as arbitrarily
sharded.

The successful peers remain running for local inspection as Docker-hosted QEMU
processes `dainet-three-peer-20260923-100554-vm1` and `...-vm2`, plus the
unprivileged host daemon recorded in the evidence file. VM package
`0.2.0~public5vm2` was signed by the same-host founder development key and is not
a production release signature. Its build was made from the working tree atop
`60932c0`, so it is controlled development evidence rather than a clean release
artifact. The system-installed host package remains `0.2.0~public4`; the test
host peer uses the newly built static binaries and isolated `.build` state.

The first subsequent baseline attempt exhausted the development filesystem while
creating fresh debug metadata. The isolated host test daemon stopped on SQLite's
`database is full` error; both VM peers stayed online. Four disposable failed-run
overlays created during this task were deleted, restoring about 12 GiB. The same
retained host identity/state was restarted as the user unit
`dainet-three-peer-host.service`, became healthy with zero restarts, and
reconnected to both signed compute peers. No installed service, validator
journal, successful VM disk, identity, or accepted evidence was deleted or reset.

The full local `scripts/check.sh` baseline passed after the controlled VM run:
locked workspace build and tests, strict all-target Clippy, controlled
multi-process decision workflow, version commands, and the identity, discovery,
store, runtime, trained-model rejection and management integration gates. Python
compilation and diff whitespace checks also passed. These same-host VMs are not
independent operators or public Internet peers and do not close P07 or P14–P18,
security review, observation, production custody, public reachability, or the
existing finality-journal longevity blocker.

A follow-up desktop usability correction auto-connects the node manager at
launch and gives inference its own selectable status line and active spinner.
Pre-submit failures such as an empty prompt, an unavailable model, another
operation in progress, or a community credit ceiling below the requested token
ceiling are now reported on that page instead of only in the window footer.
The retained live three-peer node passed an actual GTK auto-connect and visible
budget-validation check without creating a job, and the focused inference
accessibility/resource suite passed against an actual daemon. The exact desktop
transport then completed a three-token SmolLM2 community request in 17.9 seconds
with output `I'm ready` and an acknowledged three-unit receipt. A subsequent
live GTK community request visibly advanced through the active spinner and
elapsed-time states, completed with output `I'm`, and produced an acknowledged
two-unit receipt. The broader
`tests/desktop-smoke.py` source check was not run on this host because `Xvfb` is
not installed; its new focused assertion remains pending that environment. This
local desktop convenience and same-host test transport are engineering setup,
not public-network or independent-operator evidence.

The retained lab later exposed two stored roots in hash order, causing the Use
AI page to default to the split untrained pipeline fixture rather than SmolLM2.
Whole-model community job `32e606112f99cb94b8152d4a281cef1c` therefore failed
when the selected provider correctly found only its stage-2 artifact; it charged
zero credits and left all three peers healthy. The desktop now accepts a
validated preferred stored-model root, and the local lab launcher pins the
admitted SmolLM2 root without removing the pipeline fixture or changing network
identity. A live GTK check confirmed the preferred selection, and the exact
desktop transport then completed a 17-token SmolLM2 community request in about
50 seconds with an acknowledged 17-unit receipt. A reciprocal real workload
restored the desktop requester to 32 available test credits. Python compilation,
the inference accessibility/resource suite, the real peer/job operations suite,
and diff whitespace checks passed. This remains controlled local evidence.

### Automatic direct-path and relay fallback source increment — 2026-09-22

Public-mode nodes now attempt automatic UPnP port mappings, retain AutoNAT
reachability classification, use DCUtR hole punching, and keep bounded circuit
relay reservations as the fallback when direct ingress is unavailable. Failed
static relay listeners are retried on a bounded maintenance interval. Signed
short-lived capability records prefer confirmed external addresses and active
relay addresses rather than publishing wildcard listeners; management control
schema 10 reports reachability, external and relay addresses, UPnP state, relay
state, and whether each peer path is direct, relayed, mixed, or disconnected.
Private-mode behavior remains unchanged.

The full local `scripts/check.sh` gate passed with incremental compilation and
debug symbols disabled to fit the development host: locked workspace build and
tests, strict all-target Clippy, controlled multi-process decisions, version
commands, and identity/discovery TCP+QUIC/store/runtime/management smoke gates.
The focused P2P suite has eight passing tests, including address selection and
connection-path state. These are local source-development checks only. No
unrelated Internet host has yet demonstrated UPnP mapping, NAT traversal, relay
reservation, VPN-to-non-VPN continuity, or fresh-node bootstrap against this
increment. P07, P14, P17, independent operators, production custody, security
review, and the observation period remain pending. At least one profile-pinned
bootstrap or relay must be reachable for a completely fresh node to enter the
DHT; those peers are participant roles, not a centralized authority.

Clean source commit `35dfc6fc323823565fc7f7ec66d5ed85f03d200b`
produced static Rust 1.85.1 MUSL binaries and candidate package
`dist/dainet_0.2.0~public5_amd64.deb`, SHA-256
`a23426c4f32001dd3b93206e58b16761ec19a7bbb55ec666f07c0ce681ccccf6`.
Its build metadata reports `dirty: false`; the extracted desktop/operator
package passed permission checks, Python byte-compilation, exact binary checks,
and the controlled multi-process accept/reject/adjudication workflow. The
checksum has a verified signature from same-host founder key
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`, not P16 production custody.

The four founder containers were rebuilt from those exact binaries and safely
recreated without changing the active Astrill tunnel. All four became healthy,
reconnected over authenticated direct paths with fresh signed records, and
converged at CometBFT height 13036 with `catching_up=false`. In this same-host
environment every peer reported AutoNAT `unknown`, UPnP `unavailable`, no active
relay address and relay state `connecting`; therefore this is negative local
environment evidence, not successful NAT traversal or public reachability. The
host package remains `0.2.0~public4`, active with zero service restarts, because
the local Polkit administrator prompt for the verified public5 offline upgrade
was not completed; no partial host installation occurred and its configuration
hash remained unchanged.

The same post-restart audit also found an independent pre-existing longevity
blocker: every founder validator's durable light-client journal has retained its
maximum 4,096 adjacent headers and stops at proof-header height 4,438 with
`trust journal capacity; preserve history`. Consensus and authenticated peer
transport continue, but the last finalized application snapshot is stale and
funding/settlement correctly fail closed. No journal was deleted, truncated or
reset. A reviewed bounded compaction/checkpoint-continuation design and migration
is required before this network can support unattended operation; merely raising
the limit would defer rather than fix the problem. This blocks production
readiness even though it is separate from the VPN/NAT connectivity increment.

### Founder-operated peer seed deployed locally — 2026-09-22

A one-host founder seed is running in four Docker containers beside the
installed host node. It has no required HTTP or hosted coordinator: the
installed node is connected directly to all four peers over authenticated
libp2p, finality queries use `/dainet/finality/1`, and CometBFT RPC remains on
numeric loopback addresses. All four validators were observed at height 879,
with `catching_up=false`; the four containers were healthy and the installed
service had zero restarts. This is live local operational evidence, not hosted CI
or independent/public reachability evidence.

The active immutable schema-2 profile fingerprint is
`5ad719a3c73793766ea3e2a07bd267068e7a45c8d646821a394f53a9beb84761`.
Its detached Ed25519 OpenPGP signature verifies under founder key
`7E600AE57A0CC30C7427BC0B27FDD5C653C7F8F0`. The key remains in same-host
founder custody and is not a P16 production signing authority. The profile pins
chain `dainet-5b68c33d2b51607e910b5b5bd92006c37baca6a7`, application genesis
`5b68c33d2b51607e910b5b5bd92006c37baca6a79c57db241b8bd4d73f5ed75f`,
checkpoint height 343 and checkpoint
`c75bfdd7d6867d3f97a984166b00b636e0a80c283b2ce75539fcdb983f675d42`.
The activated work-policy commitment is
`92065100643e1289cb35df994e04a8e63f1c9c87e9536111d1c6d1aa4b11d769`
and the three-of-four registry policy is
`blake3:6c9255a85cccee0f4f07bda7b132737144c569a865405db3f51ae094414eb8cb`.
The local account's profile-bound finalized snapshot reported 1,000,000
available units, an enabled policy, and a fresh age of zero seconds. The display
snapshot remains deliberately non-spend-authoritative; the funding boundary
must obtain its own fresh proof.

The signed profile contains four bootstrap/finality peer identities and two
relay addresses at the declared public IPv4 address, plus LAN bootstrap variants.
All four identities are distinct but share one machine and operator. The public
address is only an ingress commitment: reachability from an unrelated Internet
host, firewall/NAT/VPN forwarding, independent operators, security review,
production key custody, the observation window and P14–P18 acceptance are still
pending. The same-host deployment must therefore be described as a founder seed
or production-mode candidate, never an accepted production network.

An Astrill ingress check on 2026-09-22 kept the owner's required always-on VPN
connected. WireGuard egress and both split-default routes were active, and an
independent DNS reflector reported the profile-pinned IPv4 `5.42.206.34`.
Astrill manual port forwarding was enabled and assigned shared-IP port `51173`;
after the required reconnect, a temporary TCP listener was bound on that port.
A full external TCP scan of all 65,535 ports nevertheless reported no open or
filtered ports. The temporary listener was then removed. The four DAInet peer
listeners on `30401`–`30404` therefore remain externally unverified/unreachable
through this tunnel. Astrill's published forwarding procedure requires its
OpenVPN mode, while the installed Linux client exposes OpenWeb, StealthVPN and
WireGuard; changing away from the active tunnel would disconnect the owner's
required connection and was not authorized. No profile address, fingerprint,
trust state or firewall rule was changed. Closing public ingress still requires
a forwarding-capable dedicated/private address, a separately reachable public
relay/bootstrap, or an explicitly authorized maintenance window to validate a
different Astrill protocol. This is local operational evidence, not P07/P14
acceptance.

Provisioning is reproducible through `scripts/provision-founder-network.py` and
`deploy/founder-network/`; private keys and mutable state stay in an ignored
mode-0700 directory. `scripts/apply-founder-profile.py` verifies the detached
signature and the profile pin, rewrites configs atomically, and never resets the
durable verifier. Historical application states are reconstructed from the
append-only journal so a new client can advance from the immutable checkpoint
after validator restart.

The post-public1 source increment implements P045/P046's peer-only production
finality path. Profile schema 2 rejects every HTTP(S) finality source, pins two to
eight distinct Ed25519 query identities, and requires a bootstrap multiaddress for
each. `/dainet/finality/1` is a separate Noise-authenticated libp2p
request/response protocol with bounded canonical Protobuf frames, deadlines,
queues, workers and shared peer rate limits. Pinned validator peers build bounded
bundles from numeric-loopback CometBFT RPC; clients retain two-witness agreement,
durable light-client verification and application-proof validation. The focused
profile tests and a real two-node authenticated request/response test pass
locally. `scripts/check.sh` also passes in full: locked workspace build/tests,
strict all-target Clippy, controlled multi-process decisions, version commands
and the identity/discovery TCP+QUIC/store/runtime/management smoke gates. These
are local development checks, not hosted CI or external evidence. Package and
installed-upgrade evidence for this increment is recorded below. The
frozen public1 candidate predates P046 and is superseded for peer-only production.
At the time of the public2 check no public profile/genesis or deployed peer had
been created; the founder seed above is the later, explicitly bounded deployment.

Clean source commit `5e5c3009fae8becaa1b5163b8eaa32c90d2aa023` produced the
unsigned local candidate `dist/dainet_0.2.0~public2_amd64.deb`, SHA-256
`be466b8da9fa332b8900c5072a0e832a12a35dbe712510af9e6916f1dd714d4a`.
Its build metadata reports `dirty: false`, Rust 1.85.1 and the musl target. The
exact extracted package passed `test-packaged-public-candidate.py`, including the
controlled multi-process decision workflow. It was then verified with a newly
generated one-day disposable local test key and upgraded on the development
Ubuntu host from `0.2.0~desktop19` through the offline hardened installer.
Debian retained the modified private conffile; its hash and the protected node
identity hash were unchanged. The service stopped cleanly, restarted with zero
restart attempts and reported healthy through the service account. The installed
GTK launcher remained live for an eight-second display smoke and was then
terminated; the daemon was left active. The node database changed only across
the expected stop/start audit boundary. This is one local in-place candidate
upgrade, not a clean-host matrix, production signature, public-network test or
external acceptance evidence.

The installed host was subsequently upgraded to locally signed development
package `0.2.0~public3`, SHA-256
`508c43f6dcbb999f15b6019d4b9d72bf9ba782cc01fb8803d844019b72896d5a`,
before joining the founder seed. Its signature uses the same founder key noted
above, not separated production release custody. The package build records a
dirty source tree and is operational development evidence only; it is not the
clean release candidate.

The founder-seed implementation was frozen at clean source commit
`3e30f397df2abbee392b2ce9923cdbefd6c871c1`. The full local `scripts/check.sh`
gate passed immediately before the commit. Static workspace binaries were then
rebuilt from that exact clean revision with Rust 1.85.1 for
`x86_64-unknown-linux-musl`. Package `0.2.0~public4`, SHA-256
`93dd74203dadbeb2d0556b24d05ee0febf45b1c1eaf9812dedd543e5751d0cc2`,
reports `dirty: false`; its extracted operator tools passed the controlled
multi-process accept/reject/adjudication gate. The package checksum has a
verified signature from the same local founder key. This remains candidate
signing, not P16 production custody.

The hardened offline installer upgraded the host from public3 to public4 while
preserving byte-identical production configuration and node-identity hashes.
After upgrading and rebuilding/restarting the four-node image, all containers
were healthy, all validators were converged at height 1284 with
`catching_up=false`, the host service was active with zero restarts, and the host
again had four connected peers with fresh signed records. A fresh finalized
snapshot reported the expected profile, enabled policy and 1,000,000 available
units. These exact-host checks do not close clean-host installation, independent
operator, Internet ingress, observation, external review or production-custody
gates.

Main was repaired at source commit `4a9442f`: the duplicate
`dainet-public-application` dependency was removed, the existing bounded
loopback consensus client was exported, and strict lint-only findings were fixed
without suppressions. In the pinned Rust 1.85.1 container,
`cargo fmt --all -- --check`, workspace build/test, strict all-target Clippy and
`scripts/check.sh` pass. This is local source evidence, not hosted CI evidence.

The earlier increment added a dormant `production` profile/configuration/P2P mode.
It requires an explicit `production_enabled` switch, cannot masquerade as either
testnet mode, and bound two to eight distinct HTTPS finality/query sources into
the pinned profile fingerprint. Private behavior is unchanged and no balance is
migrated. Focused API/P2P tests, workspace tests and strict Clippy pass locally.
Daemon-operated finality retrieval now uses the pinned checkpoint, bounded
no-redirect source requests, two-source header agreement, the durable verifier,
application-proof checks and atomic owner-only snapshots. Management exposes
finalized/stale/unavailable/conflict without treating the snapshot as spendable.
At source commit `0b169b5`, the full locked workspace tests, build, strict
all-target Clippy and `scripts/check.sh` pass in the pinned Rust 1.85.1 container.
This is historical local development evidence only; P046 supersedes its
production transport while retaining schema 1 for non-production compatibility.
The validator-side `dainet-finality-source` now keeps CometBFT/ABCI loopback-only,
serves bounded light blocks and retained application proofs, and is packaged as
an optional operator tool. Profiles additionally pin reservation genesis and work
policy. The daemon's local `public_fund` boundary re-fetches finality, verifies
the account/assignment/active policy, validates existing settlement rules and
balance, then atomically reserves the payer sequence before signing. It now
submits only through configured numeric loopback CometBFT RPC, verifies the
returned transaction hash, and durably distinguishes submitted, pending, included
and proof-finalized state. Focused tests and strict Clippy pass. Normal desktop
funding construction, governed provider completion/evidence publication and the
full local multi-process review/adjudication E2E remain active source gates;
production activation and P07–P18
external acceptance remain incomplete.
The existing libp2p request-response channel now accepts seven bounded public
settlement artifact operations. Signed canonical envelopes bind network, profile,
intent and authenticated peer, then enter a durable bounded replay-protected inbox
atomically. Transport admission itself is not a review or settlement decision.
Quorum aggregation and submission are now daemon-operated for independently
received review and adjudication fragments. The shared settlement-library path
requires fresh finalized reservation state, exact funded starts, authorized
distinct committee members, matching verdicts and valid signatures before it can
construct the existing review/adjudication operation.
Finalized closed reservations are now pruned from the 64-entry watch set, while
missing/unproven reservations are retained. Structured management status includes
the durable settlement-inbox count.
Settlement artifacts and finality watches now bind payer and intent, allowing
non-payer role nodes to retrieve the correct finalized reservation while proving
their own account separately. The query source cannot assert payer authority; the
reservation proof verifier remains authoritative.
The daemon now uses the existing durable finality signer to create and submit
funded reviewer/adjudicator starts for the local assigned identity. Starts require
fresh witnessed state and enabled, unpaused contribution, and independent work is
not launched until the start is observed in finalized reservation state.
The owner-only `public send` path now provides bounded outbound delivery without
exposing the node key: the daemon requires fresh finalized reservation state,
the correct local artifact role and a funded participant destination, then checks
the peer's durable-inbox acknowledgment. Exact retries reuse one durably cached
five-minute envelope, sequence, nonce and inbox entry; distinct payloads remain
visible as possible equivocation. Focused scheduler and daemon role/recipient
checks pass locally.
Evidence-reference version 2 now carries a bounded canonical prompt/transcript
bundle authenticated by the provider transport identity. The daemon reconstructs
the exact funded job and provider result, invokes the existing pinned isolated
reference adapter only after the local funded start is finalized, and signs either
agreement or a commitment-bound completed mismatch. Runtime/setup failure signs
nothing; a durable pre-handoff tombstone prevents automatic failure/crash reruns.
Each local vote is durable before delivery and bound to its exact role
start, so restart cannot silently recompute or replace it. The new packaged
`dainet-reference-evidence` tool creates the provider artifact; distribution is
still an explicit provider operation. Focused protocol, reference-execution,
scheduler and daemon tests plus strict affected-target Clippy pass locally. Raw
prompts are visible to committee operators and their local inbox storage; evidence
egress is restricted to the active review/adjudication phase. Fragment selection
now validates and deduplicates each voter within an exact-decision group, so an
extra malformed/conflicting minority fragment cannot poison an otherwise valid
quorum; simultaneous distinct valid quorums fail closed. Management exposes
attempt/completion counts without treating them as settlement evidence. This
does not accept P02/P12 or any public deployment gate.
The complete local `scripts/check.sh` baseline then passed the locked workspace
build/tests, formatting, strict all-target Clippy, version commands, identity,
TCP/QUIC discovery, storage, runtime-configuration and management gates with the
inline-evidence/vote path present. The subsequent one-shot pre-runtime tombstone
hardening passed its focused scheduler/daemon tests and strict affected-target
Clippy. Phase-scoped evidence egress, per-fragment validation, provider-start
nonce binding and Byzantine-noise-resistant quorum selection then passed focused
settlement/daemon tests, strict affected-target Clippy and the management smoke
gate. These are local engineering checks, not hosted CI or public acceptance.
On 2026-09-21, a complete local `scripts/check.sh` run passed locked workspace
build/tests, formatting, strict all-target Clippy, version commands, identity,
TCP/QUIC discovery, storage, runtime-configuration and management gates. Final
CLI no-follow/bounded-read and restart-durable outbox hardening then passed the
focused scheduler/daemon tests plus strict affected-target Clippy. The first
baseline attempt completed its workspace tests but ran out of host disk during Clippy; only
regenerable Cargo target directories were cleaned before the successful unchanged
rerun. This is local source evidence, not hosted CI, Internet-operation or external
acceptance evidence.
The governed provider path now owns start preparation/signing, exact-start
finality wait, one-use installed runtime execution, canonical event capture,
fresh-proof result signing and result submission. The matching evidence artifact
is staged durably before submission and is distributed automatically only after
the same unique result is witnessed in finalized state. Exact acknowledged
deliveries survive restart; missing recipients remain retryable, reviewer and
adjudicator disclosure stays phase-scoped, and pause does not strand evidence for
already completed work. The manual `public complete` command remains a checked
recovery path. Focused scheduler, protocol, settlement, reference-execution and
daemon tests plus strict affected-target Clippy pass locally.

The desktop Credits page now supports bounded unsigned public-funding import,
fresh read-only preview, explicit confirmation and submission through the fixed
helper/management allowlist. The preview validates v2 assignment/role/deadline
and charge terms against finalized sequence/balance and the profile-pinned
reservation genesis, then shows exact reservation, maximum debit, verification
and committee prompt-disclosure terms. Balance admission uses the exact role-cap
sum the atomic ledger reserves; a higher signed maximum-debit ceiling is displayed
but is not falsely treated as an additional reservation. Confirmation
binds intent/debit and is revalidated before the existing proof-bound daemon
signer; cached display state grants no authority. Python syntax and focused helper
boundary checks pass locally. The installed Ubuntu 22.04, Ubuntu 24.04 and Debian
12 GTK exercises now start the shipped daemon with a generated and pinned
invited-testnet profile and deliberately unavailable loopback finality witnesses.
They verify the exact public-candidate label, unavailable balance and disabled funding action with marker
`DESKTOP_INSTALLED_PUBLIC_PROFILE_FAIL_CLOSED_FUNDING_GATE_PASS`. This is a
fail-closed installed boundary, not a successful funding transaction or P04/P12
acceptance.
The existing real-daemon GTK smoke harness now also passes
`DESKTOP_PUBLIC_FUNDING_HELPER_BOUNDARY_GATE_PASS` and
`DESKTOP_PUBLIC_FUNDING_FINALITY_DISPLAY_GATE_PASS`: malformed/unconfirmed helper
requests reject, and the funding button enables only for a finalized public-account
view. The display check injects a local UI fixture after connecting to the real
private daemon; it does not sign funding. The installed public-profile check above
separately verifies the unavailable-finality boundary.
The operator aggregation commands now call the daemon's authoritative funded
fragment validator with an explicit state height and bounded canonical no-follow
inputs. A new controlled workflow runs fresh reviewer/adjudicator signer processes
through the shipped aggregators and transaction builders. It passes accepted and
rejected review, challenged rejection adjudication, journal reopen, provider
equivocation/refund and malformed/minority/mixed-verdict rejection. Command:
`./scripts/test-controlled-decisions.sh`; marker:
`CONTROLLED_MULTIPROCESS_ACCEPT_REJECT_ADJUDICATION_RESTART_EQUIVOCATION_PASS`.
This is local cryptographic/application evidence and performs no ML inference,
consensus-finality proof or independent-operator work. The separate installed
runtime and daemon checks remain complementary; no P02/P12 or external gate is
accepted by this run.
The complete local `scripts/check.sh` baseline then passed locked workspace build
and tests, formatting, strict all-target Clippy, the controlled decision workflow,
version commands, identity, TCP/QUIC discovery, storage, runtime-configuration and
management gates. `scripts/release-check.py`, Python compilation, shell syntax and
diff hygiene also pass. Release signing/verification mechanics passed with a fresh
disposable primary key plus signing subkey and exact primary-fingerprint pinning;
that key was deleted and is not production custody or P16 evidence.
A pre-freeze `0.2.0~public1` desktop/operator package was built with the pinned
Rust 1.85.1 musl container after regenerating lock-bound third-party notices. Its
checksum, build metadata, normalized permissions, desktop Python and exact
packaged/release binary hashes passed. The controlled decision workflow also
passed using the operator binaries extracted from that exact package, with marker
`PACKAGED_PUBLIC_OPERATOR_CONTROLLED_WORKFLOW_PASS`. That package was deliberately
recorded as dirty and unsigned and was superseded by the clean freeze below.
The provisioned `dainet-vm-test:bookworm` runner supplies the required QEMU and
cloud-image tools. The exact rebuilt package passed clean KVM lifecycles on Ubuntu
22.04, Ubuntu 24.04 and Debian 12: corrupt-package rejection, fresh unprivileged
systemd installation, installed GTK/accessibility, the pinned public-profile
fail-closed funding display, private TCP/QUIC, state and identity-preserving
upgrade, abrupt restart, uninstall preservation and confirmed purge. Retained logs
are `.build/P05-public1-jammy-installer.log`,
`.build/P05-public1-noble-rebuilt-installer.log` and
`.build/P05-public1-bookworm-installer.log`. A separate deep Ubuntu 24.04 run on
the same rebuilt bytes passed installed runtime setup/retry/repair, trained-model
activation/inference/cancellation, real controlled CometBFT finality/partition/
restart scenarios and signed ordered funded reference execution. Its log is
`.build/P02-public1-noble-deep-installed.log`; exported bounded evidence is
`.build/reference-execution-vm-evidence-1790013821033446328`. These are controlled
local KVM checks. They do not establish independent operators, a deployed public
profile, production signing custody or any P07–P18 acceptance.

The locally reviewed source was then frozen at commit
`d988f46b7dcb0d2055d62834edfc38747f18b0af` and pushed without changing remote
`main` as branch `release/public-v1-candidate-d988f46`. The exact-commit build
metadata reports `dirty: false`. Package `0.2.0~public1` has SHA-256
`8a3cef2fd830381ad15d2db094c1ed4a246feb8daeb2c880bd722c9f0fcf4d06`; its
upgrade fixture has SHA-256
`f41a308744e51d8a94b7d844449f110b00cc0c4b9af26523362cfa3b524385ae`.
The extracted-package controlled workflow passed again. Exact-package clean KVM
lifecycles passed on Ubuntu 22.04, Ubuntu 24.04 and Debian 12; retained logs are
`.build/P05-public1-clean-jammy-installer.log`,
`.build/P05-public1-clean-noble-installer.log` and
`.build/P05-public1-clean-bookworm-installer.log`. The deep Ubuntu 24.04 run also
passed again; its log is `.build/P02-public1-clean-noble-deep-installed.log` and
its bounded exported evidence is
`.build/reference-execution-vm-evidence-1790016530108498293`. That evidence
explicitly records `public_network_evidence: false` and
`independent_operator_evidence: false`. `dist/public1-release-candidate.json`
binds the source archive, package, checksum, SBOM and build-metadata hashes;
`dist/public1-deployment-inputs.required.json` records the externally controlled
profile/genesis, infrastructure, custody and operator inputs still absent. A
one-day VM-only signing secret was deleted after these installer runs. No
production signature, deployable profile, application genesis, public
infrastructure or independent acceptance is claimed.
Earlier, at source commit `ca7fbe0`, locked workspace build/tests, strict all-target
Clippy and `scripts/check.sh` pass locally with Rust 1.85.1. The first clean build
attempt was interrupted by a full host filesystem and one crates.io timeout;
regenerable local build artifacts were cleared, the locked dependency fetch was
retried unchanged, and every check then passed. This is local source evidence,
not CI, Internet-testnet or external acceptance evidence.

`dainet-profile-generate` now validates through the same `NetworkProfile` code as
daemon startup and atomically emits deterministic `network-profile.json` plus its
BLAKE3 fingerprint file. The packaged operator-tools option includes it. The
checked-in example intentionally uses `.invalid` endpoints and placeholder peer
IDs; it is not a deployable or trusted profile.

The profile now also pins the chain ID derived from application genesis,
checkpoint height, trust period and maximum header age. This closes the
configuration ambiguity that otherwise forced a daemon finality client to learn
trust parameters from a query source. Daemon retrieval, proof orchestration and
the funded lifecycle are now source-integrated; deployment against independently
operated sources remains an external gate.

- [x] P01 — Contract and repository/environment inspection.
- [ ] P02 — Owner selected open contribution with community-approved validators on 2026-09-13; this membership choice is resolved. [Trust/settlement interfaces and assumptions](public/TRUST_AND_SETTLEMENT_DESIGN.md), [draft executable governance rules](public/GOVERNANCE_APPLICATION.md) and [useful-service credit policy](public/CREDIT_POLICY.md) are documented. Governance, finality, funded provider/review/adjudication and dispute lifecycle are source-integrated and pass controlled checks; launch/sponsor parameters, independent operation and acceptance evidence remain incomplete.
- [ ] P03 — Stable local management API.
- [ ] P04 — Native Linux desktop application.
- [ ] P05 — Unified tested Linux installer.
- [ ] P06 — Useful trained-model catalog and hardware verification.
- [ ] P07 — Public Internet/NAT/relay networking.
- [ ] P08 — Public ingress and execution hardening.
- [ ] P09 — Permissionless participation and Sybil resistance.
- [ ] P10 — Public model admission/catalog/revocation.
- [ ] P11 — Public persistence and churn repair.
- [ ] P12 — Verified rewards, final settlement and disputes.
- [ ] P13 — Reputation and governance.
- [ ] P14 — Independently operated invited Internet testnet.
- [ ] P15 — Permissionless testnet and sustained observation.
- [ ] P16 — Independent security review and production release controls.
- [ ] P17 — Actual public deployment.
- [ ] P18 — End-user public-network acceptance.

The earlier scoped repository-controlled reference workflow is integrated: daemon-owned
provider execution and finality-gated evidence publication, automatic funded
review/adjudication orchestration, authoritative multi-process accept/reject/
challenge aggregation and proof-bound desktop funding confirmation are implemented.
The exact candidate tools, installed fail-closed public desktop boundary and the
separate installed trained/funded reference path have controlled local evidence.
The next release step is a clean reviewed commit and frozen invited-testnet package,
profile and genesis for P14. A successful installed transaction through the new
daemon-owned public path must use that controlled profile/finality environment and
must not be inferred from the fail-closed UI test or the earlier installed reference
fixture. Independent Internet operators, public infrastructure, security review,
observation, production signing custody, deployment and fresh-user acceptance
remain external P07–P18 work and cannot be manufactured from this checkout.
The 2026-10-09 code audit above supersedes any interpretation of this paragraph
as complete Public V1 source: ordinary public requests, retention, governed work
assignment/catalog transitions and complete desktop launch flows remain unfinished.
The reviewed GPU
resource/runtime profile remains a separate P06 source track; public launch may
continue to use the supported CPU reference workload. Production launch parameters,
sponsor/newcomer policy activation and external multi-operator validation remain
unfinished.
Controlled tests do not accept public gates.

Owner clarification on 2026-09-22 requires a peer-operated production topology
with no mandatory project server or central service. P045 records the boundary:
bootstrap, relay, validator and finality-query functions are independent peer
roles, while monitoring is operator-local. A public network still needs actual
reachable peer identities/addresses and a live independent validator quorum;
none were invented from the development checkout.

External dependencies: a real independently operated peer set and verified profile,
including at least three bootstrap peers, two relay peers, independent
validators/contributors across residential networks, independent reviewers, and
the P15 30-day/20-host/three-region observation. These peers need not use a
project server or cloud provider. Actual local NVIDIA GTX 1650 Ti hardware (4 GiB,
driver 595.84) is now detected, so isolated GPU validation is locally actionable;
the broader supported hardware matrix remains external. No deployed public peer
endpoints or operator-independence evidence exists in this checkout. Parallel
agents hit a service usage limit after leaving their source changes; root
integration continues.

Desktop15 is bundled with its development signature, notices and evidence at
`dist/dainet-linux-amd64-0.2.0-desktop15-candidate.tar.gz`, SHA-256
`6909bb3deac73f00d65ea9faa5cb4826e753617ddd9726511b7344b7bd27479d`.
Package source is e3c2f9eea2d9d99abf7cabe110273d08e80fc83a; bundled documentation
is from abd9dff. Desktop14 was rehashed unchanged. This checkpoint remains a
private candidate and does not enable public credit settlement or joining.

## Focused production work: offline installation and atomic funding

The authorized host install upgraded the private node to Desktop19 and opened the
GUI. Configuration/data were preserved and the service runs as `dainet`. This
operator-requested installation is distinct from development experiments.

The newly corrected installer passes fresh install, **offline upgrade**, GTK,
state preservation and uninstall/purge in all three baseline Linux VMs using the
unchanged Desktop19 packages. Evidence: [P05 offline upgrade regression](public/evidence/P05-offline-upgrade-regression.log).
Old bundles remain unchanged; the fix is in installer source for the next release.

[Atomic reference funding](public/REFERENCE_FUNDING_IMPLEMENTATION.md) now has a
canonical signed authorization and an isolated finite reservation implementation.
Eight focused tests plus eighteen existing settlement tests and Clippy pass.
This is not integrated public finality, paid verification or a production balance;
P02/P12 remain open. Next dependencies are governed assignment authentication,
durable application integration, role lifecycle and adjudicated earned payments.


## Ordered reference role controls integrated

Reservation rules v2 and governed reference application v3 now order signed provider
starts, result commitments, reviewer starts and payer cancellation. Result publication
requires the matching provider start nonce; reviewers wait for a committed result.
A conflicting provider result is retained separately and blocks new reviewer starts.
Cancellation stops new starts, preserving a started provider's original result deadline.
No control mints credits or pays a claim; unsettled funds still refund at final expiry.

Ordinary policy retirement blocks new funding, while existing funded controls drain
under their original deadlines. A mixed retirement-block test checks routing/results,
replay, cancellation and restart persistence. Old application versions retain their
rules, and old proof clients reject v3's explicit rules-2 commitment.

Affected settlement, application, finality and adapter tests pass. Initial Clippy
reported a range-pattern style issue; the correction passes affected Clippy.
[Evidence](public/evidence/P02-reference-controls-check.log). These are controlled tests;
new-rules live-header client support, runtime grants, paid verified decisions and
disputes remain next. No installed application state or public gate changed.

## Live-header durable reference verification passed

The reference-v2 four-engine scenario now verifies same-height account/reservation/
policy/assignment proofs through the durable client using actual signed headers
from two local node sources. State 34 is authenticated by header 35; stale-time use
rejects and restart reproduces the snapshot. Quorum recovery, replay/overspend
rejection and full deadline refund also pass. [Evidence](public/evidence/P02-reference-live-client.log).

This closes the controlled live-header integration check. It does not establish
independent witnesses, runtime execution authorization, earned payments/disputes
or public readiness. Next: explicit ordered role starts and actual runtime grants,
then funded verified decisions/payment/dispute transitions. External gates remain
unchanged; installed node state was not modified.

## Durable reference client integration verified with synthetic headers

The client now authenticates payer/reservation/assignment/policy proofs against
its verified header, checks freshness and exact object relationships, and preserves
a transactional clock floor. Stale readers, old proofs, foreign context and clock
rollback reject. Seventeen finality tests and Clippy pass.
[Evidence](public/evidence/P02-reference-durable-client-check.log).

This is a read-only observation, not an execution/spending grant. The new test uses
signed synthetic headers plus actual application/SQLite state. Live reference-v2
client verification, ordered role starts, verified earned payments/disputes and
public integration remain incomplete; no acceptance gate is marked complete.

## Reference inclusion-proof boundary implemented

Reference application v2 now commits a bounded account/reservation/policy/assignment
proof index; v1 retains its prior roots. The adapter exposes current committed
proofs through separate reference query paths. Typed verifiers reject wrong scope,
legacy formats, corrupted paths and oversized objects. Existing application,
settlement and adapter checks pass with the added proof scenarios, as does Clippy.

[Proof implementation and evidence](public/GOVERNED_REFERENCE_APPLICATION.md).
Expected roots in these checks are controlled application roots. Durable light-client
integration and actual reference-v2 header verification remain next; no work grant,
earned payment or public acceptance is claimed. Installed operation is unchanged.

## Live governed-reference consensus scenario verified

Four actual pinned CometBFT validators and their separate application processes
pass policy approval, two-validator quorum loss/recovery, finite reservation
replication, replay/overspend rejection, application/validator restart and ordered
refund. Recorded payer balance is 20 → 2 available with 18 reserved → 20 refunded.
[Result and source hashes](public/evidence/P02-reference-live-engine-result.json).

This is a direct controlled developer-container run, added to the workflow for
future runs. No independent operators, Internet partition, model execution, earned
payments or reference client-finality proofs are demonstrated. Disposable keys and
journals were removed. Next: authenticated reference commitments/proofs and durable
client admission, then role execution and verified claim/dispute settlement.

## Reference consensus adapter boundary implemented

The explicit `--reference` ABCI backend now checks its own genesis mode, evaluates
governed reservations and persists only committed state. A new integration check
verifies policy activation, restart replay and rejection of legacy proof queries.
All five adapter tests and Clippy pass. Evidence: [reference ABCI checks](public/evidence/P02-reference-abci-check.log).

This is direct adapter/SQLite evidence, not a live-engine or public-network run.
Reference-specific client proofs, live consensus validation, runtime starts and
verified earned payments remain unfinished. Installed host operation is unchanged.

## Governed policy admission integrated experimentally

Governance v2 now approves/retires exact work-policy commitments through quorum
and delayed activation. A separate reference application admits reservations only
under the active approved assignment, rejects retirement-block funding and preserves
prior refund terms. Its combined state survives journal replay. Legacy combined
versions explicitly reject governance v2; installed private operation is unchanged.

[Implementation and remaining boundaries](public/GOVERNED_REFERENCE_APPLICATION.md).
Fourteen governance tests, eight legacy application tests and four reservation/
journal tests pass, together with lint and affected builds. These are local
application checks, not public consensus or earned-payment evidence. No P02–P18
acceptance checkbox changes.

## Durable reference reservations verified

The separate reservation journal now reuses bounded transactional replay with its
own database identity. Three actual SQLite tests cover restart and single refund,
stale writers, foreign/corrupt state, failed writes and symlinks. Eight existing
application tests and affected consensus/finality/reference builds pass, as does
Clippy. Evidence: [reservation journal checks](public/evidence/P02-reference-reservation-journal.log).

This completes a persistence dependency only. Governed assignments, authenticated
finality proofs, role starts, earned payment/dispute integration and bounded
long-running snapshot/recovery remain open. Installed Desktop19 and private
balances are unchanged. No new public acceptance gate is marked complete.

## Maximum-context GPU resource checks verified

The [480-input/32-step envelope](public/evidence/P06-actual-gpu-max-context-envelope.log)
and [actual 2 GiB host-memory cap](public/evidence/P06-actual-gpu-max-context-2g.log)
both pass. The latter records zero swap, four CPUs and 128 processes; generation
was 3.859 seconds, peak Torch allocated/reserved memory 782,732,800/1,308,622,848
bytes and process RSS 1,779,707,904 bytes. The resource experiment deliberately
continues through EOS and is not a normal API-output or second correctness claim.
Probe containers exit and are removed. No installed node state was changed.

[GPU runtime integration](public/GPU_RUNTIME_INTEGRATION.md) is the next boundary.
Existing broker full-device VRAM rules must remain: allocator fractions alone are
not hard native GPU quotas. Actual installed systemd/device/pause/cleanup evidence
requires a disposable supported GPU host; the current container tests do not replace
it. Source implementation and test preparation remain actionable. P06 stays open.

## Actual isolated GPU comparison verified

[The actual GTX 1650 Ti probe](public/evidence/P06-actual-reference-gpu-probe.log)
passes with hash-verified pinned artifacts and the unchanged CUDA dependency lock.
Both GPU runs match the CPU's eight reference tokens. Maximum absolute logit
difference is `6.103515625e-05`, below the predeclared `0.001` tolerance. Generation
was 1.084 seconds on CPU and 0.803/0.548 seconds on GPU; setup, artifact verification
and transfer are reported separately. Peak PyTorch allocation was 596,947,456 bytes
and reservation 618,659,840 bytes. These omit native/driver allocations and are not
production VRAM isolation evidence or a general speed guarantee.

[Cached preparation and offline installation](public/evidence/P06-gpu-probe-prepare.log)
pass after the preserved initial network timeout. Source at execution: 840031e;
individual source/lock hashes and image ID are in the result. The [image build](public/evidence/P06-gpu-probe-image.log)
and four download logs are retained. The probe ran unprivileged with no network,
read-only mounts, four CPUs, 4 GiB RAM and a 180-second deadline; it mounted no node
identity/configuration/credits. No public work rewards or installed GPU runtime
support were enabled. P06 remains open pending supported runtime/resource integration,
worst-case bounds, supported hardware coverage and public catalog/admission evidence.

## Next funded-verification policy proposal

[The proposed next experimental policy](public/REFERENCE_VERIFICATION_POLICY_VNEXT.md)
defines finite parent budgets, independently assigned review/adjudication roles,
accept/reject fee boundaries, deadlines, cancellation and committee snapshots.
It distinguishes a verified useful decision from proof of fresh physical cycles.
Emergency epoch compromise still needs a concrete transition and independent
review. This is a design proposal, not a new genesis, implemented payment path or
accepted public economics gate.

## Latest verified private bundle

`dist/dainet-linux-amd64-0.2.0-desktop19-candidate.tar.gz` is bundled with the
verified development signature, package metadata, notices and evidence. SHA-256:
`824f82570f9077563ed0666e695fed60ff881cd9588729616dffbb3580b38f5f`.
Package source: `086e721c609dc937d6657547c19332b4177f7dd1` (clean); documentation
snapshot: `cf51b3c`. Desktop15 and Desktop14 archives rehash unchanged. This package
remains a private candidate, with no enabled public profile, GPU adapter or final
public credit service. P02–P18 remain open.

## Desktop19 installed runtime verified; GPU probe preparation

Desktop19's [complete installed reference workflow](public/evidence/P02-desktop19-signed-installed-act.log)
passes with the new inference UI. It records actual model activation at 9.178
seconds in this VM, signed provider start, CPU execution/rerun, bounded refund and
restart. [Guest evidence](public/evidence/P02-desktop19-signed-installed/guest-result.json)
confirms private state preservation and no work rewards. The [three baseline installer/GTK suites](public/evidence/P05-desktop19-installer-vms-act.log)
also pass, including installed inference accessible naming and focus traversal.

An [isolated actual GPU comparison probe](public/GPU_REFERENCE_PROBE.md) is prepared.
Its source compiles and credential scanning passes. The initial pip 24 attempt failed during the PyTorch download; the
[failure log](public/evidence/P06-gpu-probe-initial-download-timeout.log) is retained.
`scripts/prepare-gpu-probe.py` now prepares four independent hash-preserving wheel
groups with pinned pip 25.2, bounded resume attempts and persistent cache, then
installs the original complete CUDA lock offline. Preparation and actual comparison now pass; logs
`.build/gpu-probe-prepare.log` and `.build/gpu-probe-download-{0,1,2,3}.log`. Image build log: `.build/gpu-probe-image.log`.
The subsequent actual GPU comparison passes, as recorded above. The installed adapter
remains CPU-only; no installed GPU compatibility or production isolation gate is accepted.

## Desktop18 actual installed provider signing verified

The [complete installed workflow](public/evidence/P02-desktop18-signed-installed-act.log)
passes in a disposable Ubuntu 24.04 VM: PrivateTmp import, actual trained-model
activation (5.824 seconds), GUI inference/cancellation, provider signing from
witnessed account state, one-use nonce grant, actual CPU execution plus separate
rerun, ordered refunds and restart verification. [Exported evidence](public/evidence/P02-signed-start-installed/guest-result.json)
confirms installed identity/config/private-credit preservation. No earned work
rewards were issued; validators and rerun share a controlled VM, so operator
independence and public verification are not established. Package source: 1ec440f. The [three baseline installer/GTK suites](public/evidence/P05-desktop18-installer-vms-act.log) also pass.
Desktop19, source 086e721, adds inference accessibility and must pass its own
installed gates. Older packages and failed Desktop17 evidence remain unchanged.

## Inference accessibility source check

The inference page now gives model/mode/budget/token/prompt/response controls
accessible names, associates input labels with widgets and supplies distinct
keyboard mnemonics. Tab leaves the multiline prompt instead of inserting a tab.
The [actual GTK/daemon source check](public/evidence/P04-inference-accessibility-source.log)
passes field naming, focus traversal without job submission, and existing resource
review/restart checks. This is a source change after Desktop18's package build;
Desktop18 does not contain it. Installed verification and human screen-reader
assessment remain pending. Resource test flag: `--inference-accessibility`.

The [GPU container preflight](public/evidence/P06-gpu-container-preflight.log)
observed the GTX 1650 Ti with networking disabled, read-only root filesystem,
capabilities dropped and no-new-privileges. This demonstrates device visibility,
not actual GPU inference, resource isolation or a supported hardware profile.

## Desktop17 installed import regression and correction

Desktop17 passes the [three installer/GTK suites](public/evidence/P05-desktop17-installer-vms-act.log),
but [installed runtime execution fails](public/evidence/P04-desktop17-private-tmp-import-failure.log)
before model inference: passing a CLI `/tmp` source path cannot cross the daemon's
systemd PrivateTmp namespace. It is not a verified runtime candidate.
The CLI now stages one chunk (at most 64 MiB) in private shared node state, removes
it on success/error and leaves daemon isolation intact. Abrupt process termination
can leave a bounded staging file; it is never inventory or a credit receipt.
The [full source/transfer checks](public/evidence/P04-namespace-import-source-act.log) pass.
The corrected candidate must pass the actual installed test, now explicitly checking
PrivateTmp and staging cleanup, plus source/transfer and baseline installer gates.

## Bounded local model import implemented

Owner-only store operation 18 now imports one declared chunk per local request,
streams within existing memory/quota limits and synchronizes/verifies before
publication. Network range limits and per-range durability remain unchanged.
The CLI uses this path; model activation errors identify the failed phase.
[Focused security/storage tests](public/evidence/P04-local-chunk-import-focused.log)
and [full source/transfer checks](public/evidence/P04-local-chunk-import-source-act.log)
pass. The [initial FIFO test hang](public/evidence/P04-local-chunk-import-initial-fifo-hang.log)
was stopped and corrected before the passing run. Existing content IDs and private
credits are preserved. Desktop17 must still pass clean installation and actual
trained-model/client-signing execution; no timeout was increased.

## Desktop16 accessibility dependency verified

Desktop16 built from clean source da08b4b and passes the
[three baseline installer/GTK lifecycle suites](public/evidence/P05-desktop16-installer-vms-act.log),
including an actual unprivileged accessibility-bus address check. The package now
requires at-spi2-core, which minimal installations previously omitted. This is
infrastructure evidence; human accessibility and public onboarding remain open.
Earlier archives remain unchanged. A later candidate will incorporate the local
model-import fix and must pass installed trained-model/signing checks.

## Actual partition after provider signing

The [new controlled start-partition scenario](public/evidence/P02-start-partition-engine.log)
passes with all engines alive. After locally signing, two voting minorities cannot
commit the start or refund its hold; the [cached pre-start proof rejects](public/evidence/P02-start-partition-engine/uncommitted-start-rejection.log)
for the absent committed nonce. Connectivity restoration commits the same signed
request, followed by one-use authorization, bounded refund and restart. The
workflow now includes this seventh scenario. This is controlled loopback evidence,
not residential NAT, independent witnesses or public operation.

## Prepared start signing and durable sequence reservation

The local signer now verifies the pinned combined genesis, provider identity and
current account/hold proofs before signing only its exact prepared start. A funded
offer already creates the zero-balance provider account. Schema v5 preserves the
previous trust and work records and adds immutable signed transaction reservations;
retransmission returns identical bytes and competing local jobs cannot sign the
same provider sequence. No public key-path or signing endpoint is exposed.

[Focused security/migration tests](public/evidence/P02-start-signing-focused.log),
[build/lint](public/evidence/P02-start-signing-build.log) and the
[actual-engine signing scenario](public/evidence/P02-start-signing-engine.log)
pass. [Captured public fixtures](public/evidence/P02-start-signing-engine/result.json)
record client-side signing, exact committed nonce, one-use grant, bounded refund
and restart. [Full source checks](public/evidence/P02-start-signing-source-act.log) pass; [all six actual-engine scenarios](public/evidence/P02-start-signing-finality-act.log)
pass. The installed signing workflow failed before reaching signing: its
[model activation timed out](public/evidence/P02-signed-installed-initial-activation-timeout.log).
Do not count that run as installed signing evidence. A bounded local chunk import
and phase-specific activation errors are being implemented before rerunning. Funded verification, public transport and recovery remain
required; reservations are not indefinitely scalable and keys/journals must not
be cloned. This does not complete P02/P12.

## Durable local nonce and ordered execution grant

The provider now durably prepares an OS-random nonce against an authenticated
unused v4 hold. Confirmation requires the exact committed start, a witnessed
successor and the same journal, then records the execution tombstone before
consuming its in-memory ticket. Failed proof checks remain retryable; successful
execution authorization cannot be replayed or automatically recovered after a
crash. Additive client schema v4 retains existing history and introduces bounded,
immutable preparation records without prompts or keys.

[Focused security/migration tests](public/evidence/P02-local-start-focused.log),
[full source checks](public/evidence/P02-local-start-source-act.log) and the
[retained v3 execution fixture](public/evidence/P02-local-start-legacy-fixture.log)
pass locally. The first test's outdated schema-version expectation is retained
[in the failure log](public/evidence/P02-local-start-initial-version-fixture-failure.log).
The [expanded five-scenario actual-engine workflow](public/evidence/P02-local-start-finality-act.log)
and [two-phase client evidence](public/evidence/P02-local-start-engine/result.json)
pass. The [installed Ubuntu 24.04 ordered execution workflow](public/evidence/P02-ordered-execution-installed-act.log)
also passes: the actual pinned model executes after exact nonce confirmation and
is rerun separately, then cancellation/refund and consensus restart converge.
[Guest evidence](public/evidence/P02-ordered-execution-installed/guest-result.json)
records preservation of identity/configuration/private credits. This used the
unchanged desktop15 package with source/test authorization tools from 1314127.
The existing accessibility-bus warning is retained; full accessibility acceptance
remains open.
These do not accept P02/P12 or prove independent operators, honest verification,
public signing/transport or earned credit. No installed host state is changed.

## Versioned ordered-start proofs verified locally

Experimental combined genesis v4 now commits an explicit ordered-start rules
marker and settlement v2 state. V1–v3 retain their previous encoding and reject
settlement v2. A proof verifies the exact provider nonce, line and deadline and
rejects tampering, used/expired work and rule confusion. Legacy runtime admission
rejects the v4 marker. This is proof inspection, not a v4 runtime grant.

[Twenty-two focused tests, lint and tool builds](public/evidence/P02-start-proof-integration-build.log),
the [full source workflow](public/evidence/P02-start-proof-source-act.log) and
[all four real-engine scenarios](public/evidence/P02-start-proof-finality-act.log)
pass locally. The added engine run commits a provider start, commits cancellation,
verifies the retained nonce against actual witnessed headers, preserves the claim
window, refunds after the bounded deadline and checks recovery. Its
[recorded funded proof](public/evidence/P02-start-proof-engine/funded-work.json)
is controlled test evidence. An [older captured v3 fixture](public/evidence/P02-start-proof-prior-fixture-compatibility.log)
still verifies. No model was executed or rewarded by this v4 engine test; the
separate desktop15 installed execution evidence above/below remains v3.

Next: generate and durably record the provider's nonce before transaction submission,
then consume a verified matching start into the existing isolated runtime. Governed
suite/assignment/funding and public profile/claim/dispute services remain unfinished.

## Installed reference execution and standalone ordered starts verified locally

The [reference bridge](public/REFERENCE_EXECUTION.md) now passes a
[clean Ubuntu 24.04 installed run](public/evidence/P02-reference-execution-desktop15-vm-act.log).
An actual consensus-funded hold bound to the installed provider and model authorizes
one isolated CPU job; a second actual model run matches its exact tokens and text.
Ordered cancellation/refund and engine restart then pass. The
[exported guest result](public/evidence/P02-reference-execution-installed/guest-result.json)
confirms identity/configuration/private-credit preservation. No work reward or
independent operator evidence is claimed. The experiment remains outside installed
public ingress. Client journal v3 retains policy, start tombstones and a durable
clock floor; the consumed grant retains execution context and bounded expiry.

The first installed run correctly rejected desktop14's group-writable packaged
code directories. Desktop15 normalizes staged directories to 0755 and passes
[all three installer baselines](public/evidence/P05-desktop15-installer-vms-act.log),
including new code-permission assertions, lifecycle/GTK and preservation checks.
The [archive checks](public/evidence/P05-desktop15-archive-check.log) pass for base
and upgrade packages. Package source is e3c2f9eea2d9d99abf7cabe110273d08e80fc83a.
Existing archives and the installed host remain unchanged. A second desktop14 run
was explicitly interrupted after identifying the common permission defect; its
log is retained. The container Git ownership build failure is also retained and
was resolved using an invocation-scoped safe-directory setting.

The next [ordered-start boundary](public/ORDERED_WORK_START.md) is implemented only
in standalone settlement genesis v2. It requires the payee's exact signed line,
nonce and deadline, preserves a bounded claim window when start precedes cancel,
and rejects start when cancel wins. Existing combined versions 1–3 explicitly
reject these new rules. No old history is migrated. The
[39 focused tests and lint](public/evidence/P02-ordered-start-focused.log),
[full source workflow](public/evidence/P02-ordered-start-source-act.log),
[three legacy real-engine scenarios](public/evidence/P02-ordered-start-finality-act.log)
and [previously recorded funded fixture](public/evidence/P02-ordered-start-prior-fixture-compatibility.log)
pass. An initial unit fixture incorrectly expected a refund in the cancellation
block; it now checks the existing pre-transaction advancement on the next block.
The initial failed log is retained. These are local workflows, not hosted CI or
public-network acceptance.

Next: a separately versioned combined application with authenticated start-nonce
proofs and durable client/runtime binding; governed suite/validator assignment,
funded verification, claim/dispute services and production observation remain open.
Only P01 is accepted. No installed public service or final earnings are enabled.

## Fresh paid-work admission verified locally

The [experimental admission boundary](public/PAID_WORK_AUTHORIZATION.md) now combines
fresh witnessed consensus history, authenticated hold inclusion, exact job/quote
checks and a durable business-work start tombstone. It rejects cancelled, expired,
settled, pending, previously rejected, wrongly scoped or unfunded jobs. A fresh
successor timestamped after the local check is required (bounded recency, not
causal ordering across skewed clocks); a cached root alone cannot
authorize a start. Prompt/model/runtime/suite commitments and rational maximum
prices are checked. Starts cannot replay across concurrent clients or restart.
Client trust schema v2 adds tables transactionally and preserves v1 trust history;
no installed node, private balance, model identity or existing package is migrated.

Thirteen [focused verifier tests](public/evidence/P02-work-authorization-units.log)
pass, including authenticated application transitions, altered prompts/proofs,
foreign-network/stale inputs, deadline/used-budget checks and additive migration.
The [expanded engine workflow](public/evidence/P02-work-authorization-finality-act.log)
passes all three scenarios. Both combined-credit runs now capture a live funded
hold, verify actual primary/witness engine headers, admit the exact job and reject
restart replay. Recorded [funded-hold evidence](public/evidence/P02-work-authorization-funded-hold.json)
and [partition-scenario evidence](public/evidence/P02-work-authorization-partition-funded-hold.json)
contain explicit test policies and captured times. They execute no inference or
payment: the subsequent ordered cancellation refunds the hold.

The [full source workflow](public/evidence/P02-work-authorization-source-act.log)
passes build, required tests, lint, private TCP/QUIC discovery, store recovery,
management, credential-pattern and license checks. These workflow definitions ran
locally with act; no independent hosted CI or public-network evidence is claimed.
Two initial source failures are preserved: [partial-file snapshot race](public/evidence/P02-work-authorization-initial-source-act.log)
and [fetch before verified reconnection](public/evidence/P02-work-authorization-reconnect-source-act.log).
The storage fixture now freezes the actual daemon before recording an incomplete
chunk, and requires both named authenticated providers before initial/resumed
fetch. The [focused corrected store run](public/evidence/P02-work-authorization-store-final.log)
and complete source rerun retain byte-exact resume, two-provider contribution and
corrupt-provider rejection. No product deadline or required assertion was weakened.

Remaining: public profile/suite trust, resource/broker handoff, independently
executed reference verification, claim/dispute transport and cancellation fairness.
A local start does not guarantee payment if cancellation commits before its claim.
One-line reference jobs only; capacity, policy rotation, retry and trust-retention
limitations are explicit. P02/P12 and all public release gates remain incomplete.

## Desktop14 installed candidate verification complete

Package `0.2.0~desktop14`, clean package source **5d1ea66**, now passes the complete
required installed verification: Debian 12 in the initial matrix, corrected
Ubuntu 22.04/24.04 lifecycle reruns, and the
[Ubuntu 24.04 trained-runtime rerun](public/evidence/P05-resources-runtime-rerun-act.log).
Checks cover unprivileged service/identity/config preservation, installed resource
controls, authorization, upgrades, uninstall/purge, runtime setup, actual streamed
trained-model inference, cancellation with zero charge and failure/restart recovery.
The initial matrix failures are retained; no product timeout or assertion was
weakened. The guest's missing AT-SPI accessibility bus remains a limitation of
this automated fixture; human assistive-technology/panel/password-dialog acceptance
is still required. P04/P05 public-production gates remain open.

Candidate archive: `dist/dainet-linux-amd64-0.2.0-desktop14-candidate.tar.gz`.
Archive SHA-256: `46859e7e630567f286e525aaa61f7b92ce3547e608a9b0bd8fc7d4d2b68db2d8`.
The previous desktop12 archive was rechecked unchanged.
The installed package provides the private-node desktop/resource increment.
Experimental public consensus, verification and proof code is available in the
repository and is not enabled or shipped as public service authority by this
package. The original host installation, keys, data and prior release bundles
remain unchanged. The package uses a disposable development signature, not a
production release key. Bundled third-party notices match the signed package's
notice bytes (SHA-256 `a168eb9fcfef83dc3493d34fd8210c42aff98cc6acb222f970b91bd92f2cf880`).

## Account and hold proof integration verified locally

Combined genesis version 3 adds a committed typed Merkle index while retaining
version 1/2 roots. Focused inclusion tests pass for account/hold separation,
tampering and scope. Committed-only ABCI queries and real engine proof consumption
passed the [source workflow](public/evidence/P02-inclusion-source-act.log) and
[expanded real-engine workflow](public/evidence/P02-inclusion-finality-act.log).
Both combined-credit scenarios retrieved real account/hold proofs through ABCI,
checked them against signed H+1 roots and retained durable client trust across
restart. [Focused test/lint evidence](public/evidence/P02-inclusion-units.log),
[initial manifest wiring error](public/evidence/P02-inclusion-initial-manifest-error.log)
and [signed headers with queried proofs](public/evidence/P02-inclusion-signed-headers.json)
are retained. See [proof format and limits](public/APPLICATION_PROOFS.md).
No RPC response supplies its own trusted root, and proof presence alone does not
authorize a paid worker. The increment is verified locally; public paid-work integration remains incomplete.

## Actual controlled communication partition verified

The [expanded consensus workflow](public/evidence/P02-partition-finality-act.log)
passed its retained governance-only and combined-credit scenarios plus actual
2/2 P2P communication isolation. All five engines remained running; two validators
on each side could not authorize opposite-side competing holds. After healing,
exactly one hold committed, replay remained rejected, ordered refund converged,
and governed rotation, signed roots and durable two-source client restart passed.
[Local scenario](public/evidence/P02-partition-local.log) and
[signed headers](public/evidence/P02-partition-signed-headers.json) are retained.
These are controlled loopback processes, not independently operated Internet
peers. P07, P14, P15 and P17 require real external-network evidence.

## Durable client verification checkpoint verified locally

A separate owner-only journal now persists the externally pinned checkpoint and
verified adjacent headers, checks freshness across restart, rejects stale writers,
and durably halts on two valid conflicting histories. Ten focused verifier tests
pass, including real-signature conflict and restart cases. The real-engine harness
now fetches witness headers from a second controlled process. The [real-engine workflow](public/evidence/P02-durable-finality-act.log) and
[full source workflow](public/evidence/P02-durable-source-act.log) passed. Both
retained governance-only and combined-credit runs verified headers from two
controlled processes and reopened the durable verifier from the original pin.
[Focused evidence](public/evidence/P02-durable-units.log) and
[signed primary/witness headers](public/evidence/P02-durable-signed-headers.json)
are retained. [Boundary and remaining work](public/DURABLE_CLIENT_TRUST.md):
network witness independence, scalable retention/recovery, account/hold inclusion
proofs and paid-worker binding remain incomplete. No public gate is accepted.

## Verifier rotation checkpoint verified locally

Combined genesis version 2 follows committed governance membership/epoch for
work claims and disputes, retains version 1 static behavior, rejects conflicted
payer/payee signatures and preserves rejected-work tombstones across rotation.
Fourteen settlement, five combined-application and three ABCI focused tests pass.
The first replacement test incorrectly included the removed member's vote; the
existing governance rule rejected it. The corrected test requires the remaining
three members' quorum; no governance exclusion was weakened. The [full source workflow](public/evidence/P02-authority-source-act.log) and
[real engine workflow](public/evidence/P02-authority-finality-act.log) passed via
local execution of their exact definitions. Actual five-process version 2
committee activation changed work authority, verified combined roots and recovered
after engine/application restart. [Focused units](public/evidence/P02-authority-units.log)
and the [initial test-fixture error](public/evidence/P02-authority-test-initial-failure.log)
are retained, alongside [real signed headers](public/evidence/P02-authority-signed-headers.json).
No actual verifier service or public paid-worker authorization is enabled.

Desktop14 initial installer evidence is retained in
[the complete initial matrix log](public/evidence/P05-resources-initial-installer-act.log).
Debian 12 passed its installed GUI, resource, authorization, lifecycle and purge
checks. Ubuntu 22.04 passed [its full rerun](public/evidence/P05-resources-jammy-rerun-act.log); Ubuntu 24.04 also passed [its full rerun](public/evidence/P05-resources-noble-rerun-act.log). The trained-runtime job also passed [its rerun](public/evidence/P05-resources-runtime-rerun-act.log)
with the documented provisioning bounds. A Debian pass is not a full matrix pass.

## Atomic application integration in progress

`crates/public-application` adds one durable combined root and a separate journal
for governance and finite credit state. Four focused tests passed for competing
spends, genesis-wide signature scope, whole-state halt on unsupported upgrade and
replay/stale writers. The combined ABCI adapter and actual local five-engine test
also passed unavailable-quorum spending denial, one surviving competing hold,
replay rejection, ordered refund, governed admission and signed combined-root
verification. The initial replay harness failure (HTTP duplicate-cache rejection)
is retained; accepting that exact error corrected the harness without weakening
balance assertions. The [required source workflow](public/evidence/P02-combined-source-act.log) and
[real-engine workflow](public/evidence/P02-combined-finality-act.log) passed via
local execution of their exact definitions, including retained governance-only
compatibility and the combined-credit scenario. [Unit evidence](public/evidence/P02-combined-units.log),
[initial harness failure](public/evidence/P02-combined-engine-initial-failure.log)
and [real combined signed headers](public/evidence/P02-combined-signed-headers.json)
are retained. See [atomic application semantics](public/ATOMIC_APPLICATION.md).
Work certificates still authenticate committee statements; actual verifier service,
governed suite admission and paid-worker/state-proof integration remain incomplete. Version 2 verifier rotation is implemented with focused tests; source and real-engine workflow evidence now pass.

## Persistent goal integration — prior verified checkpoint

The active goal covers P01–P18, with milestone reports and candidate packages as
checkpoints. Current source adds separate draft settlement, ABCI governance and
adjacent-header verification crates. Twelve deterministic settlement tests, eight
signed-fixture verifier tests, three adapter tests and resource policy/inventory
tests passed locally. The actual five-process CometBFT 0.38.25 run passed minority
halt/recovery, governed admission, H+2 validator activation, H+1 application roots,
app/engine restart and real signed-header verification with tamper rejection.
See [the adapter boundary](public/CONSENSUS_ADAPTER.md),
[backend review](public/FINALITY_BACKEND_REVIEW.md), and
[settlement application](public/SETTLEMENT_APPLICATION.md).

The desktop adds UTC schedules, minimum free disk and output limits, preserves
untouched exact byte values, and inspects real bounded NVIDIA device inventory.
Per-device allocation remains unavailable until enforceable runtime limits and
model support are integrated. Source **b66f104** passed the
[required source workflow](public/evidence/P02-public-foundations-source-act.log)
and [real-engine workflow](public/evidence/P02-finality-act.log) via local execution
of the exact workflow files. [Focused units](public/evidence/P02-public-foundations-units.log)
and [live resource GTK](public/evidence/P04-resources-local.log) also passed.
The [engine build metadata](public/evidence/P02-engine-build.json) and
[actual signed header fixture](public/evidence/P02-real-engine-signed-headers.json)
are retained. A subsequent filename-only fix preserves the full engine version in
build metadata/license sidecar filenames. Installed package verification remains
next; no public milestone or production package is accepted from these checks.


## Tray desktop increment — installed verification passed

Source **0802d1c** provides indicator Open, Pause/Resume and Quit, reviewed close
behavior, stale-state disabling and foreground authorization through the existing
helper. The [local GTK/live-node check](public/evidence/P04-tray-local.log) passed
actual tray menu pause/resume, stale rejection, current-session watcher hide/reopen
and existing model/resource/credit/peer/close regressions. The
[source workflow](public/evidence/P04-tray-source-act.log) passed the complete
required build/test/lint and private integration checks, including the new
governance tests. Package **0.2.0~desktop12**, clean source **0802d1c**, passed the
[actual installer/runtime workflow](public/evidence/P05-tray-installer-act.log).
Ubuntu 22.04/24.04 and Debian 12 verify installed indicator loading, authenticated
tray pause/resume/stale handling, private peer/job operations, fresh install,
permissions, upgrade/crash preservation, uninstall and explicit purge. Ubuntu
24.04 additionally passed isolated runtime setup/recovery, real trained-model GUI
activation/streaming, Activity cancellation with zero charge and subsequent
inference, and runtime limits/failure/restart checks. Authorization uses the
documented scoped VM policy, not a human password-dialog review.

The new bundle is `dist/dainet-linux-amd64-0.2.0-desktop12-candidate.tar.gz`, signed
at the package level with the disposable development key. Older archives are
preserved; desktop11 and desktop6 checksums were rechecked unchanged. Human panel,
watcher-loss and authorization/accessibility coverage remain distinct desktop
requirements. No public gate is accepted and the installed host remains unchanged.

## Draft governance application — source verification passed

Source **f24fac8**, `crates/governance`, implements canonical signed membership/upgrade proposals,
candidate consent, committee-bound sequences, distinct immutable voting,
strict greater-than-two-thirds quorum, review and delayed activation, outgoing
member vote exclusion, epoch invalidation and unsupported-upgrade halt. A
separate bounded SQLite journal replays ordered inputs, rejects stale writers and
checks deterministic roots without migrating the private journal. Eleven focused
security/recovery tests and strict lint passed locally. The
[actual required source workflow](public/evidence/P02-governance-source-act.log)
also passed workspace build/tests/format/lint, identity/diagnostics, TCP and QUIC
bootstrap-loss discovery/reconciliation, storage, resource/config/management,
tracked-source credential hygiene and license checks. No installer/runtime
rerun was needed because this crate is not linked into the daemon or desktop.

This is an executable P02 design, not deployed governance or consensus. The
caller supplies order; the library does not establish finality, independently
review operators, authorize a spend or grant a public role. No new package or
public milestone is accepted. The installed daemon, existing user data and
desktop11/older bundles remain unchanged. The full boundary and command are in
[GOVERNANCE_APPLICATION.md](public/GOVERNANCE_APPLICATION.md).

## Activity and peer controls — installed verification

Source aa32e02 adds reviewed job cancellation, authenticated job-status lookup,
selectable peer ban/unban, persistent-ban display, stale-state rejection and
disabled mutation controls after refresh failure. The
[real two-daemon GTK check](public/evidence/P04-operations-local.log) passed ban
cancellation, disconnect, restart persistence, stale review, unban/reconnection
and terminal failed-job inspection. The first harness attempt collided with its
parent's application ID; the child now uses GApplication NON_UNIQUE without
changing the shipped app's single-instance behavior.

The first installed trained-model test found an actual recovery race: cancellation
completed before broker cleanup released capacity, so an immediate next inference
returned `runtime_busy`. The [failed attempt](public/evidence/P04-operations-initial-runtime-act.log)
is retained. Source dc76105 adds a three-second, single-waiter admission handoff,
retaining the exclusive worker permit throughout cleanup. No resource limit or
credit rule is relaxed.

Package **0.2.0~desktop11**, clean source **dc76105**, passed the
[actual installer/runtime workflow](public/evidence/P05-operations-installer-act.log)
with package lifecycle and installed GUI operations against real private peers
on Ubuntu 22.04/24.04 and Debian 12. The Ubuntu 24.04 runtime guest verifies real
Polkit helper authorization under the scoped VM policy, trained-model
activation/streaming, Activity cancellation with zero charge, immediate subsequent
inference, and broker-crash recovery. Human password-dialog usability and GPU
validation remain separate open gates.

The [source workflow](public/evidence/P04-operations-source-act.log) passed build,
required units, formatting/lint, identity, TCP/QUIC discovery, storage and management
checks. An earlier run passed those functional checks but its source scan rejected
the bind-mounted checkout's ownership; the corrected invocation scopes Git trust
to this checkout only. [That runner failure](public/evidence/P04-operations-source-runner-failure-act.log)
is retained. The first desktop10 VM invocation started before the upgrade fixture
signature existed; its [pre-install failures and Debian pass](public/evidence/P05-operations-initial-installer-act.log)
and [Ubuntu rerun](public/evidence/P05-operations-desktop10-installer-retry-act.log)
are retained. Desktop11 artifacts were fully built and signature-verified before
launching its passing workflow.

The [four-host desktop11 regression](public/evidence/P07-operations-private-network-act.log)
passed actual remote and split-model inference (reference pipeline: 65.11 seconds),
hybrid execution, bounded provider/stage failure without double charging, admission
and revocation, funded private contributions, receipt projection/reconciliation,
reputation, autonomous replica repair/custody and deliberate conflicting receipts
retained as disputes. These four controlled VMs are not independent Internet
operators and do not satisfy P14/P15.

The installable bundle is
`dist/dainet-linux-amd64-0.2.0-desktop11-candidate.tar.gz`, using the existing
disposable development key. Previous bundles are preserved. No additional public
milestone is accepted. The selected community-governed trust model is recorded,
but no public settlement, rewards or network exposure are enabled by this increment.

Earlier progress entries below are historical; the verification above supersedes
their pending desktop/runtime subchecks without accepting the remaining public gates.

## Trained local-model onboarding in progress

The independent desktop foundation now includes a fixed SmolLM2-135M-Instruct CPU
adapter at publisher revision 12fd25f77366fa6b3b4b768ec3050bf629380bac, a bounded
resumable verified downloader, separate catalog installation authorization and
local-only model activation through atomic configuration updates. The app exposes
download/retry and activation controls. It does not admit this model to a network,
enable GPU/sharded execution, assign credits or alter the existing GPT-2 suite.

The local upstream comparison produced exactly the same eight generated tokens,
including EOS, and the text “The capital of France is Paris.” Security/config
rejection tests and workspace Rust tests passed locally. Installed package,
GUI/onboarding and isolated trained-runtime gates are pending. No new public
milestone or production release is accepted from this implementation alone.

## Confirmed economics and verified credit inspection

The owner confirmed resource-based useful service payments, capped funded first
contributions and separate sponsored introductions. The specification explicitly
rejects watts/uptime/capacity minting and per-new-key faucets. No public issuance,
validator mechanism, migration or public exposure is enabled by that confirmation.

Implemented a bounded authenticated account report and structured desktop credit
inspection. Available/reserved/service receipts/private grants/spending are
separate, full-journal totals exclude conflicting evidence, recent metadata is
account-scoped, and missing public balances/allowances remain null. Community and
automatic requests require a concrete budget/privacy review; cancellation occurs
before submission. Targeted signed-accounting tests pass locally. The [actual source workflow](public/evidence/P03-credit-source-act.log)
passed build, unit/security tests, formatting, lint and real daemon integration.
The [actual GTK test](public/evidence/P04-credit-desktop-local.log) passed missing
account display, stale refresh and cancellation before community/auto submission.
Package source is **025a3f9**, candidate **0.2.0~desktop5**. The [installer matrix](public/evidence/P05-credit-installer-act.log)
passed all three distributions and the actual runtime job. No additional public
production milestone is accepted yet.

The [first four-host attempt](public/evidence/P12-credit-initial-network-act.log)
failed during clean GTK dependency installation: two guests exceeded the original
180-second daemon-only provisioning budget while the installer matrix ran in
parallel. It did not reach protocol execution. Test harness **3a225cc** gives
desktop dependency installation a bounded 300 seconds and documents running this
setup after the installer matrix. No inference, reservation or failover deadline
changed. The [fresh four-host rerun](public/evidence/P12-credit-network-act.log)
passed: actual useful work earned 16 provisional units, the requester spent 10,
and the new account report showed the correct remaining 6 with no private grant.
Two-peer inference, hybrid execution, bounded provider/stage loss, independent
private-profile admission, reconciliation, replica repair and custody evidence
passed. Deliberately conflicting signed receipts remained auditable and the
management report showed DISPUTED with zero available spending on every node.
These are controlled private Linux guests, not independent Internet operators.

A visual check found that first-connection rendering left Pause and resource
preview insensitive until a second refresh. Programmatic click signals in the
older GUI test did not expose that interaction failure. The desktop now refreshes
button sensitivity after rendering, while preserving locks for chained tasks.
Source GTK regression passes with explicit sensitivity assertions. The
[desktop6 installed GUI/lifecycle matrix](public/evidence/P05-credit-desktop6-installer-act.log)
also passed Ubuntu 22.04, Ubuntu 24.04 and Debian 12, including the first-connection
sensitivity assertion. Runtime, daemon and private accounting code are unchanged
by this desktop-only fix.

Candidate **0.2.0~desktop6**, package source **73d6e9e**, contains that interaction
fix. A [per-file payload comparison](public/evidence/P05-credit-desktop6-payload-comparison.json)
confirms that only `desktop/app.py` differs from desktop5: all 29 other regular
payload files, including daemon, CLI, runtime, installer and helpers, are
byte-identical. Desktop5's actual runtime and four-host evidence therefore covers
those unchanged components; the changed GUI passed its own installed matrix.
No new inference or installer implementation is substituted by this comparison.

Reviewable bundle: `dist/dainet-linux-amd64-0.2.0-desktop6-candidate.tar.gz`.
It contains the package, development signature/key/checksums, notices, build
metadata and complete contracts/status/evidence. It does not supply a verified
public network profile or implement public kickoff issuance or final credits.
No host service, user identity, private balance or model cache was changed.
P02 and P03–P18 remain incomplete for the reasons in this ledger.

## P03/P04 foundation evidence (local, not full acceptance)

Implemented a versioned authenticated management snapshot, live pause/resume, validated resource preview, digest-checked atomic application and explicit restart-pending semantics. The GTK candidate uses real node state and an allowlisted Polkit helper; GUI code never reads keys or journals. A separate `--desktop` package option adds the launcher and authorization policy without changing the accepted POC bundle.

Local checks passed: workspace build and Clippy, API resource-edit validation, MANAGEMENT_AUTHENTICATED_REVISION_PREVIEW_RESTART_GATE_PASS and DESKTOP_REAL_DAEMON_PREVIEW_PAUSE_APPLY_GATE_PASS. The GTK test runs an actual Xvfb window against an actual separate unprivileged daemon. It verifies pause/resume, cancellation without writes and confirmed edits, not mock balances or widget-only tests. The X server was extracted to .build; no host package/service was installed.

P03/P04 remain incomplete: complete model/network onboarding, tray controls and hardware allocation are still required. Public trust design and independent deployment/review dependencies remain unresolved.

The initial 0.2.0~desktop1 installer matrix failed before application startup: clean images lacked indexes for GTK/Polkit dependencies. The verified online installer now refreshes APT metadata; explicit --offline uses installed/cached dependencies without downloads. The rerun passed the package lifecycle on all three baseline distributions ([log](public/evidence/P05-desktop1-installer-act.log)); installed authorization rejection, real streamed CPU inference, worker cancellation on disconnect and preservation of a deliberately stopped service also passed. This is candidate package evidence, not full P05 acceptance: runtime/model onboarding and installed graphical authorization flows remain incomplete. Source CI at 20d73f8 passed (public/evidence/P03-foundation-act.log); local management and GTK evidence is retained in public/evidence.

Concurrent management writers were tested against an actual daemon: exactly one same-revision edit succeeds; unsafe lock permissions reject without changing configuration ([log](public/evidence/P03-concurrent-edits-local.log)). Package source 729faf0 identifies the tested desktop1 candidate. The original POC bundle remains unchanged.

Desktop2 work: model inspection/health/pin/unpin controls and per-node close preferences passed real GTK/daemon checks ([log](public/evidence/P04-models-close-local.log)). Tests use generated storage-only artifacts for pin/GC checks; they do not claim trained-model inference. The helper now enforces subprocess memory/deadline bounds. The next installer matrix adds actual installed, unprivileged GTK launch/pause/close checks on each baseline using Xvfb in disposable VMs. Full graphical system authorization, onboarding, tray/GPU controls and public deployment remain unaccepted.

## Desktop2 verified increment — 2026-09-13

Package source **0d87e02**, version **0.2.0~desktop2**. The [actual installer workflow](public/evidence/P05-desktop2-installer-act.log) passed all four jobs: Ubuntu 22.04, Ubuntu 24.04, Debian 12 lifecycle tests and the Ubuntu 24.04 runtime gate. Each baseline launched the installed GTK app as an ordinary user against a separate actual daemon, then verified pause/resume and pause-on-close. Fresh install, upgrade/state preservation, crash recovery, uninstall and explicit purge passed. The runtime job retained actual streamed CPU inference, installed helper authorization rejection, cancellation of the real worker on disconnect and preservation of a stopped service.

The candidate bundle is `dist/dainet-linux-amd64-0.2.0-desktop2-candidate.tar.gz`, assembled using `scripts/bundle-desktop-candidate.py`. It includes the package, development verification key/signature, checksums, build metadata, SBOM and complete operator/contract/evidence documentation. It does not include a public network profile or a production release trust root. The installed host service and original POC bundle were not changed.

These are accepted **candidate subchecks**, not acceptance of P03–P18. Missing GUI work includes full runtime/model onboarding, positive graphical system authorization, network joining, tray controls and GPU allocation. Useful trained models, public trust/verification/settlement, independent Internet operators, security assessment and the sustained public testnet remain incomplete. The trust interface document is a draft, not an implemented public ledger.

## Desktop3 runtime onboarding in progress

Implemented CPU setup planning, separate installation authorization, background systemd execution, real phase/failure/retry inspection, concurrent-install exclusion, immutable lock snapshots and atomic completion recovery. The Setup page exposes the pinned dependencies and upstream notices. Source GTK regression checks pass; installed setup/retry/activation and package gates are pending. Exact download sizes/byte progress, useful-model onboarding and positive graphical system authorization are still incomplete. No public protocol gate is marked accepted.

The first desktop3 runtime VM passed setup rejection/retry, duplicate-start exclusion, disconnect continuity and incomplete-marker repair, but subsequent real inference failed with an unexpected EOF. The systemd setup mask could create runtime directories unreadable by workers; root-only import verification was insufficient. The candidate now explicitly creates readable runtime files and verifies imports as `dainet-worker` before completion. A new package and full rerun are required; no runtime setup acceptance is claimed from the failed run.

Failed candidate source 0746953 is retained in [the initial installer workflow log](public/evidence/P05-desktop3-initial-installer-act.log). All three installer/GTK lifecycle jobs passed; the runtime job failed after its setup-specific subchecks. Fix source 3389157 is packaged as 0.2.0~desktop4, with its full workflow in progress. [Local GTK regression evidence](public/evidence/P04-desktop3-local.log) is also retained.

## Desktop4 verified runtime-setup increment — 2026-09-13

Package source **3389157**, version **0.2.0~desktop4**. The [final installer/runtime workflow](public/evidence/P05-desktop4-installer-act.log) passed all four jobs. Ubuntu 22.04/24.04 and Debian 12 passed installed unprivileged GTK and package lifecycle checks. The Ubuntu 24.04 runtime job passed separate authorization rejection, stale/unconfirmed/extra-field and GPU-profile rejection, actual competing-install failure/retry, duplicate exclusion, disconnect continuity, incomplete-marker repair, actual worker inference/streaming/isolation, active-broker upgrade and cancellation. Runtime imports now execute as `dainet-worker` before completion. The first failed candidate remains recorded above.

The Setup page and separate installation helper are implemented. Service integration uses actual pinned wheel bytes from an administrator-owned offline fixture index in the VM, with pip hash checking retained. This is not proof of Internet package-index availability, a positive graphical authorization-dialog test, or full P05 completion. Exact download-size/byte progress, useful-model catalog/admission, public joining and GPU/tray flows remain incomplete. P02 and P07–P18 remain unaccepted.

Reviewable artifact: `dist/dainet-linux-amd64-0.2.0-desktop4-candidate.tar.gz`, with its package, development verification files, notices, installation instructions and complete status/evidence documentation. No host service or public network was deployed during this work.


The first trained-candidate source workflow failed TCP discovery after its build,
unit and lint phases; a direct discovery rerun passed. No workflow acceptance is
claimed. ADR 0020 records the missing reconnect retry/address retention fix and
the pre-release correction from tmpfs to bounded disk-backed runtime scratch.
Candidate desktop7 is superseded before installation testing. A fresh source
workflow and desktop8 package gates are required.

The corrected source workflow passed all checks. Desktop8's trained installed
GUI test rejected model import because the CLI switches to the node account and
could not read root-private staging. Earlier installed runtime/setup/upgrade and
GUI checks passed, but trained activation is not accepted. The fix keeps staging
root-owned and grants the node group read/traverse only after every copied hash
verifies. The desktop package also requires the distribution's SVG loader for
GTK checkbox assets, which were missing in the minimal guest. Desktop9 will
rerun the required installed gates. No security boundary is bypassed to make the
test pass.


## Desktop9 installed trained-model verification — 2026-09-13

Core source **28d6537** passed the [corrected source workflow](public/evidence/P06-trained-source-final-act.log), including build, unit/security tests, lint,
TCP/QUIC discovery and bootstrap shutdown, and management integration. The first
source failure is retained in [the initial log](public/evidence/P06-trained-initial-source-act.log).

Package **0.2.0~desktop9**, source **61435df**, passed the [full installer workflow](public/evidence/P05-trained-final-installer-act.log): Ubuntu 22.04/24.04 and
Debian 12 lifecycle/installed GTK, and actual Ubuntu 24.04 runtime setup, upgrade,
worker isolation, cancellation, trained-model activation and inference. The GUI
used real pkexec/Polkit under a scoped disposable-VM policy rule; this is not a
human password-dialog usability assessment. The test rejected unconfirmed/stale
plans, extra caller fields, insufficient owner RAM and corrupt downloaded files.
It then verified local activation, the trained answer, streamed early stopping,
no network admission or credit issuance, and broker-crash scratch cleanup/restart.
The [failed desktop8 import](public/evidence/P05-trained-initial-installer-act.log)
is retained rather than presented as a passing activation.

The [local upstream comparison](public/evidence/P06-trained-reference-local.log)
matched exact token IDs and the publisher's chat formatting. An additional [real
HTTPS test](public/evidence/P06-catalog-https-resume-local.log) interrupted the
weights after 5 MiB, verified that no complete artifact/import was published,
resumed the download, checked all pinned bytes and passed offline re-verification.
The [four-host regression](public/evidence/P07-trained-private-network-act.log)
also passed: useful contribution/earn/spend, streamed community inference, the
existing two-stage pipeline and hybrid mode, bounded provider/stage loss with no
double charge, independent private-profile admission/rejection/revocation, receipt
reconciliation/reputation, replica repair and signed custody evidence, and
fail-closed handling of deliberately conflicting receipts. These are controlled
Linux guests, not independently operated Internet peers. No public-production
milestone is accepted by these candidate checks.

The earlier one-day disposable signing key expired during this work. The new
candidate uses development test key **EDDC51A72A065CB31DA09E4F9CE92CB5F46DFA3B**,
valid for seven days from creation. The previous public test key and original POC
and desktop6 bundles were retained. Neither key is a production release authority.


Reviewable trained-model bundle:
`dist/dainet-linux-amd64-0.2.0-desktop9-candidate.tar.gz`.
It carries the development-signed package, checksums, notices, SBOM/build metadata
and full current contracts/status/evidence. Core binaries remain source 28d6537;
package source 61435df adds the verified read-only handoff and SVG dependency.
Original POC and desktop6 archive checksums remain unchanged; the installed host
service, identity, existing model cache and private balances were not modified.

**Public production is not complete.** The pending question is whether validator
entry is community-approved or must also be automatic/permissionless. Final public
settlement, Sybil resistance, Internet/NAT/relay operation, public admission and
governance still require implementation after the trust design. Independent
operators, public infrastructure, supported GPU evidence, independent security
assessment, and the required 30-day/20-host/3-region testnet are not supplied by
these local/private tests. No public profile, final credit balance or fabricated
public peer deployment is included in the candidate.

### Paid validation service integration after public31 — 2026-11-07

Current source connects version-5 signed quotes and explicit approval to typed
peer dispatch, one-use isolated CPU execution, durable transcript/result
publication, independently executed review/adjudication and requester settlement
history. Matching completed negative verdicts can be paid; no admission vote is
created. Completion recovery uses preserved evidence and never repeats work.
CLI/authenticated desktop bridge and GTK funding, price and separate owner-consent
controls are wired. Catalog entries distinguish validation from inference.

Four focused protocol tests pass, including a maximum-size proposal quote,
cross-service rejection and independent runtime job/timing normalization. The
application/broker test passes exact proposal authority, one-use admission,
missing-admission result rejection, wrong scope/nonce/key rejection and durable
idempotence/conflict prevention. These use explicitly synthetic signed header
and transcript fixtures, not executed ML. The owner consent/pricing check passes
with no implicit sharing/resources/voting authority. Its initial invalid profile
fixture failure is retained. Python source compilation passes. Full baseline,
actual GTK price review, optimized build, new candidate freeze and actual installed
paid validation remain pending at this entry. The VM harness now has an explicit
validation mode which omits prior admission votes and checks that payment leaves
model admission pending. No new public gate is accepted.

Public31 remains the latest frozen candidate and excludes this integration.
Paid pipeline, complete public account totals, private paid-history retention and
the other separately tracked installed/operational gates remain unfinished.
External peer operations, signing, independent review and deployment acceptance
remain pending and do not block subsequent source development.

Paid-validation check update: the real local GTK flow passes price review,
default-Cancel with unchanged configuration, confirmed save/restart and disabling
prices while preserving identity, resource allocation, inference prices and
validation consent. Protocol, signer, permission and GTK logs, including corrected
initial failures, are indexed in
[the source evidence manifest](public/evidence/completion-20261107-validation-service-evidence.json).
The full baseline and optimized build are still running; no installed paid
validation or external acceptance is claimed.

### Frozen public32 candidate — 2026-11-07

The full local `scripts/check.sh` baseline passed (workspace build/tests/strict
lint, controlled decisions, versions and real daemon smoke checks). Offline musl
binaries/examples, package creation and extracted-package operator checks passed.
[Evidence](public/evidence/completion-20261107-public32-verification.json) and
[exact freeze](public/evidence/completion-20261107-public32-freeze.json) identify
`dainet_0.2.0~public32+source20261107_amd64.deb`, SHA-256
`cca8a71f3c29958222bdf20bf19f4bfb998c44f3c3045bca1f5e8e1685438123`.
Source tree `98cee294f22a948d045a731071999bc8da356738e7c068a8c60ab5e7634f6e5d`
contains 1,351 files. This is an unsigned source-review candidate, not installed
or production acceptance. Actual paid model validation remains unrun; peer gates
remain pending. The package includes the service/CLI/GTK validation integration.

ADR 0096 source work now begins on explicit application-v10/profile-v9 committed
lifetime account totals and is excluded from public32. It will keep reservation
rules 8 and legacy roots/journals intact. Source completion remains open for the
paid pipeline, private paid-history retention and separately recorded work.

### Committed lifetime account totals — source integration, 2026-11-07

ADR 0096 now integrates explicit application 10/profile 9/bootstrap schema 8
with existing reservation rules 8. Account proofs carry exact allocation, received,
spent, refunded and reserved totals. Fresh verified management reports and GTK
display use exact decimal strings. Legacy profiles expose no inferred lifetime
values; older application roots remain unchanged. Economically used zero-balance
accounts retain their counters within the existing 4,096-account limit.
[Semantics and limits](public/ACCOUNT_TOTALS.md).

Focused payout/refund, full-budget spending, replay, history retirement, checkpoint,
proof/root/height and counter precision checks pass. The first actual local peer
run reached funding but hit the provider dispatch deadline: the new application
version was missing from the funded-control routing range. Source now includes
version 10 under the existing drain rules. The focused start/replay/result after
policy retirement check passes. Its initial test-helper assertion failure is
retained separately. [Exact local evidence](public/evidence/completion-20261107-account-totals-evidence.json).
The optimized peer/GTK rerun, full baseline and next freeze remain in progress.
Public32 excludes these changes; no installed or external gate is accepted.

### Public33 totals candidate and actual peer/GTK check — 2026-11-07

The corrected optimized four-validator/12-daemon loopback campaign passes real
70,001-byte transfer, exact finalized fee accounting, default-Cancel/unchanged
balance, confirmed GTK payment/result/history and payer restart. It charged 6
(provider 2 plus four reviewer processes at 1 each), refunded 4,
and preserved committed lifetime spending/refunds/reserves. All ten participating
account reports satisfy conservation; absent unused accounts report authenticated
zero totals. This is same-host generated-content/synthetic-registry evidence, not
ML, independent operators or installed/public acceptance. The preceding corrected
binary run also settled but failed a harness assumption of three paid reviewers;
fees now derive from the actual certificate and signed price lines. Failures and
the passing result are retained in the account-totals evidence manifest.

Unsigned `dainet_0.2.0~public33+source20261107_amd64.deb` is frozen with SHA-256
`da4e683dd6a9d7e60a59cf100696abde1fbad2e5c5bbba89ac451fc86363376a`.
Its [freeze](public/evidence/completion-20261107-public33-freeze.json) identifies
1,368 source files, tree
`8074005f8499e953519a12689f81ff3b3134bd2ff021d45584a35ffe0abf8b72`.
Offline static build and extracted-package checks pass. Packaging first required
regeneration of locked dependency notices after the additive serde dependency.
The full corrected baseline is still running. The later fee-audit harness
correction is not in public33's source archive; its successful campaign uses
public33 binary hashes. Paid pipeline, private financial-history retention and
separately recorded installed/operational gates remain open.

Public33 verification update: the complete corrected `scripts/check.sh` baseline
passes, including all workspace tests, strict lint, controlled decisions, versions,
identity, TCP/QUIC discovery, store, runtime configuration and authenticated
management smoke checks. [Verification manifest](public/evidence/completion-20261107-public33-verification.json).
ADR 0097 now begins a separate read-only paid-pipeline scope/transcript kernel
after this freeze; it is not included in public33 and enables no public worker.
External peer operations, signing, independent assessment and launch acceptance
remain pending and do not block further source development.

### Paid pipeline typed scope/transcript/quote kernel — after public33

ADR 0097 source now binds a finite parent (exact profile, genesis, assignment,
model, adapter, prompt, nonce, two distinct providers, token cap, expiry and debit
ceilings) and each stage's prefix, activation and predecessor commitment. Local
hybrid stage one cannot be paid. Route participants cannot review or adjudicate
their parent's work. Canonical transcripts require exactly one bounded stage
output and completion, reject nonfinite/malformed activation and wrong token
ranges, and normalize local job IDs/timing for independent recomputation.

Purpose-7 broker envelopes and evidence version 6 are structural parsers only.
Version-6 signed quote specifications bind the exact parent/stage and one unit;
their size limit is 20 KiB, while old versions retain 2 KiB and validation version
5 retains 4 KiB. The complete quote plan stays bounded at 24 KiB. Current daemon
quote/execution routes still reject this service. Broker proof preparation,
actual one-use execution/signing, durable finite parent coordination, peer
settlement and CLI/desktop integration remain unfinished. The fixed adapter is
not SmolLM splitting or arbitrary-model support; synthetic fixtures demonstrate
no trained-model quality. Existing model/runtime identities remain unchanged.

Two scope/accounting tests, two protocol tests and all six service quote tests
pass locally, including a maximum-size prompt/activation specification. Initial
module-order and optional-field compilation errors are retained and corrected.
[Evidence](public/evidence/completion-20261107-pipeline-evidence.json). Strict
workspace lint is running. This increment is excluded from public33.

### Paid pipeline source integration after public33 — 2026-11-07

ADR 0097 now connects purpose-7 local broker checks, typed original-funded
provider start/result signing, version-6 quotes/evidence, operation-72/kind-26
peer dispatch, independently executed review/adjudication and durable completion
recovery. Schema 8 preserves quote/dispatch history and permits explicitly bounded
stage payloads. The finite requester parent atomically consumes each full stage
ceiling, advances only from accepted finalized predecessor evidence and retains
charge/refund summaries after ordinary request archival. Hybrid local stages
never receive payment and cannot silently rerun after interruption. Separate
pricing, authenticated CLI/desktop bridge and default-Cancel GTK approval/history/
stop controls are wired. [Behavior and limits](public/PAID_PIPELINE.md).

All 23 scheduler tests pass, including concurrency, rollback, restart, stop, forged
outcome rejection and migration preservation. The first combined run passed all
25 then-current protocol tests but failed two older migration fixtures; replayed
schema creation and the expected version were corrected, and all scheduler tests
then passed. All 16 daemon admission regressions pass, including typed pipeline
start/result signing, application acceptance, durable idempotence and nonce/key/
parent rejection. These use synthetic signed headers and declaration-only models,
not executed ML. Strict workspace lint passed at the first integrated revision.
The real private-node GTK pipeline-price review/Cancel/save/restart/disable test
passes and preserves identity/resources/other permissions. Later protocol routing
and complete successor-chain tests are included in the running full baseline.
The evidence decoder now reads only a version discriminator before selecting a
service decoder; inference wire types cannot reject opaque pipeline evidence.

The installed paid-pipeline/hybrid/GTK harness is prepared but not run. No verified
stopped private VM base has been supplied, and current disk capacity is inadequate
for a new multi-VM campaign. Existing installed services/VM trust state are
preserved. The new optimized build, package freeze and extracted verification
remain pending. Public33 is still the latest frozen candidate. Private financial
history retention and separately recorded installed/operational gates remain
open. Peers own the external launch evidence; those gates remain pending and do
not block further source development.

Pipeline candidate check update: the first complete baseline stopped at a custody
test's old scheduler-schema assertion (expected 7, observed 8). The assertion
was corrected; the full rerun is in progress. The offline locked musl workspace
binary/example build passes. Actual GTK pipeline pricing and all 16 admission
regressions pass as recorded above. This is candidate evidence only; the new
installed paid pipeline campaign remains unrun.

### Expired pipeline consent retirement — after public34, 2026-11-07

ADR 0098 now implements work-journal schema 9. Before a new parent can exceed the
128 active-parent bound, the controller asks the journal to retire up to two
expired records outside the newest 32. Retirement requires every paid stage to
have a terminal outcome and every begun local stage to have a saved completion or
explicit stop. The owner-signed bounded archive contains exact parent terms,
stage jobs, transcripts and outcomes. Archive/head update, row removal and the
shared monotonic owner clock commit in one transaction. The exported audit chain
cannot restore authority. `node pipeline-history-export` and
`node pipeline-history-verify` expose bounded local audit operations.

All 24 scheduler tests pass, including a focused 128-parent retirement test for
signature verification, retained stage history, expiry replay rejection, tamper
rejection, capacity recovery and restart. The finality-verifier custody migration
test passes against schema 9. The complete `scripts/check.sh` run passes workspace
build/tests, strict workspace clippy, controlled decisions, version commands,
identity, TCP/QUIC discovery, store, runtime configuration and authenticated
management smoke checks. Cargo dev/test debug symbols and incremental compilation
were disabled for this run after the default profile hit the filesystem limit while
linking `dainetd`; test assertions and runtime behavior are unchanged. Strict
formatting, workspace-source credential hygiene, offline static build and the
extracted Public35 operator workflow also pass. **Public35 is now frozen unsigned** as
`dainet_0.2.0~public35+source20261107_amd64.deb`, SHA-256
`36be2765f91e60504f5c15f32e61f730967625eeb998e7013533ee8798ee8889`; its source
archive SHA-256 is
`102d74abe04d18d081306e699a8e844309fcb923162bea84fc8018d09af27ad9`.
The final exact-package extracted check passes; its `.build` transcript is local
evidence outside the frozen source archive. This status update records the freeze
after the immutable source snapshot. Private provisional credit-history lifetime
capacity, actual paid-pipeline execution, installed launch acceptance and external
P07–P18 evidence remain open.
[Verification manifest](public/evidence/completion-20261107-public35-verification.json).
[Public35 freeze and exact-package verification](../dist/dainet-0.2.0~public35+source20261107-candidate.json), [final evidence manifest](../dist/dainet-public35-final-verification.json).

### Public requester cancellation closeout — source continuation after Public36

ADR 0099 factors terminal outcome projection through the same authenticated
finalized-reservation calculation used by ordinary completion. Cancellation intent
is recorded without granting a refund; before the finalized deadline, closeout
fails. At the deadline with no accepted decision, it records unaccepted status,
zero charge, the full reserved-line refund, original maximum and final height.
Unreserved maximum-debit headroom is not mislabeled as refunded. One focused
The focused requester test, complete `scripts/check.sh` run, strict workspace
clippy, offline locked static musl workspace build, formatter/diff checks,
tracked-and-untracked source credential pattern scan, and extracted Public37
operator workflow pass. The full check used `CARGO_PROFILE_DEV_DEBUG=0`,
`CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_INCREMENTAL=0` to fit the available
filesystem; test assertions and runtime behavior are unchanged. The credential
scan is not exhaustive secret detection. Public37 is frozen unsigned as
`dainet_0.2.0~public37+source20261107_amd64.deb`; exact package/source hashes and
the extracted package log are in its freeze and verification manifests. The
complete installed cancelled-hold refund, adjudication and assignment-rotation
campaign remains unrun.

### Public37 installed installer matrix — 2026-11-08

The exact frozen Public37 package passes clean systemd installation, unprivileged
GTK/accessibility and pause controls, public-profile fail-closed checks, upgrade
with state preservation, abrupt restart recovery, uninstall preservation, and
confirmed default-path purge on Ubuntu 22.04, Ubuntu 24.04 and Debian 12. Each
guest uses the pinned cloud image, disposable overlay, and disposable development
test-signing key. This is controlled same-host package evidence, not production
release custody or public acceptance. Per-OS logs and SHA-256 values are recorded
in `dist/dainet-public37-final-verification.json`. Public37 remains the frozen
unsigned source-review candidate. Private provisional credit-history retention,
funded cancellation/refund/adjudication/assignment-rotation execution, actual paid
pipeline ML execution, and external P07–P18 acceptance remain open.

The same package additionally passes the installed Ubuntu 24.04 trained CPU
runtime campaign: the pinned 135-million-parameter model was downloaded and
verified, actual CPU inference and GTK result display passed, and activity
cancellation, recovery, limits and failure/restart checks passed. This does not
establish GPU support, useful performance outside the documented fixture limits,
paid public execution or independent acceptance. See the trained-runtime log and
hash in the Public37 final verification manifest.

Public37 also passes the installed Ubuntu 24.04 verified desktop-update scenario.
It rejects untrusted downloaded keys, stale or altered plans, generic privileged
helper invocation, and replay/downgrade; the separately authorized update
completes after the helper disconnects. The fixture uses a disposable development
signature and scoped test Polkit rule; it does not establish production key
custody or a human password-dialog flow. See the exact log and hash in the
verification manifest. This scenario now passes on Ubuntu 22.04, Ubuntu 24.04
and Debian 12. The installed full paid request lifecycle and actual paid pipeline
execution remain open.

The 2026-11-08 hybrid paid-pipeline campaign remains not run. The attempted
stopped-VM base directory already contains public-profile configuration; the
harness rejected it before upgrade or profile mutation because it accepts only
private-only fixtures. The attempt's unsuccessful result and service logs are
preserved under `.build/completion-20261108-public37-paid-pipeline-hybrid-retry/`.
The preceding controller attempt stopped before guest startup because the
container lacked Docker CLI access. Neither attempt is pipeline evidence.

## 2026-11-22 — Public operator preparation and RAM limits

The operator utilities assemble a genesis from separate public enrollments, verify the active governance state against a pinned checkpoint, and write the host configurations and desktop join bundle. Local CometBFT and DAInet processes exercised enrollment, activation, first join and finalized balances. Invited-node membership is fingerprinted. The installer supports explicit enrollment of the verified release keyring. Running workers recheck the local owner's available-memory reserve.

The paid guest campaign now includes funded cancellation and accepts an operator-supplied compatible two-stage model and expected output. The ten-guest campaign stopped at the RAM preflight before guest creation. Local process checks do not establish independent operator enrollment, Internet reachability, a paid trained pipeline or installed dispute and assignment rotation. The production profile and release signatures remain operator inputs.

The open-testnet release profile defaults to permissionless contributor membership. A local four-validator run created a new node identity after profile publication and confirmed a connected peer with a fresh signed capability record after first join and restart. Candidate public downloads use a separately identified preview signer. A current Internet join profile still requires a live deployment and recent authenticated checkpoint.

On 2026-11-22 the first operator-hosted open testnet went live. An external fresh identity downloaded the signed profile, connected over the Internet and verified its finalized zero balance. A clean Ubuntu 24.04 guest downloaded the signed Public39 archive from the public HTTPS site, installed it, joined and verified zero balance. Profile renewal and public peer catch-up are tracked separately from initial join. See [the deployment record](public/OPEN_TESTNET_DEPLOYMENT.md).

Public40 supersedes Public39 for open joining. A clean Ubuntu 24.04 systemd guest downloaded Public40 from the server's HTTPS origin, installed the signed package, joined from a fresh identity at checkpoint 354 and verified its finalized zero balance. The operator checkpoint service then published height 427. A separate fresh client using the packaged binaries authenticated the checkpoint delegation and signature, connected over the Internet and verified its zero balance. The archive SHA-256 is `ac8f4a02fbbdaa0718ff492860d4e15ca7ada4557f045245902b851428b1203e`. The four validator identities share one operator and one host. Paid inference was outside this release.

The public portfolio and join guide are served from the existing [DAInet download origin](https://dainet.187-53-128-171.sslip.io/). The static source is in `website/`. On 2026-11-22 Chromium checks against the public site covered 320, 390, 768, and 1440 pixel layouts, navigation, fingerprint copying, and the JavaScript-disabled fallback. The join link and fingerprint matched the operator's checkpoint 3041. The downloaded Public40 archive matched its published SHA-256, and GPG verified the detached checksum signature with the preview release key. This website change did not modify the node software or validator deployment.

The portfolio update on 2026-11-22 added automatic globe rotation, pulsing illustrative nodes, animated connections, and a 17-second captioned starter-model walkthrough. The walkthrough reproduces the desktop controls and uses the output of the pinned SmolLM2-135M-Instruct CPU adapter on verified local weights. The recording ran with one CPU core and a 2 GiB memory cap. The prompt “What is the capital of France?” returned “The capital of France is Paris.” Public-origin Chromium checks covered animation, pause, keyboard rotation, reduced motion, offscreen suspension, video playback to completion, captions, and the existing checkpoint-matched join flow.

## Windows and macOS host packages — 2026-11-22

Local cross-build using Go 1.26.8 and NSIS 3.09 produced these platform
previews in `dist/host-vm-public40/`.

| Artifact | SHA-256 |
| --- | --- |
| dainet-public40-windows-x64-setup.exe | `fb74a33a65dff9c1868cfd294f4bdec0e7be5e78405be128872c4dec07bab020` |
| dainet-public40-macos.zip | `74109d0eb6953b4508b0b50096fdb29e7c3832e2bc73db1cbc1b7dc6e807e2a1` |

Local extraction confirmed a PE32+ x64 launcher, Intel and ARM64 Mach-O
launchers, the bundle executable and file modes, and identical guest media
in both packages. The embedded package SHA-256 matches the signed Public40
Debian package. The Debian base image matched the launcher's SHA-512 pin and
the upstream checksum. The first KVM guest run exposed a console ownership
race with getty. Ordering the setup service after tty1 getty shutdown allowed
a fresh run to display setup on the guest console. The test VM was interrupted
during package preparation. Reopening the same disk resumed setup, installed
the verified package and reached the owner password prompt. The operator signed
in at the graphical greeter, opened DAInet and authenticated through Polkit.
Overview reported a running daemon, a fresh identity, zero connected peers
and disabled community compute. This was a Linux KVM run using the ISO extracted
from the Windows installer and compared byte-for-byte with the Mac archive.
No testnet enrollment or inference was requested. Local Go vet passed for all
three host targets. Altered archive input was rejected before extraction.

Windows and macOS installation, launch, shutdown, reinstall and uninstallation
on real target hosts remain untested. Authenticode, Developer ID and notarization
remain pending. The Rust baseline was not rerun for this host packaging change.
[Platform instructions](public/HOST_DESKTOP.md).

On 2026-11-23 both host packages rebuilt locally from the working tree into
a temporary directory. The Public40 Debian package passed the build's preview
signature and checksum checks. Both existing distribution files matched the
SHA-256 values above and passed their archive integrity checks. Their guest
ISOs were byte-identical to each other. All seven files inside the guest ISO
matched the rebuild, as did the Windows launcher and the Mac launchers, scripts
and bundle metadata. The two Mac binaries declare macOS 12.0 as their minimum.
This check ran on Linux. Target-host lifecycle testing, publisher signing and
Mac notarization remain pending. The Rust baseline was not run for this review.

On 2026-11-23 the local website preview gained Windows and macOS download
options, platform-specific setup instructions, and an explanation of local AI,
opt-in sharing and contribution credits. All three installer downloads served
over loopback matched the local release artifacts by SHA-256. Chromium checked
navigation and expandable instructions at 320, 390, 768, 1024 and 1440 pixels,
and downloaded both host packages with JavaScript disabled. This was a local
website review. Public deployment and native host lifecycle checks remain pending.
