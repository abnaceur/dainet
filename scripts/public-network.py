#!/usr/bin/env python3
"""Prepare public genesis, consensus peer lists and a desktop join bundle from public operator records."""
import argparse
import base64
import hashlib
import http.client
import ipaddress
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
from datetime import datetime, timezone
from urllib.parse import urlencode
try:
    import tomllib
except ModuleNotFoundError:  # Ubuntu 22.04
    import tomli as tomllib

from public_node_config import config_text


def read_json(path):
    with path.open('rb') as stream:
        data = stream.read(262145)
    if len(data) > 262144:
        raise ValueError(f'Oversized input: {path}')
    return json.loads(data)


def write_json(path, value):
    with path.open('x') as out:
        json.dump(value, out, indent=2)
        out.write('\n')


def run(*args):
    return subprocess.check_output(args, text=True, timeout=30).strip()


def validator_key(value):
    if set(value) != {'type', 'value'} or value['type'] != 'tendermint/PubKeyEd25519':
        raise ValueError('An Ed25519 consensus public key is required')
    raw = base64.b64decode(value['value'], validate=True)
    if len(raw) != 32:
        raise ValueError('Invalid consensus key length')
    return raw


def validate_record(record):
    if set(record) != {'operator', 'consensus_key', 'comet_id', 'node_id', 'peer_id',
                       'ip', 'comet_port', 'peer_port', 'relay'}:
        raise ValueError('Unexpected enrollment fields')
    for field, pattern in [('operator', '[0-9a-f]{64}'), ('comet_id', '[0-9a-f]{40}'),
                           ('node_id', 'ed25519:[0-9a-f]{64}'), ('peer_id', '[1-9A-HJ-NP-Za-km-z]{32,80}')]:
        if not re.fullmatch(pattern, record[field]):
            raise ValueError(f'Invalid enrollment {field}')
    validator_key(record['consensus_key'])
    ip = ipaddress.ip_address(record['ip'])
    if ip.is_unspecified or ip.is_multicast:
        raise ValueError('Expected a unicast operator address')
    if (type(record['relay']) is not bool or any(type(p) is not int or not 1 <= p <= 65535
            for p in [record['comet_port'], record['peer_port']]) or record['comet_port'] == record['peer_port']):
        raise ValueError('Invalid enrollment ports or relay role')


def enroll(args):
    identity = json.loads(run(args.cli, '--config', args.config, 'identity', 'show', '--json'))
    record = dict(operator=args.operator, ip=str(args.ip), comet_port=args.comet_port,
                  peer_port=args.peer_port, relay=args.relay, node_id=identity['node_id'],
                  peer_id=identity['peer_id'], comet_id=run(args.comet, 'show-node-id', '--home', args.home),
                  consensus_key=json.loads(run(args.comet, 'show-validator', '--home', args.home)))
    validate_record(record)
    write_json(args.output, record)


def records(paths):
    if not 4 <= len(paths) <= 8:
        raise ValueError('Provide 4 to 8 validator/finality operator records')
    values = [read_json(path) for path in paths]
    for value in values:
        validate_record(value)
    for key in ['operator', 'comet_id', 'node_id', 'peer_id']:
        if len({v[key] for v in values}) != len(values):
            raise ValueError(f'Duplicate enrollment {key}')
    if len({validator_key(v['consensus_key']) for v in values}) != len(values):
        raise ValueError('Consensus keys must be distinct')
    if not 1 <= sum(v['relay'] for v in values) <= 4:
        raise ValueError('Select between one and four reachable relay peers')
    return sorted(values, key=lambda v: v['operator'])


def endpoint(v):
    ip = ipaddress.ip_address(v['ip'])
    return f'/ip{ip.version}/{ip}/tcp/{v["peer_port"]}/p2p/{v["peer_id"]}'


def comet_peer(v):
    ip = ipaddress.ip_address(v['ip'])
    host = str(ip) if ip.version == 4 else f'[{ip}]'
    return f'{v["comet_id"]}@{host}:{v["comet_port"]}'


def local_rpc(port, route):
    conn = http.client.HTTPConnection('127.0.0.1', port, timeout=5)
    try:
        conn.request('GET', '/' + route)
        response = conn.getresponse()
        data = response.read(1048577)
        if response.status != 200 or len(data) > 1048576:
            raise ValueError('Invalid local consensus response')
        return json.loads(data)['result']
    finally:
        conn.close()


