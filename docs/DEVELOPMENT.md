# Development

Environment inspected 2026-09-12:

- Repository: `/home/abn/decentralized-ai-network`; initially empty, Git initialized locally.
- Host: Ubuntu 24.04.3 LTS, x86_64, Linux 7.0.0-31-generic.
- Git: 2.43.0; Docker Engine: 29.1.5.
- Python 3, dpkg-deb, and systemd-run are available. ML dependencies are not installed.
- No host cargo, rustc, rustup, or existing Rust toolchain was found.
- No ancestor AGENTS.md or existing license was found.
- Rust baseline: 1.85.1, edition 2021; container `rust:1.85.1-bookworm`.
- No protocol schemas, persistent identity, data formats, or runtime adapter selected yet.

Run `./scripts/check-container.sh` from the checkout using Docker. It builds as the invoking user, mounts only this checkout, and keeps artifacts under target/ and .build/. It does not install a system service. A native Rust setup can run `./scripts/check.sh` directly.

The development image is built by `scripts/Dockerfile.check`. Its base is pinned to
`sha256:e51d0265072d2d9d5d320f6a44dde6b9ef13653b035098febd68cce8fa7c0bc4`.
The official base omits rustfmt and Clippy, so they are installed explicitly before checks.
The image build uses host networking for toolchain downloads because this host's default
container network timed out reaching static.rust-lang.org. Test execution uses the
default container network and the invoking user; no host service is changed.

The checked-in lockfile keeps dependency resolution fixed. M0 has no third-party dependencies. Required checks are formatting, clean build, Clippy with warnings denied, contract-file presence, and execution of both version commands. No low-value unit tests are added for version printing.

The CI workflow additionally requires LICENSE (Apache-2.0). The actual workflow can be executed through act 0.2.80 without a hosted remote. A plain local check-script run is still not CI evidence.

M1 will produce the first host .deb. The development container is not an installer test or a supported host installation. Ubuntu 22.04, Ubuntu 24.04, and Debian 12 still require actual systemd installation/lifecycle validation.

## M1 release and VM verification

The development toolchain now includes the musl target and musl-tools. Build the static binaries in the container, export `cargo metadata --locked --format-version 1 --filter-platform x86_64-unknown-linux-musl` to `.build/cargo-metadata.json`, run `scripts/third-party-notices.py`, and build the package with `scripts/build-deb.py`. Build a second fixture with `--version '0.1.0~m3+upgrade'`; this is a package-lifecycle fixture, not a second software implementation.

Run `scripts/prepare-test-release.py` to generate disposable test signatures and `scripts/fetch-test-images.py` to fetch pinned images. The trusted test key remains under .build, excluded from Git and production release artifacts. VM tests verify the image hash on every run. Images come from Canonical's minimal cloud image archives and Debian's immutable cloud archive; exact URLs and hashes are in tests/cloud-images.json.

Build `scripts/Dockerfile.vm` as `dainet-vm-test:bookworm`. Tests use actual QEMU/KVM guests with systemd and destroy only generated guest overlays. The host needs Docker and accessible /dev/kvm. When running the container unprivileged, pass the KVM device GID as a supplementary group. No host systemd service or driver is changed.

For a public desktop/operator candidate, pass both `--desktop` and
`--public-operator-tools` to `scripts/build-deb.py`, then run
`python3 scripts/test-packaged-public-candidate.py PACKAGE.deb`. This checks the
exact extracted static/operator binaries and reruns the controlled decision flow;
it does not replace the VM/systemd gate. `scripts/test-installer-vms.py` accepts
`--test-keyring PATH` for a disposable candidate key without overwriting the
retained fixture key and reports missing QEMU/cloud-image utilities before creating
a guest.

The project VM runner image contains the QEMU/cloud-image utilities even when the
host PATH does not. Run it with `/dev/kvm`, the device GID and the checkout bind,
for example:

```sh
docker run --rm --device /dev/kvm --group-add "$(stat -c %g /dev/kvm)" \
  --network host -v "$PWD:/workspace" -w /workspace dainet-vm-test:bookworm \
  python3 scripts/test-installer-vms.py noble --package-version '0.2.0~public1' \
  --test-keyring .build/public1-test-release.gpg
```

This is a controlled local VM gate, not hosted CI or public/independent evidence.

The manual installer CI workflow consumes the locally built signed fixtures in dist/ and verified images/keyring in .build/. It deliberately requires a provisioned runner rather than pretending these large VM prerequisites exist on every runner. Execute that exact workflow with act 0.2.89 and --bind so it sees the prepared fixtures:

```sh
.build/tools/act workflow_dispatch -W .github/workflows/installer.yml --bind --network host --pull=false -P self-hosted=dainet-vm-test:bookworm --input package_version=0.1.0~m3
```

The workflow re-verifies images, signatures and package hashes and runs the full guest installer test. It does not substitute a Docker service process for systemd. A separate foundation workflow compiles, formats, lints and tests the current source. act 0.2.80 was used for initial M0 evidence only and replaced after its update check reported security advisories; subsequent runs use checksum-verified 0.2.89.

