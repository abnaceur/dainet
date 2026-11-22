#!/usr/bin/env python3
"""Four local operator homes, actual consensus, profile pinning and authenticated first join."""
import argparse
import base64
import contextlib
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT/'target/debug'
OPERATOR = BIN
ENGINE = ROOT/'.build/tools/cometbft-v0.38.25'
TOOL = ROOT/'scripts/public-network.py'
sys.path.insert(0, str(ROOT/'scripts'))
loader = importlib.util.spec_from_file_location('fixture', ROOT/'scripts/provision-founder-network.py')
fixture = importlib.util.module_from_spec(loader)
loader.loader.exec_module(fixture)


def run(*args, env=None):
    return subprocess.check_output(args, text=True, env=env, timeout=40).strip()


def isolated_identity(folder):
    folder.mkdir(mode=0o700)
    env = dict(os.environ, XDG_DATA_HOME=str(folder/'data'), XDG_CACHE_HOME=str(folder/'cache'),
               XDG_RUNTIME_DIR=str(folder/'run'), XDG_CONFIG_HOME=str(folder/'config'))
    (folder/'run').mkdir(mode=0o700)
    config = folder/'initial.toml'
    run(BIN/'dainet', '--config', config, 'init', '--user', env=env)
    node = json.loads(run(BIN/'dainet', '--config', config, 'identity', 'show', '--json'))
    return config, node['node_id']


def ports(count):
    with contextlib.ExitStack() as stack:
        ports = []
        for _ in range(count):
            sock = stack.enter_context(socket.socket())
            sock.bind(('127.0.0.1', 0))
            ports.append(sock.getsockname()[1])
        return ports


