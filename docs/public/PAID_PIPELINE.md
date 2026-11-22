# Candidate paid pipeline

ADR 0097 adds a requester-owned finite public pipeline for the existing fixed
CPU adapter. It supports exactly two GPT2 stages, two layers, embedding 32,
vocabulary 16, two heads, context at most 64 tokens including the generated
prefix, and one to four output tokens. This is not SmolLM splitting or arbitrary
model support. Generated fixtures demonstrate protocol behavior, not useful
trained-model quality. Public execution requires governed model admission.

In Use AI, select a stored admitted pipeline model and enter a prompt, then choose
**Review paid pipeline**. Review the token limit, maximum total debit, ceiling per
paid stage, exact provider route, privacy and partial-failure costs. Hybrid mode
runs stage one locally without payment; its distinct remote provider executes
stage two. Cancel is the default. Approval does not reserve the entire parent
amount: the controller obtains signed quotes for each exact stage input and
funds that stage only within the approved ceiling. Available final credits and
current governed assignment must permit each new stage.

An approved parent binds the profile fingerprint, genesis, reservation genesis,
assignment, model, installed adapter, prompt, nonce, providers, token cap, expiry
and ceilings. It permits at most eight ordered stages within one hour. The payer
and both route providers are excluded from the review/adjudication committee.
Each accepted paid stage consumes its full approval ceiling permanently;
refunded or unreserved credits do not replenish that consent. There are no
automatic retries, replacement routes or additional attempts under the parent.
A new attempt needs a new explicit approval.

The parent advances only from a preserved predecessor result. Each paid stage
requires original authenticated funding, a finalized start, one-use execution,
independent exact CPU recomputation and a finalized accepted decision. Stage two
purchases execution on an explicit activation: correctness of stage two alone
is not proof that stage one computed the correct prompt. Provider claims and
transcripts cannot advance the parent by themselves. The normalized result binds
all semantic inputs/outputs and omits only local runtime IDs and timing.

Completed accepted stages can be charged even when a later stage fails. Use
**Pipeline history / stop** to inspect the result, individual stages, allocated
ceilings, settled charges and refunds, or stop remaining stages. Stop prevents
new allocation and requests normal cancellation of pending funded work.
Already-started work can settle. Pause prevents new stages; original funded
settlement still drains. Restart preserves every allocation and result. An
interrupted local hybrid execution cannot silently rerun; its parent stops.

Providers opt in separately through Settings pipeline prices, contribution and
resource allocation. New installations have no pipeline prices. Review and
adjudication prices apply to one independently executed stage. Price/resource
withdrawal or changed profile stops active isolated execution. Existing inference
prices do not enable pipeline service. The fixed worker/model/runtime identities
are unchanged.

The authenticated management operations are `public-pipeline-preview`,
`public-pipeline-approve`, `public-pipeline-list`, `public-pipeline-status` and
`public-pipeline-stop`; separate revision-bound pricing preview/apply operations
are available. CLI operations accept bounded JSON through standard input; the
GTK controls require no terminal or configuration-file editing.

Work-journal schema 9 preserves existing quote/dispatch rows and scope guards,
and retires expired parents after saving their complete signed audit transcript.
The pipeline specification limit is 20 KiB, complete quote plan and dispatch are
24 KiB, and each transcript is at most 12 KiB. Older specification limits remain
2 KiB (4 KiB for validation). At most 128 active parents with up to eight stages
each are retained. When capacity is needed, the owner signs an archive batch for
up to two expired parents outside the newest 32; every paid result must be terminal
and no local stage may remain unresolved. The parent, every stage job/transcript/
outcome, archive head and monotonic global owner clock update commit atomically
before active rows are removed. Up to 32 linked batches, each at most 2 MiB, remain
locally; the bounded audit export verifies signatures, dependency chains, expiry
and result summaries. It can never restore consent, execution rights or spending
authority. Unfinished funding and unresolved local work remain active and can
block capacity. Per-stage charge/refund summaries survive ordinary request
archival.

Local scope/protocol, original signed-application authorization, signer,
concurrent allocation, restart, migration and real GTK price controls have been
checked. Synthetic signed headers and synthetic transcripts are not executed
paid ML. The installed harness now offers `--pipeline --governed-registry`, with
optional `--hybrid` and `--desktop-paid`, using a project-generated untrained
model and fresh disposable test identities. It checks real independent process
execution, stage settlement, conservation and requester restart when run.
It has **not been run for this integration**. No independently operated Internet,
installed paid pipeline, GPU, production or release acceptance is claimed. The
unsigned Public35 source candidate includes this integration and is not production
accepted.
