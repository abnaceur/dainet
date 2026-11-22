# Governed assignment rotation candidate

This is an opt-in source implementation for reference application **5**, with
reservation rules **4**. Existing application versions 1–4 and reservation rules
1–3 retain their behavior and state commitments. It is not a public launch,
a migration of an installed network, or a production acceptance claim.

## Ordered transition

The existing governance v2 `WorkPolicyApproval` approves an exact assignment ID
through its signed proposal, review, quorum vote and activation delay. Approval
alone does not supply replacement assignment bytes. Application transaction kind
**3** supplies a canonical protobuf `Assignment`, bounded to 2,048 bytes. It has
no independent authority and needs no publisher signature: anyone can relay the
exact approved public bytes. The assignment must have the current network/policy,
valid distinct sorted role committees, and exactly the next assignment epoch.
Its content-derived ID must equal the enabled governance specification root.

Each block processes governance activation first, then assignment publications
in their relative order, then funding/controls. A funding transaction earlier in
the block cannot use the old assignment once replacement is activated. If the
approved replacement bytes are missing or invalid, new funding stops. A failed
publication leaves assignment state intact. Previously funded work can drain.

Reservation rules 4 commit the current assignment ID and a sorted immutable map
of activated assignments in the reservation state root. Every existing hold
selects its authority through its signed funding's assignment ID. Provider work,
review and adjudication retain the original model/runtime/suite, funded members,
challenge period, deadlines, units and prices after replacement. Balances and
sequence numbers continue in the same ledger; replacement cannot mint or import
credits. Original accounts, used-work tombstones and conflicting evidence remain.

## Proof boundary

The current assignment remains inclusion kind **4**, keyed by policy ID.
Historical assignments use inclusion kind **5**, keyed by assignment ID. The new
`/dainet/reference/funded-assignment/v1` ABCI query takes a reservation intent and
returns the assignment proof for that hold at the requested committed height.
The peer finality bundle carries that proof in each view's existing
`assignment_proof` field. Its top-level assignment remains the current one.
Legacy application versions return the old kind-4 proof from the new endpoint.
Old adapters may fall back to the current proof; consumers still enforce exact
funded scope and cannot accept it as a historical assignment under rules 4.

The durable read-only verifier accepts explicit rules 4 and binds the historical
assignment to the proved reservation, network, policy, height and root. A current
policy may have moved on; this cannot erase a funded hold's original authority.
`policy_enabled` is false for a historical assignment whose ID no longer matches
the current enabled specification. A history proof cannot be used as the current
assignment proof for new funding. Legacy rule selections reject rules-4 roots.
Finality, witness, freshness, durable clock floor and conflict checks remain.

## Client integration

Profile schema **3** explicitly pins reservation rules 4 and uses the same
peer-only finality/address requirements as schema 2. Profile schemas 1/2 retain
rules 3; their serialized fingerprints are unchanged. The new schema changes the
fingerprint and is never selected from a peer response. Existing installed pins
and genesis files are not migrated. The first-join management flow accepts
schema 3 only through the same explicit fingerprint comparison and confirmation.

Payer signing, cancellation, funding retirement and role starts use the pinned
rules. Non-cloneable provider tickets and admitted-work capabilities carry the
rules through exact finalized start verification and result signing. Existing
legacy methods still select rules 3. Every funded worker chooses its assignment
from its reservation's authenticated immutable hash. Top-level current policy
controls new quotes/funding; retirement or a replacement awaiting publication no
longer prevents finality projection of existing holds.

Before removing a closed hold's watch, the daemon atomically archives both the
zero-remaining reservation and its validated assignment. Conflicting bytes reject
and roll back; existing closed rows can gain their missing exact assignment
without rewriting the reservation. The new append-only table is additive to the
existing jobs database and shares its bounded closed-hold capacity. Late requester
results recover original model/runtime/suite authority from that immutable pair.
Missing history never falls back to a different current assignment.

## Operator commands and local exercise

`dainet-public-bootstrap generate SPEC_JSON GENESIS_OUT` retains specification
schema 1/application v4 defaults. Specification schema **2** opts in to application
v5/rules 4; its output reports the required profile schema. It does not deploy the
network or replace an existing genesis. A replacement is the canonical protobuf
`Assignment` with the current derived application genesis/policy and next epoch.

