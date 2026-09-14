# Controlled Linux demonstration

The M10 scenario exercises independent admission, actual local/community inference, funded credits, genuine stage-only storage, pipeline/hybrid generation, provider loss, signed reconciliation, automatic custody repair and conflicting-receipt disputes. Check IMPLEMENTATION_STATUS.md for acceptance evidence.

Use a Linux x86_64 host with Docker, accessible KVM, Python 3.12, enough disk for cloud images/builds and at least 12 GiB available RAM. The script creates four actual systemd VMs; containers only supply the runner. Nothing is installed into the host's system service configuration. The guests have private peer interfaces and temporary overlays. The runner deletes only its own overlays and processes.

## Prepare a fresh checkout

Build the pinned toolchain and VM images using the Dockerfiles in `scripts/`, naming them `dainet-check:1.85.1` and `dainet-vm-test:bookworm`. Run `scripts/check-container.sh` for required source checks. Build the static release binaries for `x86_64-unknown-linux-musl` with the pinned Rust container, and export Cargo metadata as described in DEVELOPMENT.md. Then prepare packages:

```sh
python3 scripts/third-party-notices.py
python3 scripts/build-deb.py --version '0.1.0~m10'
python3 scripts/build-deb.py --version '0.1.0~m10+upgrade'
python3 scripts/prepare-test-release.py
python3 scripts/fetch-test-images.py
```

Wait for the static build to finish before packaging. The test signer is disposable and is not a public release authority. Cloud image URLs and checksums are pinned in `tests/cloud-images.json`; the runner rechecks the image hash.

Create the CPU fixture using an isolated Python 3.12 environment. These commands assume the fixture directories do not already exist; preserve existing user files rather than removing them to rerun preparation.

```sh
python3 -m venv .build/fixture-venv
.build/fixture-venv/bin/pip download --require-hashes --only-binary=:all: -r runtime/python/requirements.lock -d .build/ml-wheels
.build/fixture-venv/bin/pip install --no-index --find-links .build/ml-wheels --require-hashes -r runtime/python/requirements.lock
.build/fixture-venv/bin/python runtime/python/make_fixture.py .build/tiny-gpt2
python3 -c 'import json; from pathlib import Path; Path(".build/tiny-gpt2/expected.json").write_text(json.dumps({"text":"world world world world","tokens":[3,3,3,3]}))'
tar -cf .build/runtime-fixtures.tar -C .build tiny-gpt2 ml-wheels
```

The expected output is the fixed acceptance vector for the project-owned seed-7 fixture. The tests run actual PyTorch inference and compare its result; this file does not supply inference output to the application. No trained model is downloaded or redistributed. The split model is generated independently inside the proposer guest with the packaged `make_fixture.py --pipeline` option, then distributed through the private peer network.

## Run the scenario

```sh
docker run --rm --network host --user "$(id -u):$(id -g)" \
  --device=/dev/kvm --group-add "$(stat -c %g /dev/kvm)" \
  -v "$PWD:/workspace" -w /workspace dainet-vm-test:bookworm \
  python3 scripts/test-network-vms.py --package-version '0.1.0~m10' --milestone m10
```

For actual workflow evidence, run the checked-in `network.yml` through the documented act runner or an appropriately provisioned CI runner. A direct script invocation is useful local evidence but is not described as CI execution.

The scenario initially starts the requester with a local runtime, proves local output, then removes its whole-model weights and stops that runtime before community inference. Two other nodes supply independent validation. The proposer is stopped during community work. Later each pipeline provider unpins and garbage-collects the complete split model, fetches only its assigned stage, and verifies that the other stage's chunks are absent. Pipeline execution must still emit the reference tokens. Hybrid mode fetches only stage 1 onto the requester and starts its runtime. Killing a stage provider must produce explicit bounded failure.

The controlled inference policy allows 180 seconds for a parent job. Cold worker startup is deliberately reported in the pipeline elapsed time. This is not a throughput benchmark, a useful trained-model demo, or a privacy guarantee against participating compute peers.

The separate `installer.yml` workflow tests Ubuntu 22.04, Ubuntu 24.04 and Debian 12 lifecycle behavior, plus real CPU isolation and active-broker upgrade inference on Ubuntu 24.04. Those tests are required in addition to the four-host protocol scenario.


M10 enables custody repair only after the preceding inference/accounting assertions. All four nodes independently opt in for the admitted split-model root. Two replacement peers are initially paused, so only the proposer and one repair peer can establish the first two complete replicas. After an independent storage challenge, the script stops the proposer/custodian, confirms the replacement peers still lack complete copies, and resumes them. It requires new repair bytes, fresh observations and two live copies among the survivors, then checks verified chunk inventory and signed storage-byte receipts. It then restores the proposer and injects a test-only colluding receipt signed on the participants' own machines. All ledgers must retain the conflict and freeze spending. Private keys are never copied between guests.

Build the non-installed adversarial fixture with `cargo build --release --locked --target x86_64-unknown-linux-musl -p dainet-accounting --example adversarial_receipt`. It is not part of the .deb. Final M10 acceptance requires running the workflow twice; each invocation creates clean guests and identities. The resulting balances and logs are test evidence, not a public network or monetary asset.
