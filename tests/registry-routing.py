#!/usr/bin/env python3
"""Focused real-daemon CLI policy selection and exact-scope P2P history transport.

Private loopback processes and a non-executable storage manifest; this does not
exercise governed finality, model validation, paid ML or independent operators.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent
CLI = ROOT / 'target/debug/dainet'
DAEMON = ROOT / 'target/debug/dainetd'
assert os.geteuid() != 0

with tempfile.TemporaryDirectory(prefix='dn-registry-') as directory:
    folder = Path(directory)
    nodes = {}
    processes = []

    def command(node, *args):
        return [str(CLI), '--config', str(nodes[node]['config']), *args]

    def run(node, *args):
        result = subprocess.run(command(node, *args), capture_output=True, text=True, timeout=20)
        if result.returncode:
            raise AssertionError(result.stderr)
        return json.loads(result.stdout)

    def wait(predicate, reason):
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            try:
                if predicate():
                    return
            except (AssertionError, KeyError, FileNotFoundError):
                pass
            time.sleep(.1)
        raise AssertionError(reason)

    def start(node):
        log = (folder / (node + '.log')).open('ab')
        process = subprocess.Popen([str(DAEMON), '--config', str(nodes[node]['config'])], stdout=log, stderr=log)
        processes.append((process, log))
        wait(lambda: run(node, 'network', 'status')['listeners'], 'daemon startup')

    try:
        for node in ['proposer', 'reader', 'validator']:
            home = folder / node
            home.mkdir(mode=0o700)
            config = home / 'config.toml'
            env = dict(os.environ, XDG_DATA_HOME=str(home / 'data'), XDG_CACHE_HOME=str(home / 'cache'), XDG_RUNTIME_DIR=str(home / 'run'))
            subprocess.run([str(CLI), '--config', str(config), 'init', '--user'], env=env, check=True, stdout=subprocess.DEVNULL, timeout=10)
            nodes[node] = {'config': config}
            nodes[node].update(run(node, 'identity', 'show', '--json'))
        identities = [node['node_id'] for node in nodes.values()]
        for node in ['proposer', 'reader']:
            bootstrap = [] if node == 'proposer' else [run('proposer', 'network', 'status')['listeners'][0] + '/p2p/' + nodes['proposer']['peer_id']]
            with nodes[node]['config'].open('a') as output:
                output.write('\n[network]\nserve_storage=true\nlisten=["/ip4/127.0.0.1/tcp/0"]\nallowlist=' + json.dumps(identities) + '\nbootstrap=' + json.dumps(bootstrap) + '\n')
                output.write('\n[registry]\nnetwork="routing-test"\nquorum=2\nallow_validation=false\nproposers=' + json.dumps([identities[0]]) + '\nvalidators=' + json.dumps(identities[1:]) + '\n')
            start(node)
        wait(lambda: any(peer['peer_id'] == nodes['proposer']['peer_id'] and peer['connected'] and peer['signed_record_fresh'] for peer in run('reader', 'network', 'status')['peers']), 'authenticated loopback peer')
        source = folder / 'source'
        source.mkdir()
        (source / 'weights.safetensors').write_bytes(b'non-executable registry transport fixture')
        spec = {'version': 1, 'name': 'registry-routing-fixture', 'model_version': '1', 'source': 'project-generated routing fixture', 'author': 'dainet', 'license': 'Apache-2.0', 'architecture': 'fixture', 'task': 'storage-integrity', 'quantization': 'none', 'runtime': 'none', 'runtime_version': '1', 'strategies': ['whole'], 'tested_compatibility': 'not executable', 'validation_suite': 'store-smoke-v1', 'chunk_size': 131072, 'weight_format': 'safetensors', 'artifacts': [{'path': 'weights.safetensors'}]}
        specfile = folder / 'spec.json'
        specfile.write_text(json.dumps(spec))
        root = run('proposer', 'model', 'import', str(specfile), str(source))['root']
        # Give the CLI a different valid startup policy. The running daemon's
        # authority must determine both the signed proposal and history scope.
        for node in ['proposer', 'reader']:
            config = nodes[node]['config']
            config.write_text(config.read_text().replace('network="routing-test"', 'network="different-startup"'))
        assert run('proposer', 'model', 'propose', root)['state'] == 'pending'
        assert run('reader', 'model', 'sync', root, nodes['proposer']['peer_id'])['state'] == 'pending'
        assert run('reader', 'model', 'sync', root, nodes['proposer']['peer_id'])['state'] == 'pending'
        print('REGISTRY_DAEMON_POLICY_CLI_SIGNING_AND_EXACT_P2P_HISTORY_PASS')
        print('scope=two private loopback daemons; signed proposal only; no finality rotation, validation or ML')
    finally:
        for process, log in processes:
            process.terminate()
        for process, log in processes:
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
            log.close()