```sh
dainet-public-bootstrap propose-assignment GENESIS JOURNAL SIGNER_KEY ASSIGNMENT_PROTO
dainet-public-bootstrap vote GENESIS JOURNAL SIGNER_KEY PROPOSAL_ID
dainet-public-bootstrap publish-assignment GENESIS JOURNAL ASSIGNMENT_PROTO
dainet-public-bootstrap retire GENESIS JOURNAL SIGNER_KEY
```

These commands prepare reviewable transaction bytes, not a network acceptance or
finality assertion. The proposal must obtain the existing governance quorum and
activation delay through normal ordered submission. Publication requires active
exact approval in the local journal; consensus independently enforces it again.
No publisher key, founder identity or query service acquires approval authority.

The actual four-loopback-validator exercise is:

```sh
cargo build --locked -p dainet-consensus-adapter --bins --example reference-driver \
  -p dainet-finality-verifier --example verify-reference-fixture
python3 tests/reference-engine.py --rotation --evidence-dir .build/rotation-run
```

Use a new evidence directory; the pinned CometBFT fixture must already exist at
`.build/tools/cometbft-v0.38.25`. This checks real consensus/order/replay/proofs
with synthetic work commitments. It is not ML execution, Internet operation or
independent-operator evidence. Exact executed results are in the status ledger.

## Remaining work

Governed model-registry policy replacement, runtime/catalog reconciliation,
desktop presentation and an installed rotated paid-ML lifecycle remain pending.
Current source supports only the established reference runtime/suite; a governed
unsupported runtime assignment does not grant arbitrary code execution. Existing
candidate packages predate this integration. The previous full baseline and the
new focused checks remain scoped to the bytes each actually executed.

Assignment history has a fail-closed 1,024-entry bound, including genesis. The
separate bounded archival/continuous-operation requirement is still open; raising
or deleting history is not its solution. No production profile, host service,
identity, model cache or release signing key is changed.

## Governed registry core extension (application 6, candidate only)

ADR 0066/P066 adds application **6** / reservation rules **5**. It is separate
from the integrated application-5/profile-3 client path above. Profiles 1–3 do not select rules 5. Explicit verifier APIs now support rules 5
with the required registry proofs; public profile activation remains pending. Initial registry
policy and every replacement are governed by the same delayed assignment quorum.

Assignment protobuf tag 11 contains the exact existing registry policy digest.
Legacy assignments omit it and retain their encodings/IDs. Rules 1–4 reject a
nonempty value; rules 5 require it. Genesis tag 5 contains the canonical initial
`GovernedPolicy`. Its protobuf fields are version (1), network (2), sorted raw
proposer keys (3), sorted raw validator keys (4) and quorum (5), within 2,048 bytes.
Conversion preserves the existing registry policy ID, excludes owner-local
`allow_validation`, and never enables validation automatically.

After governance activation and assignment publication, transaction kind **4**
can publish canonical replacement registry bytes. Their digest must match the
current assignment under active exact approval, and their network must match
genesis registry history. Publication is processed before new funding even if
funding appears earlier in the block. Missing bytes disable new funding without
preventing existing controls, review, adjudication or deadline refunds. Repeated
exact current publication is idempotent. Earlier policy votes remain scoped to
their original digest and cannot admit under a different replacement policy.

The state commitment's proof index includes immutable registry history as kind
**6**, keyed by policy digest, bounded to 1,024 policies. The ABCI endpoint is
`/dainet/reference/registry/v1` with the digest and committed height. Inclusion
verification requires explicit rules 5 and expected network root/height/genesis
from separately verified consensus. A valid historical inclusion does not imply
current admission; the consumer must also prove the matching current assignment.

```sh
dainet-public-bootstrap registry-description POLICY_JSON POLICY_PROTO
dainet-public-bootstrap publish-registry GENESIS JOURNAL POLICY_PROTO
```