def exercise(work, stack, kind):
    def start(*args):
        log = stack.enter_context(tempfile.TemporaryFile())
        child = subprocess.Popen(args, stdout=log, stderr=log, env=dict(os.environ, GOMAXPROCS='2', TOKIO_WORKER_THREADS='2'))
        def stop():
            child.terminate()
            try:
                child.wait(4)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        stack.callback(stop)

    rpc = ports(12)
    comet, peer, rpc = rpc[:4], rpc[4:8], rpc[8:]
    homes, configs, enrollments, members, reviewers, judges = [], [], [], [], [], []
    for i in range(4):
        folder = work/str(i)
        config, reviewer = isolated_identity(folder)
        configs.append(config)
        reviewers.append(reviewer)
        judges.append(isolated_identity(work/f'judge{i}')[1])
        home = folder/'comet'
        homes.append(home)
        run(ENGINE, 'init', '--home', home)
        record = folder/'enrollment.json'
        enrollments.append(record)
        run(sys.executable, TOOL, 'enroll', '--cli', BIN/'dainet', '--comet', ENGINE,
            '--home', home, '--config', config, '--ip', '127.0.0.1', '--comet-port', str(comet[i]),
            '--peer-port', str(peer[i]), '--operator', hashlib.sha256(str(i).encode()).hexdigest(),
            '--output', record, *(['--relay'] if i < 2 else []))
        r = json.loads(record.read_bytes())
        members.append({'operator': r['operator'], 'key': 'ed25519:'+base64.b64decode(r['consensus_key']['value']).hex()})
    config, requester = isolated_identity(work/'requester')
    work_spec = json.loads(run(OPERATOR/'dainet-work-commitments', 'inference', 'blake3:' + '33'*32))
    spec = dict(schema_version=8, network_seed='11'*32, governance=dict(review_blocks=2, voting_blocks=16,
                activation_delay_blocks=2, min_members=4, max_members=16, members=members),
                assignment=dict(policy='22'*32, epoch=1, **work_spec,
                reviewers=reviewers, adjudicators=judges, challenge_blocks=20, maximum_lifetime_blocks=10000),
                allocations=[dict(account=requester, amount=1000)], registry=dict(network='local-operators',
                proposers=[requester], validators=reviewers, quorum=3, allow_validation=False))
    spec_file = work/'spec.json'
    spec_file.write_text(json.dumps(spec))
    shared = work/'shared'
    run(sys.executable, TOOL, 'assemble', '--bootstrap', OPERATOR/'dainet-public-bootstrap',
        '--commitments', OPERATOR/'dainet-work-commitments', '--spec', spec_file,
        '--template', homes[0]/'config/genesis.json', '--output', shared, *enrollments)
    genesis = shared/'application-genesis.pb'
    for i, home in enumerate(homes):
        shutil.copyfile(shared/'genesis.json', home/'config/genesis.json')
        record = json.loads(enrollments[i].read_bytes())
        peers = (shared/(record['comet_id']+'.peers')).read_text().strip()
        fixture.configure(home/'config/config.toml', {('p2p','allow_duplicate_ip'):True,
            ('p2p','addr_book_strict'):False, ('consensus','timeout_commit'):'500ms'})
        sock = str(home/'app.sock')
        start(OPERATOR/'dainet-consensus-adapter', '--reference', genesis, home/'app.db', sock)
        fixture.wait(lambda: Path(sock).exists(), 'ABCI socket')
        start(ENGINE, 'start', '--home', home, '--proxy_app', 'unix://'+sock,
              '--p2p.laddr', f'tcp://127.0.0.1:{comet[i]}', '--rpc.laddr', f'tcp://127.0.0.1:{rpc[i]}',
              '--p2p.persistent_peers', peers)
    fixture.wait(lambda: min(map(fixture.height, rpc)) >= 3, 'four-validator consensus')
    def tool(i, action, *args):
        return json.loads(run(OPERATOR/'dainet-public-bootstrap', action, genesis, homes[i]/'app.db', *args))
    for home in homes:
        key = json.loads((home/'config/priv_validator_key.json').read_text())
        seed = home/'governance.key'
        seed.touch(mode=0o600)
        seed.write_bytes(base64.b64decode(key['priv_key']['value'])[:32])
    proposal = tool(0, 'propose', homes[0]/'governance.key')
    fixture.broadcast(proposal['tx'], rpc[0])
    fixture.wait(lambda: tool(0,'status')['height'] >= tool(0,'status')['pending'][0]['vote_start'], 'voting')
    for i in range(3):
        fixture.broadcast(tool(i,'vote',homes[i]/'governance.key',proposal['proposal'])['tx'], rpc[i])
    fixture.wait(lambda: all(tool(i,'status')['work_policy_enabled'] for i in range(4)), 'policy activation')
    activated = max(map(fixture.height, rpc))
    fixture.wait(lambda: min(map(fixture.height, rpc)) >= activated + 2, "post-activation proof checkpoint")
    height = min(map(fixture.height, rpc))
    hashes = {fixture.rpc(p, f'commit?height={height}')['signed_header']['commit']['block_id']['hash'].lower() for p in rpc}
    assert len(hashes) == 1
    checkpoint = hashes.pop()
    bundle = work/'profile'
    run(sys.executable, TOOL, 'profile', '--bootstrap', OPERATOR/'dainet-public-bootstrap', '--generator', OPERATOR/'dainet-profile-generate', '--network', shared,
        *(['--kind', kind] if kind != 'permissionless-testnet' else []), '--rpc-port', str(rpc[0]), *(['--invite', requester] if kind == 'invited-testnet' else []), '--height', str(height), '--checkpoint', checkpoint,
        '--trust-seconds','86400','--output',bundle)
    header = fixture.rpc(rpc[0], f'commit?height={height}')['signed_header']['header']
    header['app_hash'] = '00' * 32
    rejected = subprocess.run([OPERATOR/'dainet-public-bootstrap', 'verify-launch', genesis, str(height), checkpoint],
                              input=json.dumps(dict(header=header, policy='', assignment='', registry='')),
                              capture_output=True, text=True, timeout=10)
    assert rejected.returncode and 'header does not match approved checkpoint' in rejected.stderr
    pin = (bundle/'network-profile.fingerprint').read_text().split()[0]
    for i in range(4):
        output = homes[i]/'validator.toml'
        run(sys.executable, TOOL, 'validator-config', '--cli', BIN/'dainet', '--record', enrollments[i],
            '--bundle', bundle/'desktop-join.json','--pin',pin,'--private-config',configs[i],
            '--rpc-port',str(rpc[i]),'--output',output)
        start(BIN/'dainetd','--config',output)
    if kind == 'permissionless-testnet':
        # Validators keep serving their original checkpoint. New participants
        # must verify a later published checkpoint against their own pin.
        fixture.wait(lambda: min(map(fixture.height, rpc)) >= height + 2, 'renewal checkpoint')
        height = min(map(fixture.height, rpc))
        hashes = {fixture.rpc(port, f'commit?height={height}')['signed_header']['commit']['block_id']['hash'].lower() for port in rpc}
        assert len(hashes) == 1
        bundle = work/'renewed-profile'
        run(sys.executable, TOOL, 'profile', '--bootstrap', OPERATOR/'dainet-public-bootstrap',
            '--generator', OPERATOR/'dainet-profile-generate', '--network', shared, '--rpc-port', str(rpc[0]),
            '--height', str(height), '--checkpoint', hashes.pop(), '--trust-seconds', '86400', '--output', bundle)
        pin = (bundle/'network-profile.fingerprint').read_text().split()[0]
        # Generate the joiner's identity after genesis, governance activation and profile publication.
        config, newcomer = isolated_identity(work/'newcomer')
        assert newcomer not in json.dumps(spec)
        public = json.loads((bundle/'desktop-join.json').read_bytes())['profile']
        assert public['kind'] == kind and not public.get('invited_nodes')
    # Use the same preview/apply API as GTK. Run the private daemon in a user home.
    daemon = subprocess.Popen([BIN/'dainetd','--config',config], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                              env=dict(os.environ,TOKIO_WORKER_THREADS='2'))
    try:
        command = [BIN/'dainet','--config',config,'management']
        def call(action, body=None):
            r = subprocess.run(command+[action], input=json.dumps(body) if body else '', capture_output=True, text=True,timeout=10)
            if r.returncode:
                raise ValueError(r.stderr)
            value = json.loads(r.stdout)
            if not value['ok']:
                raise ValueError(value['error'])
            return value['result']
        snap = fixture.wait(lambda: call('snapshot'), 'private desktop snapshot')
        edit = dict(json.loads((bundle/'desktop-join.json').read_bytes()), version=1,
                    expected_revision=snap['saved_revision'], expected_fingerprint=pin)
        plan = call('network-join-preview', edit)
        assert plan['production_enabled'] == (kind == 'production') and not plan['sharing']
        assert plan['mode'] == ('public-testnet' if kind == 'invited-testnet' else kind)
        edit['accept_restart']=True
        assert call('network-join-apply', edit)['saved']
    finally:
        daemon.terminate()
        daemon.wait(10)
    start(BIN/'dainetd','--config',config)
    def funded():
        account=call('credits')['public_account']
        return account.get('status') == 'finalized' and account['available'] == (0 if kind == 'permissionless-testnet' else 1000)
    if kind == 'permissionless-testnet':
        fixture.wait(lambda: call('snapshot'), 'newcomer control socket')
        def connected():
            state = json.loads(run(BIN/'dainet', '--config', config, 'network', 'status', '--json'))
            return any(peer['connected'] and peer['signed_record_fresh'] for peer in state['peers'])
        fixture.wait(connected, 'authenticated peer connection for a previously unknown node', 60)
        fixture.wait(funded, 'peer-verified zero balance under renewed checkpoint', 70)
        print('Open testnet passed: a previously unknown identity joined and verified its zero balance using a renewed checkpoint.')
        return
    fixture.wait(funded, 'fresh peer-verified genesis allocation', 60)
    print(f'Local {kind} operator enrollment, governance activation, first join and finalized balance passed.')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--kind', choices=['invited-testnet', 'permissionless-testnet', 'production'], default='permissionless-testnet')
    parser.add_argument('--extracted-package', type=Path, help='Exercise the actual desktop/operator package binaries and ceremony tool')
    args = parser.parse_args()
    if args.extracted_package:
        BIN = args.extracted_package / 'usr/bin'
        OPERATOR = args.extracted_package / 'usr/lib/dainet/operator'
        TOOL = OPERATOR / 'public-network.py'
    with tempfile.TemporaryDirectory(prefix='dop-') as tmp, contextlib.ExitStack() as stack:
        exercise(Path(tmp), stack, args.kind)