def assemble(args, stage):
    roster = records(args.records)
    spec = read_json(args.spec)
    members = [{'operator': v['operator'], 'key': 'ed25519:' + validator_key(v['consensus_key']).hex()}
               for v in roster]
    if spec['schema_version'] != 8 or sorted(spec['governance']['members'], key=lambda v: v['operator']) != members:
        raise ValueError('Reviewed rules-8 genesis members must match the public enrollments')
    work = spec['assignment']
    expected = json.loads(run(args.commitments, args.service, 'blake3:' + work['model']))
    if any(work[field] != expected[field] for field in ('model', 'runtime', 'suite')):
        raise ValueError('Initial assignment differs from the selected installed adapter and verification suite')
    # Snapshot once. The native generator consumes the exact specification checked above.
    write_json(stage/'spec.json', spec)
    app = stage/'application-genesis.pb'
    summary = json.loads(run(args.bootstrap, 'generate', stage/'spec.json', app))
    genesis = read_json(args.template)
    genesis.update(chain_id=summary['chain_id'], initial_height='1', app_hash='',
                   app_state={'reference_genesis': app.read_bytes().hex()},
                   validators=[{'name': v['operator'], 'power': '1', 'pub_key': v['consensus_key'],
                                'address': hashlib.sha256(validator_key(v['consensus_key'])).hexdigest()[:40].upper()}
                               for v in roster])
    genesis['consensus_params']['block']['max_bytes'] = '524288'
    genesis['consensus_params']['evidence']['max_bytes'] = '65536'
    write_json(stage/'genesis.json', genesis)
    write_json(stage/'summary.json', summary)
    write_json(stage/'enrollments.json', roster)
    for v in roster:
        (stage/(v['comet_id'] + '.peers')).write_text(','.join(comet_peer(peer) for peer in roster if peer != v) + '\n')


def profile(args, stage):
    spec = read_json(args.network/'spec.json')
    roster = read_json(args.network/'enrollments.json')
    summary = read_json(args.network/'summary.json')
    signed = local_rpc(args.rpc_port, f'commit?height={args.height}')['signed_header']
    header, commit = signed['header'], signed['commit']
    stamp = re.sub(r'(\.\d{6})\d+', r'\1', header['time']).replace('Z', '+00:00')
    age = (datetime.now(timezone.utc) - datetime.fromisoformat(stamp)).total_seconds()
    if (header['chain_id'] != summary['chain_id'] or int(header['height']) != args.height
            or commit['block_id']['hash'].lower() != args.checkpoint or not 0 <= age < args.trust_seconds):
        raise ValueError('Local consensus checkpoint differs from approved chain, height, hash or trust period')
    proofs = {"header": header}
    for path in ('policy', 'assignment', 'current-registry'):
        query = urlencode({'path': f'"/dainet/reference/{path}/v1"', 'data': '0x'+summary['work_policy'],
                           'height': args.height - 1, 'prove': 'true'})
        response = local_rpc(args.rpc_port, 'abci_query?'+query)['response']
        if int(response['code']) != 0 or not response.get('value'):
            raise ValueError(f'Checkpoint lacks {path} state')
        proofs['registry' if path == 'current-registry' else path] = response['value']
    verified = json.loads(subprocess.check_output([
        args.bootstrap, 'verify-launch', args.network/'application-genesis.pb', str(args.height),
        args.checkpoint], input=json.dumps(proofs), text=True, timeout=30))
    if any(summary[key] != value for key, value in verified.items()):
        raise ValueError('Published network summary differs from the verified genesis and checkpoint')

    if args.kind != 'invited-testnet' and args.invite:
        raise ValueError('An invitation roster applies only to invited-testnet')
    value = {k: summary[k] for k in ('genesis_hash','chain_id','reservation_genesis','work_policy','registry_policy','protocol')}
    value.update(schema_version=summary['profile_schema_version'], network_id=spec['registry']['network'],
                 kind=args.kind, trusted_checkpoint=args.checkpoint, checkpoint_height=args.height,
                 trust_period_seconds=args.trust_seconds, maximum_header_age_seconds=30,
                 bootstrap=[endpoint(v) for v in roster], relays=[endpoint(v) for v in roster if v['relay']],
                 finality_peers=[v['node_id'] for v in roster], finality_sources=[])
    if args.kind == 'invited-testnet':
        value['invited_nodes'] = sorted(set(value['finality_peers'] + args.invite))
    write_json(stage/'profile-input.json', value)
    run(args.generator, stage/'profile-input.json', stage)
    join = {'profile': read_json(stage/'network-profile.json'), 'registry': spec['registry']}
    write_json(stage/'desktop-join.json', join)
    if (stage/'desktop-join.json').stat().st_size > 24000:
        raise ValueError('Bundle exceeds desktop import limit')
    if args.signer:
        if not re.fullmatch(r'[0-9A-Fa-f]{40}|[0-9A-Fa-f]{64}', args.signer):
            raise ValueError('Supply the full OpenPGP release fingerprint')
        fingerprint = stage/'network-profile.fingerprint'
        signature = stage/'network-profile.fingerprint.asc'
        run('gpg', '--batch', '--armor', '--local-user', args.signer, '--output', signature,
            '--detach-sign', fingerprint)
        verified = run('gpg', '--batch', '--status-fd', '1', '--verify', signature, fingerprint)
        records = [line.split() for line in verified.splitlines() if line.startswith('[GNUPG:] VALIDSIG ')]
        if len(records) != 1 or args.signer.upper() not in (records[0][2], records[0][-1]):
            raise ValueError('Profile signature differs from the selected signer')


