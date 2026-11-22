# Candidate paid model validation

This source feature requires an explicitly pinned rules-8 public candidate and a
current governed validation assignment. It is not public production acceptance.
Public31 predates the complete service integration described here.

The job binds a signed model proposal, proposer, model content identity, fixed
CPU adapter, assignment, payer, provider and unique request nonce. The fixed
SmolLM2 suite asks “What is the capital of France?” with a 32-token ceiling and
compares the normalized token sequence to the existing reference expectation.
The provider and assigned reviewers execute independently. A completed negative
suite verdict can be paid when their independent results agree; an unfinished
execution cannot claim a completed suite unit. Payment never generates model
admission votes or grants registry voting rights.

In Models, select the model and use **Review paid model validation**. Review the
exact proposal, proposer, provider, fee lines and maximum debit. Cancel leaves
funding unchanged. Confirm records the exact plan before funding; the ordinary
request view shows its finalized result, charges, refund and history. Cancelling
an approved request asks for an ordered stop; already-started work can be charged.

In Resources, proposed-model execution permission and validation prices are
separate controls. Both use revision-checked preview and explicit confirmation.
Neither enables contribution or changes resource allocation. Enabling execution
also requires the installed CPU runtime, complete verified model files, sharing,
owner resource permission and at least 2 GiB of configured RAM. Price ratios
charge per completed suite and per independent review or adjudication. Saved
configuration changes require a restart, which may interrupt active work.

The CLI exposes the same bounded management operations:

- `public-validation-quote`: root, maximum budget and optional provider/proposal.
- `public-validation-submit`: exact plan, intent, maximum debit and explicit accept.
- `public-validation-pricing-preview` and `public-validation-pricing-apply`.
- `public-validation-consent-preview` and `public-validation-consent-apply`.

A requester needs the signed model metadata and eligible proposal locally before
quoting. Providers and reviewers need all verified model chunks. Current metadata
provisioning and the complete installed workflow must be checked separately; a
successful source test does not demonstrate desktop onboarding or model execution.
Proposal eligibility is checked under current governed authority for new quotes,
and under the original funded authority for execution. A proposer may fund the
job but cannot be its provider, reviewer or adjudicator.

Execution consumes durable one-use authority in both the daemon and isolated
broker. A crash after admission cannot cause an automatic rerun. When execution
finishes, the provider saves its transcript before publishing its result. Recovery
can finish publication of that preserved result, including when new work is
paused, but cannot start fresh computation. The existing funded result and quorum
lifecycle determines payment; a signature or transcript alone cannot mint credits.

Local verification includes synthetic authorization/transcript tests and actual
GTK price-management checks. The installed harness option `--validation` stages
real model bytes, omits prior admission votes, runs the paid CPU lifecycle and
asserts admission remains pending. A prepared harness is not a passing run.
Independent review, operator deployment, release signing and public observation
remain tracked in the public status ledger.