M4 adds `tests/store-smoke.py` to the required workflow. It uses only generated integrity bytes, without downloading model weights or executing inference. `docs/MODEL_STORE.md` documents the store CLI, quota limits and import format. The check runner remains the pinned Rust container; no host Rust installation is required.

### M5 runtime gate fixtures

The runtime gate uses the project-generated untrained two-layer GPT-2 model, its reference token IDs, and a hash-verified CPython 3.12 CPU wheelhouse in `.build/runtime-fixtures.tar` (`tiny-gpt2/` and `ml-wheels/`). Generate the model with `runtime/python/make_fixture.py` using the pinned environment, and download wheels with `pip download --require-hashes --only-binary=:all: -r runtime/python/requirements.lock`. Never substitute mocked inference for this gate. Run `scripts/test-installer-vms.py noble --package-version '0.1.0~m5' --runtime` inside the documented KVM runner. The installer workflow now includes this job alongside the three-distribution package lifecycle matrix. Fixture weights are generated locally; the wheel hashes and upstream URLs are locked. CPU evidence does not validate CUDA execution.

### Controlled four-host gate

Desktop candidates include GTK/Polkit distribution dependencies. The per-guest
signed-package installation fixture budget is 300 seconds (previously 180 for
the daemon-only bundle). Provisioning from distribution mirrors is separate from
peer discovery, inference, reservation and failover deadlines. Avoid running
the four-host setup concurrently with the installer matrix when validating a
desktop candidate; the first desktop5 attempt exceeded the old install budget
while unpacking GUI dependencies, before protocol execution. Preserve that
attempt's evidence and rerun the required scenario from fresh guests.

`network.yml` runs `scripts/test-network-vms.py` on the same provisioned KVM runner and signed candidate artifacts. Four clean Ubuntu 24.04 guests receive independent identities and pinned offline CPU runtimes. Their second interfaces use an isolated Ethernet hub bound to host loopback; this needs no host bridge, firewall edits or public listener. The first QEMU user-network interface supplies package installation and SSH control only. All model and registry exchanges use the guests' private peer interfaces. The runner cleans up its own QEMU processes and ephemeral disks in `finally`. This gate is separate from the three-distribution installer lifecycle matrix.

### M9 accounting gate

Build the test-only static helper with `cargo build --release --locked --target x86_64-unknown-linux-musl -p dainet-accounting --example adversarial_receipt` before running the M9 four-host workflow. It is copied only into disposable guests and is not part of the .deb. The helper creates a deliberately conflicting provider statement and obtains the second signature on the requester guest; private keys never leave their own guest. The production ledger must retain the conflict and disable spending. The funded M9 scenario first rewards actual independent validation, then has the requester earn sixteen units by serving real inference before it requests remote work.

### M10 release checks

