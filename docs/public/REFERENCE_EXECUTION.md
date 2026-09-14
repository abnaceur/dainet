# Experimental funded reference execution

`dainet-reference-execution` connects a consumed `AdmittedWork` to the installed
node's authenticated Unix control socket. It supports only the pinned CPU SmolLM2
reference adapter. It is a source and test integration, not a public worker,
validator vote service or production payment guarantee.

The bridge retains the exact approved job and funding context, checks admission
expiry immediately before launch, and uses daemon `infer` so owner pause, capacity,
model leases and the isolated systemd runtime broker remain authoritative. Failed
starts retain their durable tombstone; automatic replay is deliberately absent.

The runtime commitment binds four compiled adapter/wire/lock files. Before and
after execution, the bridge checks exact installed root-owned source and packaged lock
bytes, the generation derived from that lock and supported Python version, and
root-only installer marker metadata. These checks assume trusted local root;
they are not hardware attestation, a fully reproducible native image or dependency
security approval. Root-only snapshot/completion contents remain unreadable to
the node; it checks their ownership, type, permissions and size without elevating
privileges. Model identity and supported architecture are checked locally.

The bounded protocol collector rejects malformed ordering, inconsistent input and
token counts, wrong jobs, oversized output, forbidden attachments and incomplete
or trailing streams. Its domain-separated result binds the committed job, input
count, exact token IDs, text and stop reason. Timing and per-run job IDs are omitted
so two real executions can compare. A valid transcript alone cannot prove honest
computation. `recompute` must launch a second daemon job and compare its result;
it cannot accept a supplied copy as independent local execution.

The controlled VM workflow installs the existing private desktop15 package,
imports the actual pinned trained model and runs the real consensus engine with
a funded hold bound to the installed provider key and compiled runtime/suite.
The verified run performs one admitted model run and a separate model rerun, followed by
the existing ordered cancellation/refund and engine recovery checks. No earned
credit is asserted. Two runs on the same VM are repeatability and integration
evidence, not independently operated validators or public-network evidence.

Run with prepared packages, model/runtime caches, experimental binaries and KVM:

```sh
python3 scripts/test-installer-vms.py noble --package-version '0.2.0~desktop15' --runtime --trained --reference-execution
```

For the ordered v4 path, add `--ordered-reference`; the workflow dispatch input
`ordered_start` selects it by default. The controlled client retains its durable
preparation ticket while the engine commits the exact provider-signed nonce, then
consumes only its verified start grant before execution. The recorded Ubuntu 24.04 run passes actual execution/rerun, refund and restart
with preserved private state; see P02-ordered-execution-installed evidence.

The workflow is `.github/workflows/reference-execution.yml`. It exports only
bounded allowlisted public fixture evidence; temporary engine keys are not copied.
Check the implementation status for the actual run outcome. Public enablement
still requires governed suite/model trust, validator assignment and funding,
claim/dispute transport, cancellation fairness, dependency review, independent
verification and the remaining production gates. Legacy v3 timestamp freshness does not establish causal ordering or reserve funds
against a later cancellation. V4 requires exact locally prepared nonce inclusion
and preserves only the agreed bounded claim window. Neither guarantees payment
without accepted verification and timely claim settlement.
