#!/usr/bin/env python3
"""Upgrade and resume an existing controlled public paid VM campaign without repinning.

This preserves original VM identities, profiles and journals. Only disposable
same-host fixtures created by test-public-paid-vms.py are accepted. It is not
independent operator or production evidence.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('paid_campaign', ROOT / 'scripts/test-public-paid-vms.py')
paid = importlib.util.module_from_spec(spec)
spec.loader.exec_module(paid)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source-state', type=Path, required=True)
    parser.add_argument('--consensus-state', type=Path, required=True)
    parser.add_argument('--package', type=Path, required=True)
    parser.add_argument('--keyring', type=Path, required=True)
    parser.add_argument('--state', type=Path, required=True)
    parser.add_argument('--desktop-paid', action='store_true')
    args = parser.parse_args()
    source = args.source_state.resolve(strict=True)
    source.relative_to(ROOT / '.build')
    scratch = args.consensus_state.resolve(strict=True)
    assert scratch.parent == Path('/tmp') and scratch.name.startswith('dp-')
    state = args.state.resolve()
    state.relative_to(ROOT / '.build')
    assert not state.exists()
    state.mkdir(mode=0o700)
    package = args.package.resolve(strict=True)
    keyring = args.keyring.resolve(strict=True)
    profile = json.loads((source / 'network-profile.json').read_text())
    specification = json.loads((source / 'genesis-spec.json').read_text())
    genesis = source / 'genesis.pb'
    assert (specification['schema_version'], profile['schema_version']) in {(3, 4), (5, 6)}
    assert profile['kind'] == 'invited-testnet'
    assert hashlib.sha256(paid.ENGINE.read_bytes()).hexdigest() == '348463586476e618b41fa69bfe1c83b9327482d01687a5bf37a741c6aa97d8d3'
    version = paid.run(['dpkg-deb', '-f', package, 'Version']).stdout.strip()
    expected_binary = hashlib.sha256((paid.RELEASE / 'dainetd').read_bytes()).hexdigest()
    result = {'scope': 'controlled same-host installed upgrade and resumed governed paid CPU workflow',
              'independent_operators': False, 'public_network_acceptance': False,
              'success': False, 'package_sha256': hashlib.sha256(package.read_bytes()).hexdigest(),
              'source_state': source.name, 'configuration_identity_and_journals_preserved': [],
              'genesis_sha256': hashlib.sha256(genesis.read_bytes()).hexdigest()}
    guests, children, logs = [], [], []

    def start(argv, name):
        log = (state / (name + '.log')).open('xb')
        logs.append(log)
        child = subprocess.Popen(list(map(str, argv)), stdout=log, stderr=subprocess.STDOUT)
        children.append(child)
        return child

    def management(guest, action, body=None):
        if body is None:
            response = guest.cli('management', action).stdout
        else:
            code = 'import subprocess,sys; p=subprocess.run(["sudo","dainet","management",sys.argv[1]],input=sys.argv[2],text=True,capture_output=True);print(p.stdout);print(p.stderr,file=sys.stderr);sys.exit(p.returncode)'
            response = guest.command('python3', '-c', code, action, json.dumps(body), timeout=90).stdout
        value = json.loads(response)
        assert value['ok'], value
        return value['result']

    def preserved(guest):
        # Read hashes/inodes, never private-key bytes. SQLite files may advance,
        # but the installer must not replace the original trust/job journals.
        code = 'import hashlib,json;from pathlib import Path; paths=["/etc/dainet/config.toml","/var/lib/dainet/identity.key"]; print(json.dumps({"hashes":{p:hashlib.sha256(Path(p).read_bytes()).hexdigest() for p in paths},"journals":{p:Path("/var/lib/dainet",p).stat().st_ino for p in ["node.sqlite3","jobs.sqlite3","public-finality.sqlite3"]}}))'
        return json.loads(guest.command('sudo', 'python3', '-c', code).stdout)

    def upgrade(guest):
        config = tomllib.loads(guest.command('sudo', 'cat', '/etc/dainet/config.toml').stdout)
        assert config['network_profile'] == profile and config['mode'] == 'public-testnet'
        before = preserved(guest)
        guest.identity = json.loads(guest.cli('identity', 'show', '--json').stdout)
        guest.copy_to(package, str(package)+'.sha256', str(package)+'.sha256.asc', ROOT/'dist/install.py', keyring)
        guest.command('sudo', 'python3', '/tmp/dainet-test/install.py', '/tmp/dainet-test/'+package.name,
                      '--version', version, '--keyring', '/tmp/dainet-test/'+keyring.name, '--offline', timeout=180)
        assert preserved(guest) == before, 'installer replaced identity, config or journal'
        assert json.loads(guest.cli('identity', 'show', '--json').stdout) == guest.identity
        assert guest.command('sha256sum', '/usr/bin/dainetd').stdout.split()[0] == expected_binary
        print(f'VM {guest.index}: upgraded with original identity/profile/journals preserved', flush=True)
        return {'vm': guest.index, **before, 'profile_fingerprint': config['trusted_profile_fingerprint']}

    try:
        for index in range(1, 11):
            guest = paid.vm.Guest.__new__(paid.vm.Guest)
            guest.index = index
            guest.folder = source / f'vm{index}'
            guest.container = f'dainet-three-peer-{source.name}-vm{index}'
            guest.ssh_key = guest.folder / 'ssh'
            data = paid.json_run(['docker', 'inspect', guest.container])[0]
            assert data['State']['Running'], 'original fixture VM must still be running'
            command = ' '.join(data['Config']['Cmd'])
            guest.ssh_port = int(re.search(r'hostfwd=tcp:127.0.0.1:(\d+)-:22', command)[1])
            guest.peer_port = int(re.search(r'hostfwd=tcp:127.0.0.1:(\d+)-:4011', command)[1])
            guest.ssh = ['ssh', '-i', str(guest.ssh_key), '-p', str(guest.ssh_port), '-o', 'BatchMode=yes', '-o', 'IdentitiesOnly=yes', '-o', f'UserKnownHostsFile={guest.folder}/known_hosts', 'tester@127.0.0.1']
            guests.append(guest)
        result['configuration_identity_and_journals_preserved'] = paid.parallel(upgrade, guests)
        rpcs = []
        for index in range(4):
            home = scratch / f'v{index}'
            config = tomllib.loads((home / 'config/config.toml').read_text())
            chain_genesis = json.loads((home / 'config/genesis.json').read_text())
            assert chain_genesis['chain_id'] == profile['chain_id']
            assert chain_genesis['app_state']['reference_genesis'] == genesis.read_bytes().hex()
            # The original runner has terminated these exact processes. Never
            # start another writer if an engine/adapter still has this home open.
            for line in subprocess.check_output(['ps', '-eo', 'args'], text=True).splitlines():
                assert not (str(home) in line and ('--reference' in line or '--home' in line)), 'existing consensus writer'
            socket = home / 'abci.sock'
            if socket.exists():
                assert socket.is_socket()
                socket.unlink()
            rpcs.append(int(config['rpc']['laddr'].rsplit(':', 1)[1]))
            start([paid.RELEASE/'dainet-consensus-adapter', '--reference', genesis, home/'app.db', socket], f'app-{index}')
            paid.wait(socket.exists, 'resumed ABCI socket')
            start([paid.ENGINE, 'start', '--home', home], f'consensus-{index}')
        for index in range(2):
            config_path = source / f'query-{index}/config.toml'
            config = tomllib.loads(config_path.read_text())
            assert config['network_profile'] == profile
            start([paid.RELEASE/'dainetd', '--config', config_path], f'query-{index}')
        requester, provider = guests[:2]
        assert provider.identity['node_id'] == specification['registry']['proposers'][0]
        paid.wait(lambda: management(requester, 'credits')['public_account']['status'] == 'finalized', 'resumed finalized genesis account', seconds=180)
        prompt = 'What is the capital of France?'
        root = 'blake3:' + specification['assignment']['model']
        if args.desktop_paid:
            result['desktop_requester'] = paid.desktop(requester, 'spend', root)
            quote = {'intent': result['desktop_requester']['intent']}
            result['desktop_provider'] = paid.desktop(provider, 'earned', root)
        else:
            quote = management(requester, 'public-quote', {'root': root, 'prompt': prompt, 'max_tokens': 32, 'budget': 40, 'provider': provider.identity['node_id'], 'mode': 'community'})
            assert quote['maximum_debit'] == 40
            result['quote'] = {k:v for k,v in quote.items() if k != 'plan_hex'}
            result['submitted'] = management(requester, 'public-quote-submit', {'plan_hex': quote['plan_hex'], 'intent': quote['intent'], 'maximum_debit': 40, 'accept': True, 'prompt': prompt})
            print('GOVERNED_REAL_QUOTES_AND_APPROVED_FUNDING_SUBMITTED', flush=True)
        last = {}
        def settled():
            nonlocal last
            last = management(requester, 'public-request-status', {'intent': quote['intent']})
            assert last.get('status') not in ('CLOSED_WITHOUT_RESULT', 'EXPIRED_UNFUNDED', 'CANCELLED_BEFORE_SIGNING'), last
            return last.get('status') == 'COMPLETED'
        paid.wait(settled, 'governed paid execution and role settlement', seconds=600)
        assert last['accepted'] and last['finality'] and 'Paris' in last['text'], last
        assert 0 < last['charged'] <= 40 and last['charged'] + last['refunded'] == 40, last
        result['request'] = last
        requester.command('sudo', 'systemctl', 'restart', 'dainet')
        paid.wait(lambda: management(requester, 'public-request-status', {'intent': quote['intent']}) == last, 'durable result after restart')
        result['restart_preserved_result'] = True
        result['success'] = True
        print('GOVERNED_INSTALLED_PAID_REFERENCE_UPGRADE_LIFECYCLE_PASS', flush=True)
    finally:
        (state/'result.json').write_text(json.dumps(result, indent=2)+'\n')
        for guest in guests:
            try:
                (state/f'vm{guest.index}-services.log').write_text(guest.logs() or '')
            except Exception as error:
                print(f'VM {guest.index}: log collection failed: {type(error).__name__}', flush=True)
            if result['success']:
                guest.close()
        for child in reversed(children):
            if child.poll() is None:
                child.terminate()
                try: child.wait(10)
                except subprocess.TimeoutExpired: child.kill(); child.wait(5)
        for log in logs: log.close()
        print(f'Private resumed state: {state}', flush=True)


if __name__ == '__main__':
    main()