`python3 scripts/release-check.py` checks tracked-source credential/artifact hygiene without printing matching values. This is a bounded pattern scan, not exhaustive secret detection. Audit locked Rust dependencies with `cargo-audit 0.22.2` and preserve the database revision/date. The older 0.21.2 parser cannot read current CVSS 4 records. Version 0.22.2 requires Rust 1.88 if built from source ([upstream manifest](https://raw.githubusercontent.com/rustsec/rustsec/main/cargo-audit/Cargo.toml)); a separately verified upstream release binary can audit the application's unchanged Rust 1.85.1 build. Run `cargo-audit audit --json` and retain findings. See SECURITY_REVIEW.md for the checked release digest and exposure analysis.

M10 uses the four-host workflow twice with freshly created guests, in addition to source and installer/runtime CI. The custody test checks actual sample bytes, autonomous peer repair after a custodian disappears, bounded replica targets and immutable signed accounting. See DEMO.md for setup and the non-installed adversarial test helper.

Audit the Python lockfile separately with `pip-audit -r runtime/python/requirements.lock --no-deps --disable-pip --format json`. Review advisory reachability against the fixed adapter; never describe a nonzero advisory result as a clean audit. The model-config security test is `python3 tests/runtime-config.py` and the release report records any retained advisories.

## Public desktop foundation — 2026-09-13

Existing Docker Rust 1.85.1 build tools remain in use. Host Python 3.12 with system GTK 3/PyGObject is available. For local desktop integration, Ubuntu xvfb 2:21.1.12-1ubuntu1.6 was downloaded with apt's package metadata and extracted under .build/xserver; no host package install occurred. Run `python3 tests/desktop-smoke.py "$PWD/.build/xserver/root/usr/bin/Xvfb"` after building debug CLI/daemon. The test uses its own X display, private node directories and no public peer connection. Its image is .build/desktop-candidate.png.

`tests/management-smoke.py` is part of the required source checks. It runs as an ordinary user against an actual daemon, exercises expected-revision rejection and preserves node identity across an applied configuration restart. Desktop1 package lifecycle, installed-helper authorization rejection and real inference/cancellation evidence are recorded in docs/public/evidence. Desktop2 adds `tests/desktop-installed-guest.py` to each installer VM: an ordinary user launches the installed GTK code on a private Xvfb display, controls an actual isolated daemon and confirms pause-on-close. Xvfb/xauth are test dependencies inside disposable VMs only. This does not replace a positive system-node graphical authorization/onboarding test.

Desktop runtime setup testing: `tests/desktop-setup-guest.py` exercises the installed separate setup helper and actual transient service in the runtime VM. The test supplies an administrator-owned pip fixture index containing the existing hash-verified wheels; the GUI cannot set this path. It forces a competing-lock failure, retries, checks duplicate/unauthorized requests, closes the helper while setup continues, repairs an incomplete marker and then runs the normal actual-inference gate. Regenerate `runtime/python/CPU_NOTICES.txt` with `scripts/runtime-notices.py` from `.build/ml-wheels` after CPU lock changes. The generator verifies cached wheel hashes before extracting upstream license text.


### Trained CPU candidate fixture

The installer workflow runtime job now includes a separate 4 GiB Ubuntu 24.04
trained-model test (the reference pipeline guests remain 2 GiB). Prepare its
external public model fixture without changing the original runtime archive:

```sh
python3 runtime/python/fetch_model.py "$PWD/.build/smollm2-135m"
tar -cf .build/trained-model.tar -C .build/smollm2-135m config.json model.safetensors tokenizer.json tokenizer_config.json README.md
.build/ml/bin/python3 tests/trained-reference.py .build/smollm2-135m
```

The ML environment for the reference comparison must use the pinned CPU lock.
The VM verifies the same hashes before importing. Its scoped temporary Polkit
rule permits only tester's management/catalog actions, exercising the real
installed GUI, pkexec and helper; it is never shipped with the package. This is
positive policy-authorization evidence, not a human password-dialog usability
assessment. The test removes the rule and shuts down the disposable guest.


The actual HTTP-resume check (ordinary user, a new private test directory) is:

```sh
python3 tests/catalog-download.py "$PWD/.build/catalog-download-fresh"
```

It stops after the first 5 MiB of weights, checks unpublished partial state, then
resumes and verifies the complete pinned download. Run it outside VM package
provisioning to avoid competing with the distribution mirrors. It is local
upstream-integration evidence, distinct from the offline installed-GUI gate.
The desktop9 VM artifacts use `.build/test-signing-desktop7` and the matching
exported `.build/test-release.gpg`; the previous one-day test key expired. Do not
reuse or label either disposable test key as a public production signing key.

## Desktop operations and runtime handoff — 2026-09-13

`tests/desktop-operations.py` exercises real private peers, persistent local bans,
stale review and terminal-job inspection. It runs within the local and installed
GTK gates. Its child application is NON_UNIQUE to avoid forwarding activation to
the waiting parent test; shipped single-instance behavior is unchanged.
`tests/trained-desktop-guest.py` also cancels actual inference from Activity and
immediately starts another inference. This exposed the broker cleanup handoff
race fixed in dc76105; the final desktop11 installed workflow passed.

For the actual source workflow with a bind-mounted checkout owned by the host
user, scope Git's ownership exception to that checkout in the test container:

```sh
.build/tools/act workflow_dispatch -W .github/workflows/ci.yml --bind --network host --pull=false -P ubuntu-24.04=dainet-check:1.85.1 --env CARGO_HOME=/home/abn/decentralized-ai-network/.build/cargo --env GIT_CONFIG_COUNT=1 --env GIT_CONFIG_KEY_0=safe.directory --env GIT_CONFIG_VALUE_0=/home/abn/decentralized-ai-network
```

Adjust the two absolute paths for another checkout. This does not change global
Git configuration. Finish both package builds, their signatures and verification
before starting the installer workflow; provisioning an incomplete upgrade
fixture fails before any app test can run. Desktop11 uses the same documented
disposable development key as desktop9. Run the four-host workflow after the
installer workflow completes to avoid competing distribution downloads.
## Draft public governance application

`crates/governance` uses the existing pinned Rust 1.85.1 toolchain and existing
locked dependencies; it adds no downloaded consensus engine. Run
`cargo test --locked -p dainet-governance` for focused authenticated governance
and SQLite recovery checks. The required source workflow includes the crate
through its existing workspace build/test/lint commands. Test keys and journals
are generated in private temporary directories; they do not use installed node
keys, balances, models or services. See `docs/public/GOVERNANCE_APPLICATION.md`
for the draft application and its missing public-authority integration.

### Public finality integration toolchain

The Rust 1.85.1 build now includes pinned tendermint-proto, tendermint and
tendermint-light-client-verifier 0.40.4; existing time 0.3.44 remains locked for
MSRV compatibility. Local experimental CometBFT 0.38.25 is built from commit
baaa61e6398fa71349f7a1e7f5d3eb17711a584b using checksum-verified Go 1.26.8.
Use scripts/build-consensus-engine.py and tests/consensus-engine.py as described
in public/CONSENSUS_ADAPTER.md. These do not install or change the host service.
Real hardware inspection observed NVIDIA GeForce GTX 1650 Ti, 4 GiB, driver
595.84; this is inventory evidence only. The installed starter remains CPU-only.
