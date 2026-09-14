#!/usr/bin/python3
"""Real funded SmolLM2 broker execution in the disposable trained-runtime VM.

Run after trained-runtime-guest.py, as root in that VM only. All consensus keys
are independently generated temporary fixtures. This is local integration
proof, not independent operators, public admission, work rewards or production.
"""
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import select
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time

ROOT = Path('/tmp/dainet-test')
OUTPUT = ROOT / 'reference-execution-evidence'
assert sys.argv[1:] in ([], ['--ordered-start'], ['--signed-start']), 'unsupported guest test arguments'
ORDERED = bool(sys.argv[1:])
SIGNED = sys.argv[1:] == ['--signed-start']
RUNTIME_MARKER = ('REAL_ENGINE_LOCAL_NONCE_ACTUAL_REFERENCE_EXECUTION_AND_RERUN_PASS' if ORDERED else 'REAL_ENGINE_FUNDED_REFERENCE_EXECUTION_AND_INDEPENDENT_RERUN_PASS')
MAX_FILE_BYTES = 2 * 1024 * 1024
MAX_TOTAL_BYTES = 16 * 1024 * 1024


def cli(*args):
    result = subprocess.run(['dainet', *args], capture_output=True, check=True, timeout=20)
    assert len(result.stdout) <= MAX_FILE_BYTES, 'oversized CLI response'
    return json.loads(result.stdout)


def management(operation):
    value = cli('management', operation)
    assert value['ok'], value
    return value['result']


def private_credit_state():
    state = management('credits')
    # Observation time is volatile; entitlement and journal fields must not change.
    return {key: value for key, value in state.items() if key != 'observed_at'}


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').digest()


def bounded_run(argv, log_path, timeout):
    """Bound output, wall time and child-process lifetime without touching services."""
    process = subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               start_new_session=True)
    size = 0
    succeeded = False
    deadline = time.monotonic() + timeout
    try:
        with log_path.open('xb') as log:
            while True:
                assert time.monotonic() < deadline, 'reference harness deadline exceeded'
                ready, _, _ = select.select([process.stdout], [], [], 0.2)
                if not ready:
                    continue
                chunk = os.read(process.stdout.fileno(), 65536)
                if not chunk:
                    break
                size += len(chunk)
                assert size <= MAX_FILE_BYTES, 'reference harness output exceeded bound'
                log.write(chunk)
                sys.stdout.buffer.write(chunk)
                sys.stdout.buffer.flush()
        assert process.wait(timeout=max(1, deadline - time.monotonic())) == 0, 'reference harness failed'
        succeeded = True
    finally:
        if not succeeded:
            # Kill only this fresh process group, including children whose parent
            # already exited but left the output pipe open.
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                pass
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            process.wait(timeout=5)
        process.stdout.close()
    return log_path.read_text()


def public_evidence(source, destination):
    """Export known public outputs only, never recursively copy consensus homes."""
    names = {'funded-work.json', 'signed-headers.json', 'result.json'}
    if ORDERED: names.update({'funded-before-start.json', 'start-client.log', 'start-client-result.json'})
    names.update(f'{kind}-{index}.log' for kind in ('engine', 'app') for index in range(5))
    total = 0
    copied = []
    for path in sorted(source.iterdir()):
        assert path.name in names, f'unreviewed evidence output: {path.name}'
        info = path.lstat()
        assert stat.S_ISREG(info.st_mode) and not path.is_symlink(), 'nonregular evidence output'
        assert info.st_size <= MAX_FILE_BYTES, f'evidence too large: {path.name}'
        total += info.st_size
        assert total <= MAX_TOTAL_BYTES, 'aggregate evidence size exceeded'
        raw = path.read_bytes()
        # Known test inputs have public fixed prompts. Reject common private-key
        # serialization markers instead of exporting a newly introduced secret.
        for marker in (b'PRIVATE KEY-----', b'"priv_key"', b'"private_key"', b'"api_token"', b'"bearer_token"'):
            assert marker not in raw, f'secret-shaped field in evidence: {path.name}'
        if path.suffix == '.json':
            json.loads(raw)
        target = destination / path.name
        with target.open('xb') as output:
            output.write(raw)
        target.chmod(0o644)
        copied.append(path.name)
    assert {'funded-work.json', 'signed-headers.json', 'result.json'} <= set(copied), copied
    return copied