The first command writes a new canonical description without overwriting files;
the second prepares a transaction after current-state authorization checks. Use
`propose-assignment` and delayed quorum voting to approve the assignment containing
that digest before publication. Genesis specification schema **3** selects this
version; output reports `client_integration_available: false` and a null profile
schema until the client integration is implemented. Earlier specification schemas
retain application versions 4/5. Commands do not submit transactions or deploy.

Focused state-machine/registry/settlement checks cover policy replacement,
unapproved publication, missing bytes, wrong namespace, historical proof binding,
old-approval rejection, old-hold drain/refund and durable replay/stale writers.
These are local checks; no application-6 live engine or installed paid-ML run is
claimed. Peer proof bundles, durable client selection, policy-scoped registry
journals, runtime/catalog/desktop reconciliation and a complete installed rotated
paid lifecycle remain required next work. History bounds remain lifetime limits,
not a completed archival policy.

## Registry proof and journal integration (ADR 0067)

`/dainet/reference/current-registry/v1` takes the work-policy selector and returns
kind-6 inclusion for the current assignment's registry when bytes are available.
The peer finality source adds `registry_proof` only when available; legacy bundles
retain their shape. Missing proof is unavailability. It never supplies a default
committee or admission. The durable `reference_current_for_rules` query binds
current assignment, approval and registry to the same fresh witnessed state,
checks the derived chain scope and preserves the clock/stale-writer protections.
Historical registry inclusion cannot stand in for current admission authority.

Explicit rules-5 payer signing requires matching registry inclusion before
reserving its durable sequence. Existing funded start/result/cancel/role paths
retain original assignment authority and one-use execution protections. Rules
selection still comes from local caller policy; profiles 1–3 remain unchanged
and no profile currently selects application 6. Daemon projection reads the new
optional bundle field and records authenticated registry bytes, with network and
digest checks on recovery, ready for the later profile integration.

The registry journal now has additive immutable `registry_scopes` and
`registry_scoped_records` tables. Initial records and metadata are untouched.
`select_governed_policy` requires the caller to have freshly authenticated the
description; records cannot select authority. It preserves initial network and
owner-local validation preference. Reads, sequences, nonces, admission and
conflicts use the selected policy's namespace. Reopening starts at the configured
initial policy and requires fresh selection again. Replacement-policy records
cannot inherit old votes; returning to a previously approved exact policy recovers
that policy's retained evidence. All namespaces share the existing 8,192-record
bound, with 1,024 policy descriptions including the configured initial policy.
These remain explicit capacity limits, not completed lifetime retention.

The `--registry` option to `tests/reference-engine.py` exercises application 6
with the actual loopback engine and shared peer-bundle builder. It verifies the
current registry after replacement and retirement, along with original funded
assignment proofs and restart/refund. Work commitments remain synthetic; exact
run results are recorded separately in the implementation status.

Next integration must make daemon admission, CLI/model synchronization and the
privileged runtime broker use the same fresh governed policy. The broker must
verify authority rather than accept an arbitrary registry supplied by the daemon.
Only then can an explicit new profile schema select rules 5. Installed rotated
paid ML, desktop lifecycle, unsupported runtime changes and external acceptance
remain open.

## Broker-owned registry trust foundation (ADR 0068)

The candidate runtime broker now has an independent verifier under
`/var/lib/dainet-runtime/<profile fingerprint>/`, owned by root with directory
mode 0700. It retains AF_UNIX-only networking and cannot access `/var/lib/dainet`.
A separate local restart-seal key has no network, vote or spending role. The
broker verifies the configured checkpoint, adjacent signed primary/witness
headers, and exact current assignment/registry proofs with durable freshness,
clock-floor and observed-conflict checks. The daemon is a courier, not an
approval authority. This handoff does not establish independent witness operators.

Local runtime request purposes 2 (proof update) and 3 (height query) accept only
version, purpose and certificate fields. The certificate encodes a canonical
`RegistryUpdate`: profile fingerprint, pinned checkpoint light block, up to 32
primary/witness header pairs and assignment/policy/registry proofs. Proof payloads
are bounded to 2 MiB and the broker retains its single admission slot. Height
queries contain only the fingerprint and checkpoint. Response event kind 4
returns height and fingerprint. These control requests never launch a worker;
ordinary inference remains limited to 64 KiB.

