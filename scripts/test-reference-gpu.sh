#!/bin/sh
# Local GPU measurement, not an installed/public runtime authorization.
set -eu
cd "$(dirname "$0")/.."
probe_root=$(pwd -P)
probe_ram=${DAINET_GPU_PROBE_RAM_GIB:-4}
case "$probe_ram" in 2|3|4) ;; *) echo 'Probe RAM must be 2, 3 or 4 GiB.' >&2; exit 2 ;; esac
test -x "$probe_root/.build/gpu-probe/bin/python"
test -f "$probe_root/.build/smollm2-135m/model.safetensors"
# Image includes only Python and the pinned CUDA base; dependencies stay in the
# separate hash-checked venv. No identity, credit journal or host home is mounted.
git log -1 --format='source_commit=%H'
sha256sum tests/reference-gpu-probe.py runtime/python/smollm.py runtime/python/requirements-cuda.lock scripts/Dockerfile.gpu-probe scripts/test-reference-gpu.sh
docker image inspect dainet-gpu-probe:cuda12.8 --format '{{.Id}}'
exec docker run --rm --init --name "dainet-reference-gpu-probe-$$" \
    --network none --gpus device=0 --cap-drop ALL \
    --security-opt no-new-privileges --read-only --user "$(id -u):$(id -g)" \
    --cpus 4 --memory "${probe_ram}g" --memory-swap "${probe_ram}g" --pids-limit 128 \
    --tmpfs /tmp:rw,nosuid,nodev,size=512m --env HOME=/tmp \
    --volume "$probe_root/.build/gpu-probe:$probe_root/.build/gpu-probe:ro" \
    --volume "$probe_root/.build/smollm2-135m:/model:ro" \
    --volume "$probe_root/tests/reference-gpu-probe.py:/work/tests/reference-gpu-probe.py:ro" \
    --volume "$probe_root/runtime/python:/work/runtime/python:ro" \
    dainet-gpu-probe:cuda12.8 timeout --signal=TERM --kill-after=10s 180s \
    "$probe_root/.build/gpu-probe/bin/python" /work/tests/reference-gpu-probe.py /model "$@"
