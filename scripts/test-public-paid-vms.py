#!/usr/bin/env python3
"""Real paid CPU lifecycle in disposable VMs and four loopback validators.

Every role has a fresh identity. No host-installed service or production profile
is touched. This is controlled local evidence, never independent public evidence.
"""
import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import secrets
import re
import shlex
import subprocess
import sys
import time
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
RELEASE = ROOT / 'target/x86_64-unknown-linux-musl/release'
ENGINE = ROOT / '.build/tools/cometbft-v0.38.25'


def module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


vm = module('paid_vm_helpers', ROOT / 'scripts/test-three-peer-host-vms.py')
sys.path.insert(0, str(ROOT / 'tests'))
consensus = module('paid_consensus_helpers', ROOT / 'tests/consensus-engine.py')
run, wait, port = vm.run, vm.wait_for, vm.free_port


def json_run(argv, **kwargs):
    return json.loads(run(argv, **kwargs).stdout)


def rpc(number, method):
    with urllib.request.urlopen(f'http://127.0.0.1:{number}/{method}', timeout=10) as response:
        raw = response.read(1_048_577)
    assert len(raw) <= 1_048_576, 'RPC response bound'
    value = json.loads(raw)
    assert 'error' not in value, value
    return value['result']


def write(path, value):
    with path.open('x') as stream:
        stream.write(value)
    path.chmod(0o600)


def parallel(function, values, count=2):
    with ThreadPoolExecutor(max_workers=count) as pool:
        return list(pool.map(function, values))



def desktop(guest, mode, model_root, prompt="hello", expected="world world"):
    guest.copy_to(ROOT/'tests/public-paid-desktop-guest.py')
    guest.command('sudo','apt-get','install','-y','--no-install-recommends','xvfb','xauth',timeout=300)
    script='import pathlib,subprocess,sys\nrule=pathlib.Path(\'/etc/polkit-1/rules.d/49-dainet-paid-vm-test.rules\');assert not rule.exists()\nrule.write_text(\'polkit.addRule(function(action,subject){if(subject.user==="tester" && action.id==="org.dainet.desktop.manage"){return polkit.Result.YES;}});\\n\')\ntry:\n subprocess.run([\'systemctl\',\'restart\',\'polkit\'],check=True)\n subprocess.run([\'runuser\',\'-u\',\'tester\',\'--\',\'dbus-run-session\',\'--\',\'xvfb-run\',\'-a\',\'python3\',\'/tmp/dainet-test/public-paid-desktop-guest.py\',*sys.argv[1:]],check=True)\nfinally:\n rule.unlink();subprocess.run([\'systemctl\',\'restart\',\'polkit\'],check=True)\n'
    output=guest.command('sudo','python3','-c',script,mode,model_root,prompt,expected,timeout=1500 if mode in ('pipeline','hybrid') else 720).stdout
    return json.loads(next(line for line in reversed(output.splitlines()) if line.startswith('{')))

