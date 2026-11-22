#!/bin/sh
# Direct constrained hardware evidence, not installed broker/public acceptance.
set -eu
cd "$(dirname "$0")/.."
cuda_test_root=$(pwd -P)
cuda_test_venv=$(realpath "${1:?Supply the separate pinned CUDA virtual environment}")
shift
cuda_test_ram=${DAINET_CUDA_TEST_RAM_GIB:-4}
case "$cuda_test_ram" in 2|4) ;; *) echo 'Test RAM must be 2 or 4 GiB.' >&2; exit 2 ;; esac
cuda_test_device=${DAINET_CUDA_TEST_DEVICE:-0}
case "$cuda_test_device" in 0|1|2|3|4|5|6|7) ;; *) echo 'Select an explicit test GPU index 0 through 7.' >&2; exit 2 ;; esac
test -x "$cuda_test_venv/bin/python3"
test -f "$cuda_test_root/.build/smollm2-135m/model.safetensors"
docker image inspect dainet-gpu-probe:cuda12.8 --format '{{.Id}}'
exec docker run --rm --init --name "dainet-trained-cuda-check-$$" \
    --network none --gpus "device=$cuda_test_device" --cap-drop ALL \
    --security-opt no-new-privileges --read-only --user "$(id -u):$(id -g)" \
    --cpus 2 --memory "${cuda_test_ram}g" --memory-swap "${cuda_test_ram}g" --pids-limit 128 \
    --tmpfs /tmp:rw,nosuid,nodev,size=128m --env HOME=/tmp \
    --env OPENBLAS_NUM_THREADS=1 --env OMP_NUM_THREADS=2 \
    --volume "$cuda_test_venv:$cuda_test_venv:ro" \
    --volume "$cuda_test_root/.build/smollm2-135m:/model:ro" \
    --volume "$cuda_test_root/tests/trained-cuda-reference.py:/work/tests/trained-cuda-reference.py:ro" \
    --volume "$cuda_test_root/runtime/python:/work/runtime/python:ro" \
    dainet-gpu-probe:cuda12.8 timeout --signal=TERM --kill-after=10s 240s \
    "$cuda_test_venv/bin/python3" /work/tests/trained-cuda-reference.py /model "$@"
