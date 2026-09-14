# M0 local verification — 2026-09-12

Scope: local foundation checks only. This is not a CI run or milestone acceptance.

`./scripts/check-container.sh` exited 0 using Rust 1.85.1 and the pinned development image:

```text
cargo fmt --all -- --check: passed
cargo build --workspace --locked: passed
cargo clippy --workspace --all-targets --locked -- -D warnings: passed
dainet 0.1.0-dev (M0 development skeleton)
dainetd 0.1.0-dev (M0 development skeleton)
```

Both binaries were also executed directly on the Ubuntu 24.04.3 host and printed the same version output. `sh -n scripts/check.sh scripts/check-container.sh` passed. There are no security/accounting functions to unit-test at M0 and no unit-test count is claimed.

The initial build compiled both crates from an empty target directory. A first attempt at the full checks failed while refreshing toolchain metadata over Docker's default network. The corrected container recipe explicitly installs the missing rustfmt and Clippy components using host networking during image build; the final complete check run passed. This setup does not install packages or services on the host.

Outstanding acceptance conditions:

- Project owner has not selected a license; LICENSE and Cargo license metadata remain absent.
- No Git remote or CI runner is configured. The checked-in CI workflow has not run and intentionally requires LICENSE.
- M1 installer and all subsequent milestones have not started.