def main():
    assert os.geteuid() == 0, 'disposable VM root required'
    assert ROOT.is_dir() and not ROOT.is_symlink(), 'missing disposable VM test root'
    assert not OUTPUT.exists(), 'preserve previous execution evidence; use a clean VM'
    node = pwd.getpwnam('dainet')
    binaries = {name: ROOT / name for name in (
        'dainet-consensus-adapter', 'governance-driver', 'verify-engine-fixture',
        'verify-work-fixture', 'execute-funded-fixture', 'prepare-start-client', 'cometbft-v0.38.25')}
    for name, path in binaries.items():
        assert path.is_file() and not path.is_symlink() and os.access(path, os.X_OK), name
    for name in ('consensus-engine.py', 'consensus_links.py'):
        assert (ROOT / name).is_file() and not (ROOT / name).is_symlink(), name
    identity = Path('/var/lib/dainet/identity.key')
    config = Path('/etc/dainet/config.toml')
    identity_before, config_before = digest(identity), digest(config)
    credits_before = private_credit_state()
    assert credits_before['report'] is None and credits_before['public_account'] is None, credits_before
    state = management('snapshot')
    assert not state['sharing'], 'trained VM must retain private/local configuration'
    candidates = []
    assert isinstance(state['models'], list) and len(state['models']) <= 64
    for root in state['models']:
        assert re.fullmatch(r'blake3:[0-9a-f]{64}', root), 'invalid local model root'
        model = cli('model', 'inspect', root)
        if model['runtime'] == 'smollm2-135m-instruct-v1':
            candidates.append(root)
    assert len(candidates) == 1, f'expected one installed trained reference model, found {len(candidates)}'
    model_root = candidates[0]
    work = Path(tempfile.mkdtemp(prefix='dainet-reference-guest-'))
    # Root owns the spec and parent. dainet may traverse/read, but cannot replace
    # them; only the explicitly assigned evidence directory is writable.
    work.chmod(0o711)
    evidence = work / 'evidence'
    evidence.mkdir(mode=0o700)
    os.chown(evidence, node.pw_uid, node.pw_gid)
    try:
        spec_run = subprocess.run(['runuser', '-u', 'dainet', '--',
                                   str(binaries['execute-funded-fixture']), '--spec', model_root],
                                  capture_output=True, check=True, timeout=30)
        assert 0 < len(spec_run.stdout) <= 16_384, 'work specification bound'
        spec = json.loads(spec_run.stdout)
        assert set(spec) == {'provider', 'model', 'runtime', 'suite', 'prompt'}, spec.keys()
        assert spec['prompt'] == 'What is the capital of France?', 'unexpected public test prompt'
        # The example binds these commitments to the actual installed artifacts
        # and node key. Do not substitute generated provider identities here.
        assert all(spec[field] for field in ('provider', 'model', 'runtime', 'suite'))
        spec_path = work / 'work-spec.json'
        spec_path.write_text(json.dumps(spec, sort_keys=True) + '\n')
        spec_path.chmod(0o644)
        argv = ['runuser', '-u', 'dainet', '--', 'env',
                f'DAINET_ENGINE_WORK_SPEC={spec_path}', '/usr/bin/python3',
                str(ROOT / 'consensus-engine.py'), '--combined',
                '--engine', str(binaries['cometbft-v0.38.25']),
                '--adapter', str(binaries['dainet-consensus-adapter']),
                '--driver', str(binaries['governance-driver']),
                '--verifier', str(binaries['verify-engine-fixture']),
                '--evidence', str(evidence)]
        if ORDERED:
            argv += ['--ordered-start', '--start-client', str(binaries['prepare-start-client']), '--start-client-execute']
            if SIGNED: argv += ['--client-signs-start']
        else:
            argv += ['--runtime-verifier', str(binaries['execute-funded-fixture'])]
        output_log = work / 'harness.log'
        text = bounded_run(argv, output_log, timeout=480)
        if SIGNED: assert 'REAL_ENGINE_CLIENT_SIGNED_START_SEQUENCE_RESERVATION_PASS' in text
        for marker in (RUNTIME_MARKER, 'REAL_COMET_CONCURRENT_SPEND_REPLAY_AND_ORDERED_REFUND_PASS',
                       'REAL_COMET_APPLICATION_AND_ENGINE_RESTART_PASS'):
            assert marker in text, f'missing actual execution gate: {marker}'
        assert digest(identity) == identity_before, 'installed identity changed'
        assert digest(config) == config_before, 'installed configuration changed'
        assert private_credit_state() == credits_before, 'private credit state changed'
        after = management('snapshot')
        assert not after['sharing'] and after['models'] == state['models'], 'installed model or sharing policy changed'
        assert cli('node', 'status', '--json')['healthy'], 'node unhealthy after execution'
        OUTPUT.mkdir(mode=0o755)
        copied = public_evidence(evidence, OUTPUT)
        raw_log = output_log.read_bytes()
        for marker in (b'PRIVATE KEY-----', b'"priv_key"', b'"private_key"', b'"api_token"', b'"bearer_token"'):
            assert marker not in raw_log, 'secret-shaped field in harness output'
        shutil.copyfile(output_log, OUTPUT / 'harness.log')
        (OUTPUT / 'harness.log').chmod(0o644)
        (OUTPUT / 'guest-result.json').write_text(json.dumps({
            'scope': 'disposable Ubuntu 24.04 VM; controlled loopback consensus and actual installed CPU broker',
            'model_root': model_root, 'public_network_evidence': False,
            'ordered_local_nonce': ORDERED,
            'client_signed_start': SIGNED,
            'independent_operator_evidence': False, 'work_rewards_issued': False,
            'installed_identity_preserved': True, 'installed_config_preserved': True,
            'private_credit_state_preserved': True, 'evidence_files': copied,
            'runtime_marker': RUNTIME_MARKER,
        }, indent=2) + '\n')
        print('TRAINED_INSTALLED_FINALIZED_HOLD_ACTUAL_EXECUTION_RERUN_NO_PRIVATE_CREDIT_MUTATION_PASS', flush=True)
    finally:
        # These hashes are checked even when the harness fails. No restoration or
        # mutation of installed state can make a failing preservation gate pass.
        try:
            assert digest(identity) == identity_before, 'installed identity changed'
            assert digest(config) == config_before, 'installed configuration changed'
            assert private_credit_state() == credits_before, 'private credit state changed'
        finally:
            shutil.rmtree(work)


if __name__ == '__main__':
    main()
