# Development

## Replay retention and archive recovery — 2026-11-06

`python3 tests/reference-engine.py --scoped-retirement --evidence-dir NEW_DIR`
selects a separate application-8/rules-7 chain and includes terminal-state
retirement, stale funding replay rejection, restart and archive recovery. It
implies the equivalent-quorum and local retention modes. Profile schema 6 selects
rules 7; bootstrap specification schema 5 generates the corresponding genesis.
The operator review/adjudication/challenge and aggregate tools accept an explicit
`--rules 7` prefix; omitted flags keep funding-v2 behavior. Legacy state is not
rewritten. The public prepare-funding helper derives scoped IDs for schema 6 and
includes the pinned registry digest for governed-registry profiles.

See [application archives](public/APPLICATION_ARCHIVES.md) for the local storage
policy and operator commands. Run `python3 tests/reference-engine.py
--equivalent-quorums --retention --evidence-dir NEW_DIR` after building the
consensus adapter binaries, `reference-driver` and `verify-reference-fixture`
examples. The scenario uses four actual controlled loopback validators and a
64-block local window, then checks replay restart, funded history, refund, archive
recovery against successor-header roots, corrupt-input rejection and no overwrite.
It uses synthetic work commitments, not paid model execution or independent peers.

Focused persistence checks are in the public-application reference reservation
tests and finality-verifier verification/work tests. Schema downgrade fixtures
must remove the newer archive/retention tables as well as changing user_version;
otherwise they do not represent an actual old database. Public22 remains frozen
with its original bytes and does not contain this storage increment.

## Public completion work — 2026-11-05

Preserved the existing dirty working tree and installed host services. The old
`.build` VM/engine/runtime fixtures were absent. Rebuilt the pinned consensus engine
with its existing source/toolchain checksums; the binary SHA-256 remains
`348463586476e618b41fa69bfe1c83b9327482d01687a5bf37a741c6aa97d8d3`.
Ubuntu image URLs now use Canonical's `release-YYYYMMDD` archive paths after the
old date-only URLs returned 404; pinned dates and image hashes are unchanged and
match the archived SHA256SUMS. Debian's original URL/hash remains unchanged.

Run `python3 tests/reference-engine.py --equivalent-quorums --evidence-dir NEW_DIR`
for explicit application-7/rules-6 rotation, retirement, durable live-header proofs
and deadline refund. It uses synthetic work commitments, not executed ML or
independent operators. The original flags retain their earlier rule selection.

`python3 tests/desktop-updates.py` verifies real package/signature and unsafe-file
rejection without installation. The installed update service scenario is
`scripts/test-installer-vms.py DIST --package-version VERSION --verified-updates`
with the normal signed base/upgrade fixtures. This separate scenario replaces only
that invocation's offline upgrade subcheck; run the ordinary matrix separately
to retain offline evidence. Its Polkit allow rule and release key exist only in
the disposable guest and do not count as production custody or a human password
dialog assessment. All other installer lifecycle assertions remain enabled.
The fixture supports both Ubuntu 22.04's legacy `.pkla` authority and current
JavaScript Polkit rules. `python3 tests/package-bytecode.py` reproduces stale
timestamp/size caches and checks the package's checked-hash refresh. The installed
scenario independently verifies actual cache headers against packaged source.

Public22's signed-update lifecycle passed on all three supported distributions.
See `docs/public/evidence/completion-20261105-public22-installer-result.json` for
the exact artifact and evidence hashes. The separate public20 rules-6 ten-VM run
completed real paid trained CPU inference and restart (40 reserved, 11 charged,
29 refunded). Offline cache staging does not prove peer model transfer. Neither
campaign establishes independent public operation or the other required source
work. Production custody and independent campaigns are assigned to the peers;
their evidence remains pending. Public22 also passes the Ubuntu 24.04 trained CPU
runtime/GUI cancellation/upgrade/crash-recovery scenario. Rebuild `trained-model.tar`
with the documented root-level filenames, not the model-directory prefix; the
pinned offline verifier rejects the latter layout before activation.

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