def config(*, registry, bootstrap, identities, data, cache, socket, listen,
           sharing=True, profile=None, fingerprint=None, rpc_port=None):
    # Private model validation first; public execution follows the same exact
    # registry policy and real governed assignment. Never use production mode.
    mode = 'public-testnet' if profile else 'private'
    text = f'''schema_version = 1
mode = {json.dumps(mode)}
production_enabled = false
sharing = {str(sharing).lower()}
data_dir = {json.dumps(str(data))}
cache_dir = {json.dumps(str(cache))}
socket_path = {json.dumps(str(socket))}
storage_quota = 1073741824
'''
    if profile:
        text += f'trusted_profile_fingerprint = {json.dumps(fingerprint)}\n'
    if rpc_port:
        text += f'consensus_rpc = "127.0.0.1:{rpc_port}"\n'
    text += f'''
[network]
mode = {json.dumps(mode)}
serve_storage = true
serve_compute = {str(sharing).lower()}
listen = {json.dumps(listen)}
bootstrap = {json.dumps(bootstrap)}
allowlist = {json.dumps(identities)}

[resources]
enabled = true
cores = 2
ram_bytes = 2147483648
reserve_ram_bytes = 268435456
max_jobs = 1
max_seconds = 600
pause_on_battery = false
ingress_bytes_per_second = 67108864
egress_bytes_per_second = 67108864

[public_pipeline_pricing]
stage_numerator = 1
stage_denominator = 1
verification_numerator = 1
verification_denominator = 1

[public_validation_pricing]
run_numerator = 1
run_denominator = 1
verification_numerator = 1
verification_denominator = 1

[public_pricing]
inference_numerator = 1
inference_denominator = 1
verification_numerator = 1
verification_denominator = 1
'''
    for name, values in [('registry', registry), ('network_profile', profile)]:
        if values is not None:
            text += f'\n[{name}]\n'
            for key, value in values.items():
                if value is not None:
                    text += f'{key} = {json.dumps(value)}\n'
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--package', type=Path, required=True, help='Development-signed candidate copy')
    parser.add_argument('--keyring', type=Path, required=True, help='Disposable development keyring')
    parser.add_argument('--live-vms', type=Path, help='Reuse the runner private disposable VMs before public trust is installed')
    parser.add_argument('--reuse-models', action='store_true', help='Reverify existing complete model caches before role execution')
    parser.add_argument('--offline-models', action='store_true', help='Seed a verified model-cache snapshot; does not test peer model transfer')
    parser.add_argument('--base-vms', type=Path, help='Clone stopped private-only VM fixtures from an earlier run')
    parser.add_argument('--upgrade-private-base',action='store_true',help='Upgrade only newly cloned private fixtures to this candidate, preserving their identities and model caches')
    parser.add_argument('--governed-registry', action='store_true', help='Explicit schema-4/application-6 candidate paid runtime with independent broker verification')
    parser.add_argument('--equivalent-quorums', action='store_true', help='Explicit new schema-5/application-7 chain with rules-6 equivalent-decision handling; requires --governed-registry')
    parser.add_argument('--scoped-retirement', action='store_true', help='Explicit schema-6/application-8 rules-7 candidate; requires --governed-registry')
    parser.add_argument('--pipeline',action='store_true',help='Actual fixed two-stage CPU model with finite parent funding; requires --governed-registry')
    parser.add_argument('--pipeline-model', type=Path, help='Reviewed model directory with import.json and fixed pipeline artifacts')
    parser.add_argument('--pipeline-prompt', default='hello')
    parser.add_argument('--pipeline-expected', help='Expected two-token output for the supplied pipeline model')
    parser.add_argument('--hybrid',action='store_true',help='With --pipeline, run stage one locally without payment')
    parser.add_argument('--cancel-funded', action='store_true',
                        help='Stop the quoted provider, cancel a finalized hold and verify the exact deadline refund')
    parser.add_argument('--validation',action='store_true',help='Fund the fixed proposed-model suite under rules 8 without prior admission; requires --governed-registry')
    parser.add_argument('--desktop-paid', action='store_true', help='Exercise real installed GTK quote cancellation, approval, result/history and earned-balance display')
    parser.add_argument('--keep-on-failure', action='store_true', help='Retain only these disposable VMs for diagnosis after failure')
    parser.add_argument('--state', type=Path, required=True, help='New private output directory inside workspace')
    args = parser.parse_args()
    if args.upgrade_private_base and (not args.base_vms or args.live_vms):parser.error('--upgrade-private-base requires stopped --base-vms and forbids --live-vms')
    if args.scoped_retirement and not args.governed_registry:parser.error('--scoped-retirement requires --governed-registry')
    if args.equivalent_quorums and not args.governed_registry:
        parser.error('--equivalent-quorums requires --governed-registry')
    if args.validation and not args.governed_registry:parser.error('--validation requires --governed-registry')
    if args.pipeline and (not args.governed_registry or args.validation):parser.error('--pipeline requires --governed-registry and forbids --validation')
    if args.hybrid and not args.pipeline:parser.error('--hybrid requires --pipeline')
    if args.cancel_funded and (args.desktop_paid or args.pipeline or args.validation):
        parser.error('--cancel-funded requires the ordinary management inference route')
    if args.pipeline_model and (not args.pipeline or not args.pipeline_expected):
        parser.error('--pipeline-model requires --pipeline and an independently expected two-token output')
    if not args.pipeline_model and (args.pipeline_expected or args.pipeline_prompt != 'hello'):
        parser.error('Custom pipeline output and prompt require --pipeline-model')
    pipeline_expected = args.pipeline_expected or 'world world'
    pipeline_files = []
    if args.pipeline_model:
        for name in ('import.json', 'config.json', 'tokenizer.json', 'stage1.safetensors', 'stage2.safetensors'):
            path = args.pipeline_model / name
            if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= 16 * 1024**2:
                parser.error(f'Invalid fixed pipeline input: {name}')
            pipeline_files.append(path)
        if sum(p.stat().st_size for p in pipeline_files[1:]) > 16 * 1024**2:
            parser.error('Pipeline artifacts exceed the fixed adapter size limit')
    guest_count = 11 if args.pipeline and not args.hybrid else 10
    if not args.live_vms:
        vm.check_guest_capacity(guest_count)
    os.umask(0o077)
    state = args.state.resolve()
    state.relative_to(ROOT)
    assert not state.exists(), 'preserve previous run'
    assert hashlib.sha256(ENGINE.read_bytes()).hexdigest() == '348463586476e618b41fa69bfe1c83b9327482d01687a5bf37a741c6aa97d8d3'
    package = args.package.resolve(strict=True)
    keyring = args.keyring.resolve(strict=True)
    for path in [Path(str(package) + '.sha256'), Path(str(package) + '.sha256.asc'),
                 RELEASE / 'examples/execute-funded-fixture', vm.RUNTIME_FIXTURES]:
        assert path.is_file(), path
    version = run(['dpkg-deb', '-f', package, 'Version']).stdout.strip()
    state.mkdir(parents=True, mode=0o700)
    processes, logs, guests = [], [], []
    short = Path('/tmp') / ('dp-' + secrets.token_hex(5))
    short.mkdir(mode=0o700)
    result = {'scope': 'controlled local VMs and loopback consensus',
              'independent_operators': False, 'public_network_acceptance': False,
              'governed_registry': args.governed_registry,
              'equivalent_quorums': args.equivalent_quorums,
              'pipeline':args.pipeline,'hybrid':args.hybrid,'validation':args.validation,'scoped_retirement':args.scoped_retirement,'desktop_paid':args.desktop_paid,
              'upgraded_private_fixture_clones':args.upgrade_private_base,
              'package_sha256': hashlib.sha256(package.read_bytes()).hexdigest(),
              'success': False}

    def start(argv, name):
        log = (state / (name + '.log')).open('xb')
        logs.append(log)
        child = subprocess.Popen(list(map(str, argv)), stdout=log, stderr=subprocess.STDOUT)
        processes.append(child)
        return child

    def management(guest, action, body=None):
        if body is None:
            text = guest.cli('management', action).stdout
        else:
            # SSH command text is shell quoted; JSON is passed as a Python argv,
            # never evaluated as shell code or printed alongside credentials.
            script = 'import subprocess,sys; p=subprocess.run(["sudo","dainet","management",sys.argv[1]],input=sys.argv[2],text=True,capture_output=True); print(p.stdout); print(p.stderr,file=sys.stderr); sys.exit(p.returncode)'
            text = guest.command('python3', '-c', script, action, json.dumps(body), timeout=90).stdout
        value = json.loads(text)
        assert value['ok'], value
        return value['result']

    def install(guest):
        wait(lambda: guest.command('true', check=False, timeout=10).returncode == 0,
             f'VM {guest.index} SSH', seconds=240)
        guest.command('sudo', 'cloud-init', 'status', '--wait', timeout=180)
        guest.command('mkdir', '-p', '/tmp/dainet-test')
        if args.base_vms or args.live_vms:
            # This resume optimization applies only before a public profile was
            # ever installed. Never erase/re-pin an existing trust journal.
            base_config = guest.command('sudo','cat','/etc/dainet/config.toml').stdout
            assert 'mode = \"private\"' in base_config and 'network_profile' not in base_config
            expected = hashlib.sha256((RELEASE/'dainetd').read_bytes()).hexdigest()
            actual = guest.command('sha256sum','/usr/bin/dainetd').stdout.split()[0]
            if actual!=expected and args.upgrade_private_base:
                original=json.loads(guest.cli('identity','show','--json').stdout)
                guest.copy_to(package,str(package)+'.sha256',str(package)+'.sha256.asc',ROOT/'dist/install.py',keyring)
                guest.command('sudo','python3','/tmp/dainet-test/install.py','/tmp/dainet-test/'+package.name,'--version',version,'--keyring','/tmp/dainet-test/'+keyring.name,timeout=600)
                actual=guest.command('sha256sum','/usr/bin/dainetd').stdout.split()[0]
                assert json.loads(guest.cli('identity','show','--json').stdout)==original,'fixture upgrade changed identity'
                assert guest.command('sudo','cat','/etc/dainet/config.toml').stdout==base_config,'fixture upgrade changed configuration'
            assert actual == expected, 'resume candidate binary mismatch'
            guest.identity = json.loads(guest.cli('identity','show','--json').stdout)
            print(f'VM {guest.index}: stopped private candidate fixture resumed', flush=True)
            return
        guest.copy_to(package, str(package)+'.sha256', str(package)+'.sha256.asc',
                      ROOT/'dist/install.py', keyring, vm.RUNTIME_FIXTURES)
        guest.command('sudo', 'python3', '/tmp/dainet-test/install.py',
                      '/tmp/dainet-test/'+package.name, '--version', version,
                      '--keyring', '/tmp/dainet-test/'+keyring.name, timeout=600)
        guest.command('tar', '-xf', '/tmp/dainet-test/runtime-fixtures.tar', '-C', '/tmp/dainet-test')
        guest.command('sudo', 'apt-get', 'update', timeout=300)
        guest.command('sudo', 'apt-get', '-y', '--no-install-recommends', 'install', 'python3-venv', timeout=300)
        guest.command('sudo', 'dainet-install-runtime', '--offline', '--wheelhouse', '/tmp/dainet-test/ml-wheels', timeout=600)
        guest.identity = json.loads(guest.cli('identity', 'show', '--json').stdout)
        print(f'VM {guest.index}: candidate, CPU runtime and fresh identity installed', flush=True)

    try:
        if args.base_vms:
            base = args.base_vms.resolve(strict=True)
            base.relative_to(ROOT)
            assert not run(['docker','ps','-q','--filter',f'name=dainet-three-peer-{base.name}-vm']).stdout.strip(), 'base VMs must be stopped'
        for index in range(guest_count):
            if args.live_vms:
                source = args.live_vms.resolve(strict=True)
                source.relative_to(ROOT)
                guest = vm.Guest.__new__(vm.Guest)
                guest.index = index+1
                guest.folder = source / f'vm{index+1}'
                guest.container = f'dainet-three-peer-{source.name}-vm{index+1}'
                guest.ssh_key = guest.folder / 'ssh'
                details = json_run(['docker','inspect',guest.container])[0]
                command = ' '.join(details['Config']['Cmd'])
                guest.ssh_port = int(re.search(r'hostfwd=tcp:127.0.0.1:(\d+)-:22',command)[1])
                guest.peer_port = int(re.search(r'hostfwd=tcp:127.0.0.1:(\d+)-:4011',command)[1])
                guest.ssh = ['ssh','-i',str(guest.ssh_key),'-p',str(guest.ssh_port),'-o','BatchMode=yes','-o','IdentitiesOnly=yes','-o',f'UserKnownHostsFile={guest.folder}/known_hosts','tester@127.0.0.1']
                guests.append(guest)
                continue
            if args.base_vms:
                vm.VM_IMAGE = base / f'vm{index+1}' / 'disk.qcow2'
                assert vm.VM_IMAGE.is_file() and not vm.VM_IMAGE.is_symlink()
            guests.append(vm.Guest(state, index+1, port(), port(), state.name))
        parallel(install, guests)
        requester, provider = guests[:2]
        reviewers, adjudicators = guests[2:6], guests[6:10]
        # Two authenticated finality-serving nodes, each backed by a different
        # actual validator; four validators remain necessary for consensus quorum.
        servers = []
        for index in range(2):
            folder = state / f'query-{index}'
            folder.mkdir(mode=0o700)
            env = dict(os.environ, XDG_DATA_HOME=str(folder/'data'), XDG_CACHE_HOME=str(folder/'cache'), XDG_RUNTIME_DIR=str(short/f'q{index}'))
            for key in ('XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                Path(env[key]).mkdir(mode=0o700)
            path = folder/'config.toml'
            run([RELEASE/'dainet', '--config', path, 'init', '--user'], env=env)
            identity = json_run([RELEASE/'dainet', '--config', path, 'identity', 'show', '--json'])
            servers.append({'folder':folder, 'config':path, 'identity':identity, 'port':port(), 'env':env})
        identities = [g.identity['node_id'] for g in guests] + [s['identity']['node_id'] for s in servers]
        registry = {'network':'controlled-paid-vms', 'proposers':[(requester if args.validation else provider).identity['node_id']],
                    'validators':sorted(g.identity['node_id'] for g in reviewers), 'quorum':3, 'allow_validation':True}
        bootstrap = [f"/ip4/10.0.2.2/tcp/{s['port']}/p2p/{s['identity']['peer_id']}" for s in servers]
        bootstrap += [f"/ip4/10.0.2.2/tcp/{g.peer_port}/p2p/{g.identity['peer_id']}" for g in guests[:6]]

        def configure_guest(guest, profile=None, fingerprint=None):
            text = config(registry=registry, bootstrap=bootstrap, identities=identities,
                          data='/var/lib/dainet', cache='/var/cache/dainet/models', socket='/run/dainet/control.sock',
                          listen=['/ip4/10.0.2.15/tcp/4011'], profile=profile, fingerprint=fingerprint)
            guest.write_root_file('/etc/dainet/config.toml', text)
            guest.cli('config', 'validate')
            guest.command('sudo', 'systemctl', 'restart', 'dainet-runtime', 'dainet')
        parallel(configure_guest, guests)
        wait(lambda: all(len(json.loads(g.cli('peer','list','--json').stdout)['peers']) >= 5 for g in guests), 'private model staging peers', seconds=120)
        model_source=requester if args.validation else provider
        if args.pipeline:
            model_source.copy_to(RELEASE/'examples/execute-funded-fixture')
            directory = '/tmp/dainet-test/pipeline'
            if pipeline_files:
                model_source.command('mkdir', directory)
                model_source.copy_to(*pipeline_files)
                model_source.command('mv', *('/tmp/dainet-test/'+p.name for p in pipeline_files), directory)
                result['model_scope'] = 'operator-supplied fixed two-stage model'
                result['pipeline_input_sha256'] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in pipeline_files}
            else:
                model_source.command('/opt/dainet/runtime/venv/bin/python3','/usr/lib/dainet/runtime/make_fixture.py',directory,'--pipeline')
                result['model_scope'] = 'project-generated untrained fixed GPT2 stage fixture'
            model_source.command('chmod','-R','a+rX',directory)
            model_root=json.loads(model_source.cli('model','import',directory+'/import.json',directory).stdout)['root']
        else:
            spec = json.loads((vm.SMOLLM/'import.json').read_text())
            spec['validation_suite'] = 'smollm2-pinned-greedy-v1'
            import_spec = state/'import.json'
            write(import_spec, json.dumps(spec))
            model_source.copy_to(import_spec, vm.SMOLLM/'config.json', vm.SMOLLM/'model.safetensors', vm.SMOLLM/'tokenizer.json', RELEASE/'examples/execute-funded-fixture')
            # Downloaded fixture files may be private to the staging user. The
            # installed CLI deliberately imports as the unprivileged node owner.
            # These exact public model artifacts need read access; keys and other
            # staged files retain their original permissions.
            model_source.command('chmod','0644', *('/tmp/dainet-test/'+name for name in
                             ('import.json','config.json','model.safetensors','tokenizer.json')))
            model_root = json.loads(model_source.cli('model','import','/tmp/dainet-test/import.json','/tmp/dainet-test').stdout)['root']
        admission=json.loads(model_source.cli('model','admission',model_root).stdout)
        if admission['state']=='unproposed':model_source.cli('model','propose',model_root)
        else:assert admission['state'] in ('pending','admitted'), admission
        def fetch(guest):
            guest.cli('model','fetch',model_root,model_source.identity['peer_id'],timeout=600)
            guest.cli('model','sync',model_root,model_source.identity['peer_id'])
        if args.reuse_models:
            for guest in guests:
                health=json.loads(guest.cli('model','health',model_root).stdout)
                assert health['verified_chunks']==health['total_chunks'] and health['total_chunks']>0, health
                if guest is not model_source:guest.cli('model','sync',model_root,model_source.identity['peer_id'])
            result['model_staging']='existing caches reverified; peer download not tested'
        elif args.offline_models:
            # Copy only a clean stopped content cache, never identity, registry,
            # trust, job or credit state. Every receiver checks the signed model
            # and all chunk hashes through the real daemon before validation.
            model_source.command('sudo','systemctl','stop','dainet')
            model_source.command('sudo','tar','-C','/var/cache/dainet/models','-cf','/tmp/dainet-test/model-cache.tar','.')
            model_source.command('sudo','chown','tester:tester','/tmp/dainet-test/model-cache.tar')
            model_source.copy_from('/tmp/dainet-test/model-cache.tar', state/'model-cache.tar')
            model_source.command('sudo','systemctl','start','dainet')
            def seed(guest):
                guest.copy_to(state/'model-cache.tar')
                guest.command('sudo','systemctl','stop','dainet')
                guest.command('sudo','mv','/var/cache/dainet/models',f'/var/cache/dainet/models-before-{state.name}')
                guest.command('sudo','install','-d','-m','0700','-o','dainet','-g','dainet','/var/cache/dainet/models')
                guest.command('sudo','tar','-C','/var/cache/dainet/models','-xf','/tmp/dainet-test/model-cache.tar')
                guest.command('sudo','chown','-R','dainet:dainet','/var/cache/dainet/models')
                guest.command('rm','/tmp/dainet-test/model-cache.tar')
                guest.command('sudo','systemctl','start','dainet')
                health=json.loads(guest.cli('model','health',model_root).stdout)
                assert health['verified_chunks']==health['total_chunks'] and health['total_chunks']>0, health
                guest.cli('model','sync',model_root,model_source.identity['peer_id'])
            parallel(seed,[g for g in guests if g is not model_source])
            result['model_staging']='verified offline cache; peer download not tested'
        else:
            parallel(fetch, [g for g in guests if g is not model_source], count=3)
        if args.validation:
            assert all(json.loads(g.cli('model','admission',model_root).stdout)['state']=='pending' for g in guests)
            result['model_admission_before']='pending; no admission votes generated'
        else:
            parallel(lambda g: g.cli('model','validate',model_root,timeout=600), reviewers)
            parallel(lambda g: g.cli('model','sync',model_root,','.join(r.identity['peer_id'] for r in reviewers if r is not g)), guests)
            assert all(json.loads(g.cli('model','admission',model_root).stdout)['state']=='admitted' for g in guests)
            print('ACTUAL_MODEL_REGISTRY_VALIDATION_PASS', flush=True)
        work = json.loads(model_source.command('sudo','runuser','-u','dainet','--','/tmp/dainet-test/execute-funded-fixture','--pipeline-spec' if args.pipeline else '--validation-spec' if args.validation else '--spec',model_root).stdout)

        homes, rpcs, p2ps, keys, ids = [], [], [], [], []
        for index in range(4):
            home = short/f'v{index}'
            home.mkdir(mode=0o700)
            run([ENGINE,'init','--home',home])
            key = json.loads((home/'config/priv_validator_key.json').read_text())
            write(home/'governance.hex', base64.b64decode(key['priv_key']['value'])[:32].hex())
            (home/'governance.key').write_bytes(base64.b64decode(key['priv_key']['value'])[:32])
            (home/'governance.key').chmod(0o600)
            homes.append(home); rpcs.append(port()); p2ps.append(port()); keys.append(key['pub_key'])
            ids.append(run([ENGINE,'show-node-id','--home',home]).stdout.strip())
        specification = {'schema_version':7 if args.validation or args.pipeline else 5 if args.scoped_retirement else (4 if args.equivalent_quorums else (3 if args.governed_registry else 1)),'network_seed':secrets.token_hex(32),
            'governance':{'review_blocks':3,'voting_blocks':12,'activation_delay_blocks':3,'min_members':4,'max_members':16,
                          'members':[{'operator':hashlib.sha256(f'controlled-{i}'.encode()).hexdigest(),'key':'ed25519:'+base64.b64decode(k['value']).hex()} for i,k in enumerate(keys)]},
            'assignment':{'policy':secrets.token_hex(32),'epoch':1,'model':work['model'],'runtime':work['runtime'],'suite':work['suite'],
                          'reviewers':[g.identity['node_id'] for g in reviewers], 'adjudicators':[g.identity['node_id'] for g in adjudicators],
                          'challenge_blocks':20,'maximum_lifetime_blocks':180 if args.cancel_funded else 10000},
            'allocations':[{'account':requester.identity['node_id'],'amount':1000}], 'registry':registry}
        # The spec example emits raw hex commitments (not content-ID prefixes).
        specification['assignment']['model'] = specification['assignment']['model'].removeprefix('blake3:')
        spec_path, genesis_path = state/'genesis-spec.json', state/'genesis.pb'
        write(spec_path,json.dumps(specification))
        bootstrap_tool = RELEASE/'dainet-public-bootstrap'
        summary = json_run([bootstrap_tool,'generate',spec_path,genesis_path])
        genesis = json.loads((homes[0]/'config/genesis.json').read_text())
        genesis.update(chain_id=summary['chain_id'],initial_height='1',app_state={'reference_genesis':genesis_path.read_bytes().hex()})
        genesis['validators'] = [{'address':hashlib.sha256(base64.b64decode(k['value'])).hexdigest()[:40].upper(),'pub_key':k,'power':'1','name':f'controlled-{i}'} for i,k in enumerate(keys)]
        genesis['consensus_params']['block']['max_bytes']='524288'
        genesis['consensus_params']['evidence']['max_bytes']='65536'
        for i,home in enumerate(homes):
            (home/'config/genesis.json').write_text(json.dumps(genesis))
            consensus.configure(home/'config/config.toml', {
                ('','proxy_app'):f'unix://{home}/abci.sock',('','log_level'):'error',
                ('rpc','laddr'):f'tcp://127.0.0.1:{rpcs[i]}',('p2p','laddr'):f'tcp://127.0.0.1:{p2ps[i]}',
                ('p2p','persistent_peers'):','.join(f'{ids[j]}@127.0.0.1:{p2ps[j]}' for j in range(4) if j!=i),
                ('p2p','addr_book_strict'):False,('p2p','allow_duplicate_ip'):True,('p2p','pex'):False,
                ('consensus','timeout_commit'):'1s',('consensus','timeout_propose'):'2s'})
            start([RELEASE/'dainet-consensus-adapter','--reference',genesis_path,home/'app.db',home/'abci.sock'],f'app-{i}')
            wait(lambda: (home/'abci.sock').exists(), 'ABCI socket')
            start([ENGINE,'start','--home',home],f'consensus-{i}')
        def height(): return int(rpc(rpcs[0],'status')['sync_info']['latest_block_height'])
        wait(lambda: height()>=4,'four-validator chain')
        def tool(action, index=0, *extra):
            return json_run([bootstrap_tool,action,genesis_path,homes[index]/'app.db',*extra])
        def broadcast(tx):
            reply=rpc(rpcs[0],'broadcast_tx_commit?tx=0x'+tx)
            assert reply['check_tx']['code']==0 and reply['tx_result']['code']==0, reply
        proposal=tool('propose',0,homes[0]/'governance.key')
        broadcast(proposal['tx'])
        wait(lambda: tool('status')['height']>=tool('status')['pending'][0]['vote_start'],'voting window')
        for i in range(3): broadcast(tool('vote',i,homes[i]/'governance.key',proposal['proposal'])['tx'])
        wait(lambda: tool('status')['work_policy_enabled'],'governed work approval',seconds=180)
        h=height()
        checkpoint=rpc(rpcs[0],f'commit?height={h}')['signed_header']['commit']['block_id']['hash'].lower()
        profile={'schema_version':summary['profile_schema_version'],'kind':'invited-testnet','network_id':registry['network'],
                 'genesis_hash':summary['genesis_hash'],'chain_id':summary['chain_id'],'checkpoint_height':h,'trusted_checkpoint':checkpoint,
                 'trust_period_seconds':86400,'maximum_header_age_seconds':30,
                 'reservation_genesis':summary['reservation_genesis'],'work_policy':summary['work_policy'],
                 'protocol':summary['protocol'],'bootstrap':bootstrap,'relays':[],'finality_sources':[],
                 'finality_peers':[s['identity']['node_id'] for s in servers],'registry_policy':summary['registry_policy']}
        write(state/'profile-input.json',json.dumps(profile))
        fingerprint=run([RELEASE/'dainet-profile-generate',state/'profile-input.json',state]).stdout.strip()
        profile=json.loads((state/'network-profile.json').read_text())
        for i,server in enumerate(servers):
            text=config(registry=registry,bootstrap=bootstrap,identities=identities,
                        data=Path(server['env']['XDG_DATA_HOME'])/'dainet',cache=Path(server['env']['XDG_CACHE_HOME'])/'dainet',
                        socket=Path(server['env']['XDG_RUNTIME_DIR'])/'control.sock',listen=[f"/ip4/127.0.0.1/tcp/{server['port']}"],
                        sharing=False,profile=profile,fingerprint=fingerprint,rpc_port=rpcs[i])
            server['config'].write_text(text)
            run([RELEASE/'dainet','--config',server['config'],'config','validate'])
            start([RELEASE/'dainetd','--config',server['config']],f'query-{i}')
        parallel(lambda g:configure_guest(g,profile,fingerprint),guests)
        def funded_state():
            credits=management(requester,'credits')
            return credits.get('public_account', {}).get('status') == 'finalized'
        wait(funded_state,'requester verifies its genesis allocation',seconds=180)
        if args.pipeline:
            before=management(requester,'credits')['public_account']
            if args.desktop_paid:
                gui=desktop(requester,'hybrid' if args.hybrid else 'pipeline',model_root,args.pipeline_prompt,pipeline_expected)
                result['desktop_requester']=gui
                parent_id=gui['parent']
            else:
                preview=management(requester,'public-pipeline-preview',{'root':model_root,'prompt':args.pipeline_prompt,'max_tokens':2,'maximum_debit':40,'stage_debit':10,'hybrid':args.hybrid,'providers':[provider.identity['node_id']] if args.hybrid else [provider.identity['node_id'],guests[10].identity['node_id']]})
                parent_id=preview['id']
                result['pipeline_preview']={k:v for k,v in preview.items() if k!='parent_hex'}
                assert management(requester,'credits')['public_account']['available']==before['available']
                management(requester,'public-pipeline-approve',{'id':parent_id,'parent_hex':preview['parent_hex'],'maximum_debit':40,'accept':True})
            last={}
            def pipeline_settled():
                nonlocal last
                last=management(requester,'public-pipeline-status',{'id':parent_id})
                assert last['status'] not in ('STOPPED','EXPIRED'),last
                return last['status']=='COMPLETED'
            wait(pipeline_settled,'actual paid pipeline stages and independent settlement',seconds=1200)
            assert last['finality'] and last['text'].strip()==pipeline_expected and len(last['stages'])==4,last
            assert last['allocated_ceiling']==(20 if args.hybrid else 40),last
            assert 0<last['charged']<=last['allocated_ceiling'] and last['charged']+last['refunded']<=last['allocated_ceiling'],last
            for stage in last['stages']:
                assert stage['completed'],stage
                if args.hybrid and stage['stage']==1:assert not stage['intent'] and stage['outcome'] is None,stage
                else:assert stage['intent'] and stage['outcome']['accepted'] and stage['outcome']['finality'],stage
            after=management(requester,'credits')['public_account']
            assert after['available']==before['available']-last['charged'],(before,after,last)
            requester.command('sudo','systemctl','restart','dainet')
            assert management(requester,'public-pipeline-status',{'id':parent_id})==last
            result['pipeline']=last;result['restart_preserved_result']=True
            result['accounts']=[management(g,'credits')['public_account'] for g in guests]
            assert sum(a['available'] for a in result['accounts'])==1000,result['accounts']
            result['success']=True
            print('CONTROLLED_INSTALLED_PAID_HYBRID_PIPELINE_PASS' if args.hybrid else 'CONTROLLED_INSTALLED_PAID_TWO_PROVIDER_PIPELINE_PASS',flush=True)
            return
        prompt='What is the capital of France?'
        if args.desktop_paid:
            gui=desktop(requester,'validation' if args.validation else 'spend',model_root);result['desktop_requester']=gui
            quote={'intent':gui['intent']}
            result['desktop_provider']=desktop(provider,'earned',model_root)
        elif args.validation:
            quote=management(requester,'public-validation-quote',{'root':model_root,'budget':40,'provider':provider.identity['node_id']})
            assert quote['work_class']=='validation' and quote['units']=='completed_suite_executions',quote
            assert quote['maximum_debit']==40,quote
            result['quote']={k:v for k,v in quote.items() if k!='plan_hex'}
            result['submitted']=management(requester,'public-validation-submit',{'plan_hex':quote['plan_hex'],'intent':quote['intent'],'maximum_debit':40,'accept':True})
            print('REAL_SIGNED_VALIDATION_QUOTES_AND_APPROVED_FUNDING_SUBMITTED',flush=True)
        else:
            quote=management(requester,'public-quote',{'root':model_root,'prompt':prompt,'max_tokens':32,'budget':40,
                                                     'provider':provider.identity['node_id'],'mode':'community'})
            assert quote['maximum_debit']==40, quote
            result['quote']={k:v for k,v in quote.items() if k!='plan_hex'}
            approval={'plan_hex':quote['plan_hex'],'intent':quote['intent'],'maximum_debit':40,'accept':True,'prompt':prompt}
            if args.cancel_funded:
                before = management(requester, 'credits')['public_account']['available']
                provider.command('sudo', 'systemctl', 'stop', 'dainet')
            submitted=management(requester,'public-quote-submit',approval)
            result['submitted']=submitted
            print('REAL_SIGNED_QUOTES_AND_APPROVED_FUNDING_SUBMITTED',flush=True)
            if args.cancel_funded:
                identity = {'intent': quote['intent']}
                reserved = quote['reserved']
                assert 0 < reserved <= approval['maximum_debit']
                def available():
                    account = management(requester, 'credits')['public_account']
                    return account['available'] if account.get('status') == 'finalized' else None
                wait(lambda: available() == before - reserved, 'finalized hold before cancellation', seconds=90)
                pending = management(requester, 'public-request-status', identity)
                deadline = pending['settlement_deadline_height']
                cancellation = management(requester, 'public-cancel', dict(identity, accept=True))
                assert not cancellation['finality']
                wait(lambda: management(requester,'public-request-status',identity)['status'] == 'CANCELLED_AWAITING_SETTLEMENT',
                     'ordered cancellation before deadline', seconds=90)
                assert available() == before - reserved
                requester.command('sudo', 'systemctl', 'restart', 'dainet')
                wait(lambda: management(requester,'public-request-status',identity)['status'] == 'CLOSED_WITHOUT_RESULT',
                     'deadline settlement after requester restart', seconds=420)
                closed = management(requester, 'public-request-status', identity)
                assert closed['finality'] and not closed['accepted'] and closed['cancel_requested']
                assert closed['finalized_height'] >= deadline and closed['charged'] == 0 and closed['refunded'] == reserved
                wait(lambda: available() == before, 'exact finalized refund', seconds=60)
                result.update(success=True, cancelled_hold=closed, reserved=reserved)
                return
        last={}
        def settled():
            nonlocal last
            last=management(requester,'public-request-status',{'intent':quote['intent']})
            if last.get('status') in ('CLOSED_WITHOUT_RESULT','EXPIRED_UNFUNDED','CANCELLED_BEFORE_SIGNING'):
                raise AssertionError(last)
            return last.get('status')=='COMPLETED'
        wait(settled,'actual paid execution and role settlement',seconds=600)
        assert last['accepted'] and last['finality'],last
        assert ('model suite verdict: passed' if args.validation else 'Paris') in last['text'],last
        if args.validation:
            assert all(json.loads(g.cli('model','admission',model_root).stdout)['state']=='pending' for g in guests)
            result['model_admission_after']='pending; paid validation grants no admission'
        assert 0 < last['charged'] <= 40 and last['charged'] + last['refunded'] == 40, last
        result['request']=last
        requester.command('sudo','systemctl','restart','dainet')
        recovered=management(requester,'public-request-status',{'intent':quote['intent']})
        assert recovered == last, (last, recovered)
        result['restart_preserved_result']=True
        result['accounts']=[management(g,'credits')['public_account'] for g in guests]
        result['success']=True
        print('CONTROLLED_INSTALLED_PAID_VALIDATION_LIFECYCLE_PASS' if args.validation else 'CONTROLLED_INSTALLED_PAID_REFERENCE_LIFECYCLE_PASS',flush=True)
    finally:
        (state/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        for guest in guests:
            try:
                (state/f'vm{guest.index}-services.log').write_text(guest.logs() or '')
            except Exception as error:
                print(f'VM {guest.index}: log collection failed: {type(error).__name__}',flush=True)
            if result['success'] or not args.keep_on_failure:
                guest.close()
        for child in reversed(processes):
            if child.poll() is None:
                child.terminate()
                try: child.wait(10)
                except subprocess.TimeoutExpired: child.kill(); child.wait(5)
        for log in logs: log.close()
        # Consensus journals/ephemeral keys remain private for debugging. Export
        # only reviewed public evidence; never copy this entire directory to docs.
        print(f'Private run state: {state}; consensus scratch: {short}',flush=True)


if __name__=='__main__':
    main()
