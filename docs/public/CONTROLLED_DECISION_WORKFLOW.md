# Controlled decision workflow

Run `./scripts/test-controlled-decisions.sh` from the repository root. It builds
the shipped review/adjudication aggregation and transaction tools and then runs a
bounded local workflow with a fresh private journal and fresh keys.

The workflow checks:

- separate signer processes for funded committee members;
- exact role-start nonce and signature validation;
- minority, mixed-verdict and malformed-signature rejection;
- accepted and rejected review settlement;
- payer challenge followed by independently signed rejection adjudication;
- create-new transaction artifacts through the shipped operator tools;
- durable journal reopen before and after decisions; and
- provider equivocation blocking review starts and producing a deadline refund.

The script prints
`CONTROLLED_MULTIPROCESS_ACCEPT_REJECT_ADJUDICATION_RESTART_EQUIVOCATION_PASS`
only after all assertions pass. Temporary keys and journals are deleted on a
successful run.

After building a desktop/operator package, run
`python3 scripts/test-packaged-public-candidate.py PACKAGE.deb`. The package
check verifies its checksum/build metadata, exact musl binary hashes, normalized
permissions and desktop Python syntax, then reruns this workflow using the
operator binaries extracted from that exact package. Its separate marker is
`PACKAGED_PUBLIC_OPERATOR_CONTROLLED_WORKFLOW_PASS`. An extracted-package check
is not an installed systemd/GTK check.

This is controlled local cryptographic/application evidence. It deliberately does
not claim installed ML execution, consensus finality, independent operators,
Internet transport, public infrastructure, security review, an observation period,
release-key custody, production deployment or public acceptance. Installed runtime
execution and the daemon's automatic evidence/vote paths have their own checks;
external P07-P18 evidence must still be collected under the public runbooks.
