#!/bin/sh
# Uses only this checkout; no privileged container or host daemon installation.
set -eu
cd "$(dirname "$0")/.."
mkdir -p .build/cargo
docker build --network=host --file scripts/Dockerfile.check --tag dainet-check:1.85.1 scripts
exec docker run --rm --user "$(id -u):$(id -g)" \
    --env CARGO_HOME=/workspace/.build/cargo \
    --volume "$PWD:/workspace" --workdir /workspace \
    dainet-check:1.85.1 ./scripts/check.sh