For an unsigned source-review candidate built from preserved owner edits, run
`python3 scripts/freeze-public-candidate.py dist/PACKAGE.deb` after packaging.
It verifies the package checksum and every current source file against the
package's canonical source map, then writes a source archive and candidate
manifest alongside the package. Changed source or reused output versions reject.
The manifest retains the dirty flag and explicitly marks production unaccepted.
Freeze before adding the final artifact-hash entry to the status ledger; that
entry then describes the archived snapshot rather than claiming it contains itself.
This workflow supplies neither production signatures nor installer acceptance.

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

### Epoch-capability transport checks

The profile-7 TCP/QUIC discovery checks in `dainet-p2p` are ignored by the general
workspace test command because public-mode discovery includes AutoNAT/UPnP. Build
the test binary with `cargo test -p dainet-p2p --no-run --message-format=json`, then
run that exact binary with `epoch_transport_tests --ignored --nocapture` in a
compatible Linux container using `--network none`. Actual loopback sockets remain
available; outside gateways are inaccessible. The existing Ubuntu 24.04 development
image supports host-built glibc-2.39 test binaries; the older build image does not.
Do not count a libc loader failure or ignored tests as passing transport evidence.

The current CUDA adapter has separate constrained hardware evidence in the public
status ledger. Earlier inventory-only notes above describe their original checks;
installed CUDA broker isolation remains unverified.

## Funded transfer development campaign

Build the current daemon, CLI, consensus tools and the daemon example
`prepare-transfer-fixture`. With the retained pinned CometBFT executable, run
`python3 tests/public-transfer-loopback.py --state .build/NEW_DIRECTORY`. The
optional `--desktop`, `--large` and `--crash-provider-after-receipt` variants
exercise actual source GTK, a 4 MiB session beyond initial grant freshness, and
SIGKILL between receipt persistence and result staging respectively. Use a new
state directory for every run. The desktop variant requires the existing extracted
Xvfb at `.build/xserver/root/usr/bin/Xvfb` and distribution GTK bindings.

The campaign runs four loopback validators and twelve native daemons. All content
is generated storage data and registry votes are synthetic fixtures; this is not
useful ML validation, installed-package, Internet or independent-operator evidence.
It preserves logs, keys and journals in its selected directory, stops its child
processes in cleanup and never edits the installed host service. Binary hashes
in each result identify the exact tested programs. Do not rebuild those programs
while a campaign is running, including its restart phase.

The same preserved loopback harness now has `--custody`, with explicit optional
`--lease-seconds` (default 30) and `--response-seconds` (default 15). Build the
additional daemon example `inspect-custody-review`. This variant checks three
actual timed witness observations, quorum settlement, provider content retention,
no implicit payer download and identical payer outcome after restart. It uses a
new separate custody runtime/suite and positive finite byte-second prices.
Use `--custody --desktop` for actual source GTK review/cancel/confirm/result.
Custody runs separately from the transfer-only large and receipt-crash options.
The source GTK pricing boundary can be checked independently with
`/usr/bin/python3 tests/desktop-resources.py --custody-prices --xvfb .build/xserver/root/usr/bin/Xvfb`.
A command description is not a pass claim; consult the status/evidence ledger.

`--custody --restart-custody-witness` pauses the other three reviewers before
funding, kills the first witness after durable observation but before quorum,
and resumes the peers after restarting that witness. It checks identical saved
observation/admission and final settlement. The result records whether a vote
was already staged at the crash; this is not an invented pre-publication window.
The corrected scenario passes locally, including the pre-vote crash window. It
uses the development Python cryptography package to verify the expected node
key on retired admission archives. The preceding failed live-row assertion is
retained; legitimate terminal retirement must be checked in the signed archive.
