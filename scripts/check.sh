#!/bin/sh
# Required M0 checks. No synthetic networking/inference tests.
set -eu
cd "$(dirname "$0")/.."
for file in docs/PROJECT_CONTRACT.md docs/IMPLEMENTATION_STATUS.md docs/DECISIONS.md docs/DEVELOPMENT.md docs/THREAT_MODEL.md AGENTS.md; do
    test -s "$file"
done
cargo fmt --all -- --check
cargo build --workspace --locked
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
./scripts/test-controlled-decisions.sh
cargo run --quiet --locked --bin dainet -- --version
cargo run --quiet --locked --bin dainetd -- --version
python3 -m py_compile scripts/validate-public-testnet-evidence.py

if [ "$(id -u)" -eq 0 ]; then
    runuser -u nobody -- python3 tests/identity-smoke.py
else
    python3 tests/identity-smoke.py
fi
if [ "$(id -u)" -eq 0 ]; then
    runuser -u nobody -- python3 tests/discovery-smoke.py
else
    python3 tests/discovery-smoke.py
fi

if [ "$(id -u)" -eq 0 ]; then
    runuser -u nobody -- python3 tests/discovery-smoke.py --quic
else
    python3 tests/discovery-smoke.py --quic
fi

if [ "$(id -u)" -eq 0 ]; then
    runuser -u nobody -- python3 tests/store-smoke.py
else
    python3 tests/store-smoke.py
fi

python3 tests/runtime-config.py

if [ "$(id -u)" -eq 0 ]; then
    runuser -u nobody -- python3 tests/management-smoke.py
else
    python3 tests/management-smoke.py
fi
