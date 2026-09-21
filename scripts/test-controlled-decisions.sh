#!/bin/sh
set -eu

# Builds the shipped operator tools, then exercises distinct signer processes,
# authoritative aggregation, transaction construction and durable application
# replay. This is controlled local source evidence, not external acceptance.
cargo build --locked -p dainet-reference-execution --bins --example controlled-decision-workflow
cargo run --locked -p dainet-reference-execution --example controlled-decision-workflow