The broker caches only verified current proof bytes, then re-verifies them against
its own durable head before use. Invalid proof or cache-install failure cannot
roll back that head or restore old authority. Retired, missing, stale, modified or
conflicting authority denies new use. Registry policy cannot enable local
validation or choose executable code. Existing model-certificate/resource checks
remain. The systemd service gains a private StateDirectory; normal removal retains
it, while the existing explicit default-data purge lists this additional path.
No installed host service or files were changed during development.

This is a broker foundation, not profile activation. The relay is implemented
below. Historical funded authority for already paid work, shared daemon/CLI/P2P
policy selection and installed paid inference must be completed before a new
profile selects rules 5. Installed broker/upgrade/purge checks and external review
remain pending; exact local check results are in the status ledger.

## Resumable proof courier (ADR 0069)

The candidate daemon relays registry proofs over the existing protected AF_UNIX
broker socket. A separate task, enabled only for future explicit rules-5 profiles,
fetches from two distinct configured remote peer identities. Peer identities do
not establish independent operators. It asks the broker for its durable height,
then fetches a bounded adjacent batch starting at that head (or the first successor
of the initial pin). Broker progress is a query hint, not an execution grant.

When peers observe different tips, use the shorter batch's exact proofs and pair
only its shared prefix with the witness. Forward disagreeing successor headers
intact for independent verification and durable conflict handling. A stale batch
may advance headers before fresh current proofs can be installed; retry from the
new durable head on the next cycle. No retry deletes trust or resets the pin.
Missing registry bytes can record an unavailable state, but never grant execution.

Each relay cycle has a 45-second bound, local exchanges have a 10-second bound and
the task retries on a five-second interval with missed ticks skipped. The broker
retains one admission slot. Only strict purpose-2/3 controls use the 2-MiB writer;
ordinary worker frames remain 64 KiB. Progress replies must contain only the exact
version/kind/profile/height response, with no worker output or side-channel fields.

Focused checks use captured signed local consensus headers and isolated durable
state, plus AF_UNIX framing fixtures. Live installed P2P-to-root delivery, historical
funded runtime authorization, dynamic admission/catalog selection and rules-5
profile activation remain pending. Existing profiles retain their prior behavior.

## Historical funded runtime proof boundary (ADR 0070)

Application v6 now serves `/dainet/reference/funded-registry/v1`, keyed by the
reservation intent. It selects the retained funded assignment and proves that
assignment's exact registry digest at the requested finalized state. Peer bundles
include the optional `registry_proof` in each watched view when available; their
top-level current registry proof remains separate. Legacy applications omit the
new field. The daemon validates supplied historical registry bytes against that
view's original assignment and root. Missing proof bytes never grant execution.

The durable verifier's `reference_funded_runtime` authenticates the live funded
reservation, original assignment and registry, exact executor/line/role/work ID,
start nonce, model/runtime/suite/job and role-specific deadline/state. It allows
ordinary retirement draining. Providers require an uncancelled job with no result;
reviewers require the unique result and pending initial review; adjudicators require
an active unresolved dispute. Existing post-result roles can drain after payer
cancellation. Expired or closed work cannot be revived.

This is an authenticated observation API, not a one-use execution capability.
The broker still needs request/prompt commitment binding, original registry model
certificates, installed runtime checks, owner resource consent and durable one-shot
admission. The daemon provider and decision execution paths must carry those proofs
through the runtime boundary. Rules-5 profiles remain disabled until those pieces
and dynamic current model admission/catalog selection are integrated.

## Broker-bound funded execution (ADR 0071)

Local purpose 4 uses `FundedExecution` in the request's certificate slot. It contains
the pinned profile/checkpoint, payer/intent, executor/role/work ID/start nonce, fixed
runtime/suite, fresh original funded/registry proofs and original model certificate.
The complete request stays within 64 KiB. The broker derives the commitment from
the actual prompt, token cap and model, and rejects assistant prefixes, pipeline
stages, remote providers, budget/routing fields and non-CPU execution. Purpose 4
requires explicit rules 5 and owner sharing/resource consent.

