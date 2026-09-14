# Experimental paid-work admission boundary

The client verifier composes durable signed consensus history, authenticated
hold inclusion, exact job/quote validation and a local start tombstone. Legacy v3
admission and the ordered v4 preparation/confirmation path are separate APIs. This is
source-level infrastructure. It does not enable public paid execution in the installed
node, guarantee payment or complete P02/P12. The experimental
[reference bridge](REFERENCE_EXECUTION.md) consumes admission for actual local
execution and a separate model rerun; it does not issue settlement claims.

The caller supplies a trusted local WorkPolicy: complete application genesis,
provider identity, approved policy/suite/model/runtime roots, a header age limit
of 1–30 seconds and at least 2 (at most 100) blocks of claim lead. These are bounded
experimental owner settings, not selected production economic parameters. Public
profile validation and governed suite/model/runtime admission must establish them;
an incoming job or RPC response cannot choose them. The first successful admission
pins the complete policy in the existing private client trust journal. Changing
it is rejected; reviewed policy rotation/recovery is still unfinished.

ReferenceJob binds the exact UTF-8 plain prompt (1–4096 bytes), pinned model,
runtime and suite, and 1–32 maximum output tokens into a domain-separated canonical
protobuf commitment. It supports only the narrow fixed greedy reference adapter.
The executor must consume this exact job through its accessors, enforce tokenizer
and resource limits, and reject unsupported control tokens/options. The prompt is
held in memory and never stored in this journal; its hash can still permit guesses
about low-entropy inputs and is not a privacy mechanism.

In the legacy v3 API, before requesting fresh primary/witness headers the caller
captures a WorkCheck. The ordered v4 API is described below.
Admission requires a verified successor on that same durable history, timestamped
after the check's local start time, not in the future and within the configured
age limit. The retained trust policy, conflict latch and stale-writer checks also
apply. A frozen cached proof alone cannot authorize new work. Timestamp ordering is
bounded recency, not proof that consensus occurred causally after the request: a
validator clock can run ahead of the client. This does not prove
instantaneous network liveness: a partition can begin immediately after a valid
commit. Source independence, wall-clock integrity and transport timeouts remain
required. Request/response progress without quorum-signed headers is insufficient.

The hold must authenticate against the current H+1 header and expected genesis.
It must belong to the negotiated payer, pay this provider, match the exact work ID,
job commitment, policy, unit cap and rational quote, and have sufficient claim lead.
Closed, pending, settled or previously rejected work fails closed. Cancellation
also rejects legacy admission and v4 preparation; v4 confirmation permits it only
after the exact previously prepared start has committed.
Only one-line whole-job holds are supported. The full remaining cap must equal
floor(maximum_output_tokens * numerator / denominator), calculated with u128 and
checked conversion. Multi-line pipelines, cumulative continuation and retries are
explicitly unsupported by this boundary until their resource/economic rules exist.

A transaction checks the durable head again and inserts the business work ID before
returning AdmittedWork. Duplicate starts reject across processes sharing the same
journal and across restart. There is no automatic deletion, retry or tombstone
reset, including after a crash before the worker starts; this conservative choice
can leave funded work unused. Capacity is 4,096 lifetime starts and fails closed.
The record stores only commitments, intent/work ID, height, header hash and time.
Client journal schema v3 adds a durable maximum observed authorization time,
retaining the original pin, verified headers, policy, starts and conflict evidence.
Migration from v1/v2 derives the floor from recorded header verification and work
admission times and rejects a clock below that floor. Opening, advancing and
starting checks preserve the floor transactionally. Queries reject older times.
No node/private-credit journal or model identity is migrated. Schema v4 adds immutable nonce preparations while preserving that clock floor
and prior tables; older verifier binaries reject unsupported schema versions. Rolling back every local file or cloning keys is outside
this protection. AdmittedWork retains the full policy, offer, exact job, proof
root/header, deadline and wall/monotonic expiry; it cannot be cloned or decoded
from untrusted bytes.

Remaining public dependencies: governed suite lifecycle, validator assignment
and funded verification, claim/dispute transport and reviewed cancellation rules.
A payer can cancel before a claim commits even after legacy v3 local admission.
V4 protects only an agreed bounded claim window after the exact committed start,
not a guaranteed payment or a claim extension during network partitions. Provider keys must not be cloned across
independent journals, and local file/clock rollback is outside this boundary.
No reward, minted credit, resource consumption or public exposure is triggered by
this API itself. Negative/security tests are necessary evidence, not public-network
or earned-work acceptance.

The real-engine workflow now captures a live active hold before cancellation,
records actual request/verification times, retrieves adjacent signed headers from
two controlled engine processes and feeds that evidence through this boundary.
It checks exact admission, corrupted-proof rejection and restart replay exclusion.
Its policy/model/runtime roots and prompt are explicit test fixtures: it executes
no inference, and later cancellation refunds the hold. The separate synthetic
security cases exercise bad scopes, deadlines, spent/pending work and migration.

For ordered v4 execution, `prepare_reference_start` first checks a current unused
funded hold and stores an OS-random nonce, exact start request, job commitment and
verified predecessor. Its `StartTicket` retains the prompt in memory. After the
provider signs/submits that request, `admit_started_reference_work` requires a
witnessed successor, exact nonce inclusion and the same journal's durable record.
It then atomically writes the execution tombstone and consumes the ticket. Bad
proofs may be retried before successful confirmation; there is no automatic
execution retry or recovered ticket after process loss. Preparations have their
own 4,096-entry bound. Local root/file rollback remains outside the guarantee.

The two-phase actual-engine test retains the ticket while committing the start,
then confirms it after cancellation and rejects reuse. Installed actual execution and a separate rerun now pass on Ubuntu 24.04. Test signing and policy configuration do not expose a
public provider service; ordinary node and private-credit state are unchanged.