def validator_config(args):
    bundle = read_json(args.bundle)
    record = read_json(args.record)
    validate_record(record)
    with args.private_config.open('rb') as source:
        private = tomllib.load(source)
    if (private.get('mode') != 'private' or private.get('sharing') or
            any(k in private for k in ('network', 'registry', 'network_profile', 'trusted_profile_fingerprint'))):
        raise ValueError('Select the initial private configuration of a fresh validator')
    data = Path(private['data_dir'])
    if any(data.glob('public-finality*')) or os.path.lexists(data/'public-submission.json'):
        raise ValueError('Validator already has public trust state; first join cannot replace it')
    identity = json.loads(run(args.cli, '--config', args.private_config, 'identity', 'show', '--json'))
    p = bundle['profile']
    if (record['node_id'] != identity['node_id'] or record['peer_id'] != identity['peer_id']
            or record['node_id'] not in p['finality_peers'] or endpoint(record) not in p['bootstrap']):
        raise ValueError('Enrollment, local node identity and pinned finality endpoint must agree')
    with tempfile.TemporaryDirectory(dir=args.output.parent) as temporary:
        staged = Path(temporary)/'validator.toml'
        staged.write_text(config_text(p, args.pin, bundle['registry'], private['data_dir'],
                          private['cache_dir'], private['socket_path'], record['peer_port'], args.rpc_port,
                          ipv6=ipaddress.ip_address(record['ip']).version == 6))
        run(args.cli, '--config', staged, 'config', 'validate')
        os.link(staged, args.output)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(dest='action', required=True)
    e = sub.add_parser('enroll', help='Export only public node and validator identifiers')
    e.add_argument('--comet', default='cometbft')
    e.add_argument('--cli', default='dainet')
    e.add_argument('--config', required=True, type=Path)
    e.add_argument('--home', required=True, type=Path, help='Operator-local initialized CometBFT home')
    e.add_argument('--operator', required=True, help='Reviewed operator commitment (64 hex digits)')
    e.add_argument('--ip', type=ipaddress.ip_address, required=True)
    e.add_argument('--comet-port', type=int, default=26656)
    e.add_argument('--peer-port', type=int, default=30333)
    e.add_argument('--relay', action='store_true')
    a = sub.add_parser('assemble', help='Build shared genesis and per-validator persistent peer lists')
    a.add_argument('--spec', type=Path, required=True)
    a.add_argument('--template', type=Path, required=True, help='Reviewed public CometBFT genesis template')
    a.add_argument('--bootstrap', default='dainet-public-bootstrap')
    a.add_argument('--service', choices=['inference', 'validation', 'pipeline'], default='inference')
    a.add_argument('--commitments', default='dainet-work-commitments')
    a.add_argument('records', nargs='+', type=Path)
    f = sub.add_parser('profile', help='Pin the checkpoint verified by participating operators after activation')
    f.add_argument('--network', type=Path, required=True, help='Reviewed assemble output')
    f.add_argument('--kind', choices=['permissionless-testnet', 'invited-testnet', 'production'],
                   default='permissionless-testnet', help='Network membership (default: permissionless-testnet)')
    f.add_argument('--height', type=int, required=True)
    f.add_argument('--rpc-port', type=int, default=26657, help='Operator-local CometBFT RPC')
    f.add_argument('--checkpoint', required=True, help='Independently verified CometBFT block hash')
    f.add_argument('--trust-seconds', type=int, required=True)
    f.add_argument('--invite', action='append', default=[], help='Additional invited node ID')
    f.add_argument('--generator', default='dainet-profile-generate')
    f.add_argument('--bootstrap', default='dainet-public-bootstrap')
    f.add_argument('--signer', help='Sign the profile fingerprint with this existing local OpenPGP authority')
    v = sub.add_parser('validator-config', help='Prepare a fresh validator daemon configuration with local consensus RPC')
    v.add_argument('--bundle', type=Path, required=True)
    v.add_argument('--record', type=Path, required=True)
    v.add_argument('--private-config', type=Path, required=True)
    v.add_argument('--pin', required=True, help='Independently verified profile fingerprint')
    v.add_argument('--rpc-port', type=int, default=26657)
    v.add_argument('--cli', default='dainet')
    for command in (e, a, f, v):
        command.add_argument('--output', type=Path, required=True, help='New output path')
    args = p.parse_args()
    if args.action == 'enroll':
        enroll(args)
        return
    if args.action == 'validator-config':
        validator_config(args)
        return
    # Publish a complete directory via a single rename; reserve the destination
    # with mkdir so a concurrent ceremony never replaces existing output.
    args.output.mkdir(mode=0o700)
    try:
        with tempfile.TemporaryDirectory(dir=args.output.parent) as temporary:
            stage = Path(temporary)/'complete'
            stage.mkdir(mode=0o700)
            (assemble if args.action == 'assemble' else profile)(args, stage)
            os.replace(stage, args.output)
    except BaseException:
        args.output.rmdir()
        raise


if __name__ == '__main__':
    main()