The broker verifies the original certificate and installed fixed CPU generation,
then rechecks proofs/certificate immediately before durable one-shot admission and
worker launch. Schema 11 adds immutable intent/work-ID admission rows to its own
verifier. A shared private application namespace stores an exclusive fsynced marker
so changing the profile/checkpoint for that application cannot reset execution.
Markers contain commitments only. Bound history to 4096 lines per application and
64 application namespaces; no implicit pruning or retry after a consumed start.

Worker requests have all funded evidence stripped. Owner configuration is reloaded
for every request, and sharing/profile changes stop active funded work. Installed
runtime generation must still match at completion. These controls do not grant
payment or another node's signing role; daemon identity/role authorization remains
mandatory. The provider/decision caller handoff, synchronization with broker proof
updates and installed lifecycle are still pending before profile activation.

## Provider/decision handoff (ADR 0072)

For explicit rules 5, the reference bridge constructs purpose-4 metadata-only hints
for provider, reviewer and adjudicator execution. The local daemon accepts no
caller proofs or certificates in these hints and binds the executor to its own
identity. It fetches fresh paired proofs for the exact hold and verifies original
role/job scope before reading that registry's stored certificate. Historical reads
do not switch the registry's shared current policy or grant validation consent.

A shared broker-update mutex spans proof preparation through the first worker frame
or failure. The daemon finality lock fixes its target while preparation catches
the broker up in at most eight bounded batches. Exact height and header hash must
match, and the final broker proof update must succeed. The broker independently
verifies funded evidence and one-shot admission. Existing current profiles keep
their request behavior; rules-5 profile activation, live preparation/ML execution
and historical certificate recovery from peers still require integration checks.


### Fresh admission and exact registry transport (ADR 0073)

Rules-5 daemon registry consumers resolve the fresh finalized current description
for each admission/ingestion/sequence operation. No stale or retired state falls
back to configuration. Current certificate reads return policy plus records from
one selection. The local owner validation flag remains separate from governance.

Local-only store operation 23, with empty ID/data/path and zero offset, returns
current `Policy` JSON. CLI proposal, validation, revocation and sync use that
policy. Store operation 4 retains its root/offset pagination and adds an optional
32-byte raw policy digest in `data`; empty data requests current records. A digest
selects exact retained history, even when current authority is unavailable, but
never selects execution authority. Invalid lengths/unknown histories fail closed.
Existing record-count and page bounds remain. Mixed-policy signatures still fail
verification and current-policy ingestion after rotation.

Historical certificate fetching/ingestion for paid execution and explicit profile
schema activation remain pending; source support does not imply an operational
rules-5 network.


### Original certificate recovery (ADR 0074)

Purpose-4 execution first authenticates the original funded registry description.
If its local certificate is unavailable or not admitted, query up to eight fresh
connected peers with operation 4's exact policy digest. Require stable pagination,
canonical data and unique records, at most eight pages/64 records/49,152 bytes and
three seconds per page. The proof-preparation and certificate-recovery phases
share a 45-second overall limit. An invalid or incomplete peer history is discarded.

Complete histories are signature/manifest checked and atomically merged into the
original namespace. Record-batch failures roll back all record inserts; no current
selection changes. Existing revocations remain authoritative in the merged view.
Fresh original proof, model certificate, owner consent and one-shot broker admission
remain required. Profiles still require explicit activation before this path can
be exercised end to end; peer replies alone do not establish complete history.


### Explicit schema-4 client integration (ADR 0075)

Network profile schema **4** selects reservation rules **5** / application **6**.
It requires an initial registry policy pin and the same distinct peer-only sources
and pinned bootstrap reachability as schema 3. The initial configured registry
remains the immutable journal namespace; fresh finalized assignment/registry proofs
select current admission thereafter. Schema selection changes the independently
verified profile fingerprint. Existing schema 1–3 profiles retain their semantics.

Bootstrap specification schema 3 now reports profile schema 4 and available client
source integration. This metadata is not deployment acceptance. Candidate first
join accepts schema 4 only with an exact fingerprint and matching initial registry,
retains identity/data paths and disables sharing and local validation. Ordinary
production gates remain unchanged. `scripts/test-public-paid-vms.py
--governed-registry` selects this explicit path for disposable installed testing;
its success must be recorded separately from unit/baseline checks and external gates.
