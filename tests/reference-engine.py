#!/usr/bin/env python3
"""Actual governed-reference engine test; four local validators, no public claim."""
import argparse
import base64
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import urllib.request
import urllib.error

ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('consensus_fixture',ROOT/'tests/consensus-engine.py')
helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
ENGINE=ROOT/'.build/tools/cometbft-v0.38.25'
ADAPTER=ROOT/'target/debug/dainet-consensus-adapter'
DRIVER=ROOT/'target/debug/examples/reference-driver'
EVIDENCE=ROOT/'.build/reference-engine-evidence'

def run():
    global EVIDENCE
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--catalog',action='store_true',help='Application 9/rules 8 concurrent governed slots and source proofs')
    parser.add_argument('--client-proofs',action='store_true')
    parser.add_argument('--recovery-headers',action='store_true',help='Actual historical header transport independent of application proof/checkpoint retention')
    parser.add_argument('--registry',action='store_true',help='v6 governed registry replacement and authenticated peer bundle')
    parser.add_argument('--equivalent-quorums',action='store_true',help='Explicit v7/rules-6 chain; includes governed registry and funded-history verification')
    parser.add_argument('--scoped-retirement',action='store_true',help='Explicit application-8/rules-7; terminal hold/account/authority retirement and archive recovery')
    parser.add_argument('--retention',action='store_true',help='Exercise local 64-block checkpoint/archive boundaries on an explicit rules-6 chain')
    parser.add_argument('--rotation',action='store_true',help='v5 delayed assignment replacement, old funded controls and history proofs')
    parser.add_argument('--controls',action='store_true',help='reference v3 role controls and client proofs')
    parser.add_argument('--evidence-dir',type=Path,help='New evidence directory, preserving prior campaign outputs')
    args=parser.parse_args()
    if args.scoped_retirement:
        args.equivalent_quorums=True
        args.retention=True
    if args.retention and not args.equivalent_quorums:
        parser.error('--retention requires --equivalent-quorums')
    if args.evidence_dir:
        assert not args.evidence_dir.exists(),'Evidence directory already exists'
        EVIDENCE=args.evidence_dir
    args.registry = args.registry or args.equivalent_quorums
    args.rotation = args.rotation or args.registry
    args.controls = args.controls or args.rotation
    args.client_proofs = args.client_proofs or args.controls
    assert hashlib.sha256(ENGINE.read_bytes()).hexdigest()=='348463586476e618b41fa69bfe1c83b9327482d01687a5bf37a741c6aa97d8d3'
    EVIDENCE.mkdir(exist_ok=True)
    (EVIDENCE/'result.json').unlink(missing_ok=True)
    work=Path(tempfile.mkdtemp(prefix='dainet-reference-engine-'))
    homes=[work/str(i) for i in range(4)]
    rpc=[helper.port() for _ in homes];p2p=[helper.port() for _ in homes]
    apps={};engines={};logs=[];seeds=[];pubkeys=[];ids=[]
    genesis_file=work/'reference.pb'
    def command(*args):return subprocess.check_output([str(a) for a in args],text=True,timeout=15)
    def driver(mode,i=0,*args):return json.loads(command(DRIVER,mode,genesis_file,homes[i]/'app.db',*args))
    def api(i,path,cached_replay=False):
        try:response=urllib.request.urlopen(f'http://127.0.0.1:{rpc[i]}/{path}',timeout=4)
        except urllib.error.HTTPError as error:response=error
        with response:data=response.read(1_048_577)
        assert len(data)<=1_048_576
        result=json.loads(data)
        if 'error' in result:
            assert cached_replay and result['error'].get('code')==-32603 and result['error'].get('data')=='tx already exists in cache',result
            return result
        return result['result']
    def height(i=0):return int(api(i,'status')['sync_info']['latest_block_height'])
    def start_app(i):
        sock=homes[i]/'abci.sock'
        if sock.exists():sock.unlink()
        log=open(EVIDENCE/f'app-{i}.log','ab');logs.append(log)
        apps[i]=subprocess.Popen([str(ADAPTER),'--reference',*(['--retained-blocks','64'] if args.retention else []),str(genesis_file),str(homes[i]/'app.db'),str(sock)],stdout=log,stderr=log)
        helper.wait(sock.exists,'reference app socket')
    def start_engine(i):
        log=open(EVIDENCE/f'engine-{i}.log','ab');logs.append(log)
        engines[i]=subprocess.Popen([str(ENGINE),'start','--home',str(homes[i])],stdout=log,stderr=log)
    def stop(p):
        if p.poll() is not None:return
        p.terminate()
        try:p.wait(10)
        except subprocess.TimeoutExpired:p.kill();p.wait(5)
    def broadcast(tx):
        result=api(0,'broadcast_tx_commit?tx=0x'+tx)
        assert result['check_tx']['code']==0 and result['tx_result']['code']==0,result
        return int(result['height'])
    try:
        for i,home in enumerate(homes):
            home.mkdir(mode=0o700);command(ENGINE,'init','--home',home)
            key=json.loads((home/'config/priv_validator_key.json').read_text())
            seed=home/'governance.key';seed.write_bytes(base64.b64decode(key['priv_key']['value'])[:32]);seed.chmod(0o600)
            seeds.append(seed);pubkeys.append(key['pub_key']);ids.append(command(ENGINE,'show-node-id','--home',home).strip())
        network=json.loads(command(DRIVER,'init-v9' if args.catalog else 'init-v8' if args.scoped_retirement else 'init-v7' if args.equivalent_quorums else 'init-v6' if args.registry else 'init-v5' if args.rotation else ('init-v3' if args.controls else ('init-v2' if args.client_proofs else 'init')),genesis_file,*seeds))
        genesis=json.loads((homes[0]/'config/genesis.json').read_text())
        genesis['chain_id']=network['chain_id'];genesis['initial_height']='1'
        genesis['app_state']={'reference_genesis':genesis_file.read_bytes().hex()}
        genesis['validators']=[{'address':hashlib.sha256(base64.b64decode(k['value'])).hexdigest()[:40].upper(),'pub_key':k,'power':'1','name':f'controlled-{i}'} for i,k in enumerate(pubkeys)]
        genesis['consensus_params']['block']['max_bytes']='524288';genesis['consensus_params']['evidence']['max_bytes']='65536'
        for i,home in enumerate(homes):
            (home/'config/genesis.json').write_text(json.dumps(genesis))
            helper.configure(home/'config/config.toml',{
                ('','proxy_app'):f'unix://{home}/abci.sock',('','log_level'):'error',
                ('rpc','laddr'):f'tcp://127.0.0.1:{rpc[i]}',('p2p','laddr'):f'tcp://127.0.0.1:{p2p[i]}',
                ('p2p','persistent_peers'):','.join(f'{ids[j]}@127.0.0.1:{p2p[j]}' for j in range(4) if j!=i),
                ('p2p','addr_book_strict'):False,('p2p','allow_duplicate_ip'):True,('p2p','pex'):False,
                ('consensus','timeout_commit'):'500ms',('consensus','timeout_propose'):'2s',
                ('consensus','timeout_prevote'):'500ms',('consensus','timeout_precommit'):'500ms',
            });start_app(i)
        for i in range(4):start_engine(i)
        helper.wait(lambda:min(height(i) for i in range(4))>=3,'four engines commit')
        assert not driver('state')['enabled']
        forbidden=driver('fund',0,11)['tx']
        assert api(0,'broadcast_tx_sync?tx=0x'+forbidden)['code']!=0
        proposal=driver('propose',0,seeds[0]);proposed=broadcast(proposal['tx'])
        helper.wait(lambda:height()>=proposed+2,'review interval')
        for i in range(3):broadcast(driver('vote',0,seeds[i],proposal['proposal'])['tx'])
        helper.wait(lambda:all(driver('state',i)['enabled'] for i in range(4)),'policy activation')
        print('LIVE_REFERENCE_POLICY_QUORUM_PASS',flush=True)
        if args.catalog:
            operator=ROOT/'target/debug/dainet-public-bootstrap'
            slot=driver('catalog-slot')
            proposal=json.loads(command(operator,'propose-assignment',genesis_file,homes[0]/'app.db',seeds[0],slot['path']))
            proposed=broadcast(proposal['tx'])
            status=json.loads(command(operator,'status',genesis_file,homes[0]/'app.db'))
            activation=next(p['activation'] for p in status['pending'] if p['id']==proposal['proposal'])
            helper.wait(lambda:height()>=proposed+2,'catalog review interval')
            for i in range(3):broadcast(driver('vote',0,seeds[i],proposal['proposal'])['tx'])
            helper.wait(lambda:min(driver('state',i)['height'] for i in range(4))>activation,'catalog governance activation')
            (EVIDENCE/'publication-status.json').write_text(json.dumps(json.loads(command(operator,'status',genesis_file,homes[0]/'app.db')),indent=2)+'\n')
            publication=json.loads(command(operator,'publish-assignment',genesis_file,homes[0]/'app.db',slot['path']))
            broadcast(publication['tx'])
            policies=['02'*32,'50'*32]
            helper.wait(lambda:all(driver('state',i)['catalog_enabled']==[{'policy':p,'enabled':True} for p in policies] for i in range(4)),'two enabled catalog slots')
            offers=[]
            for identifier,policy in zip([12,13],policies):
                offer=driver('fund',0,identifier,policy)
                offer['funded_height']=broadcast(offer['tx']);offers.append(offer)
            helper.wait(lambda:all(driver('state',i)['available']==2 for i in range(4)),'concurrent cross-slot reservation')
            for offer in offers:
                replay=api(0,'broadcast_tx_sync?tx=0x'+offer['tx'],cached_replay=True)
                assert 'error' in replay or replay['code']!=0
            def catalog_snapshot(name):
                at=min(height(i) for i in range(4))
                helper.wait(lambda:min(height(i) for i in range(4))>=at+2,'catalog source anchoring headers')
                bundles=[driver('catalog-bundle',i,at,f'127.0.0.1:{rpc[i]}') for i in (0,1)]
                assert len({b['verified_ordered_state_root'] for b in bundles})==1
                for value in bundles:
                    bundle=value['bundle']
                    assert bundle['schema_version']==5 and len(bundle['catalog_slots'])==2 and len(bundle['views'])==2
                    assert sorted(v['policy'] for v in bundle['views'])==policies
                    assert [s['policy'] for s in bundle['catalog_slots']]==policies
                (EVIDENCE/name).write_text(json.dumps(bundles,indent=2)+'\n')
                return at
            funded_snapshot=catalog_snapshot('funded-catalog-bundles.json')
            retirement=json.loads(command(operator,'retire',genesis_file,homes[0]/'app.db',seeds[0]))
            proposed=broadcast(retirement['tx'])
            helper.wait(lambda:height()>=proposed+2,'catalog retirement review interval')
            for i in range(3):broadcast(driver('vote',0,seeds[i],retirement['proposal'])['tx'])
            expected=[{'policy':policies[0],'enabled':False},{'policy':policies[1],'enabled':True}]
            helper.wait(lambda:all(driver('state',i)['catalog_enabled']==expected for i in range(4)),'isolated slot retirement')
            assert all(driver('state',i)['available']==2 for i in range(4))
            retired_snapshot=catalog_snapshot('retired-catalog-bundles.json')
            stop(engines[3]);stop(apps[3]);start_app(3);start_engine(3)
            helper.wait(lambda:height(3)>retired_snapshot,'catalog restart')
            assert driver('state',3)['catalog_enabled']==expected
            helper.wait(lambda:all(driver('state',i)['available']==20 for i in range(4)),'two finite deadline refunds',timeout=90)
            states=[driver('state',i) for i in range(4)]
            assert all(s['catalog_enabled']==expected and s['catalog_policies']==policies for s in states)
            result={'scope':'four controlled loopback validators; actual CometBFT ordering and source RPC proofs against retained ordered roots; not independent operators, daemon P2P, fresh light-client verification or executed ML',
                'application_version':9,'rules':8,'engine_sha256':hashlib.sha256(ENGINE.read_bytes()).hexdigest(),
                'source_base_commit':command('git','-C',ROOT,'rev-parse','HEAD').strip(),
                'source_sha256':{str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [Path(__file__),ROOT/'crates/consensus-adapter/examples/reference-driver.rs',ROOT/'crates/consensus-adapter/src/finality_source.rs',ROOT/'crates/consensus-adapter/src/bin/dainet-public-bootstrap.rs']},
                'two_current_policies':policies,'funded_snapshot_height':funded_snapshot,'retired_snapshot_height':retired_snapshot,
                'funded_heights':[o['funded_height'] for o in offers],'deadlines':[o['deadline'] for o in offers],
                'total_reserved':18,'initial_and_final_available':20,'isolated_retirement':True,'restart':True,'replay_rejected':True,'earned_payments':False,'final_states':states}
            (EVIDENCE/'result.json').write_text(json.dumps(result,indent=2)+'\n')
            print('LIVE_CONCURRENT_CATALOG_FUNDING_SCOPED_PROOFS_RETIREMENT_RESTART_REFUNDS_PASS',flush=True)
            return
        stop(engines[2]);stop(engines[3]);time.sleep(3);halted=height();time.sleep(3)
        assert height()==halted,'two validators advanced without quorum'
        assert driver('state')['available']==20
        start_engine(2);start_engine(3)
        helper.wait(lambda:min(height(i) for i in range(4))>halted,'quorum recovery')
        offer=driver('fund',0,12);funded=broadcast(offer['tx'])
        helper.wait(lambda:all(driver('state',i)['available']==2 for i in range(4)),'reservation replication')
        replay=api(0,'broadcast_tx_sync?tx=0x'+offer['tx'],cached_replay=True)
        assert 'error' in replay or replay['code']!=0
        assert api(0,'broadcast_tx_sync?tx=0x'+driver('fund',0,13)['tx'])['code']!=0
        if args.rotation:
            operator=ROOT/'target/debug/dainet-public-bootstrap'
            replacement=driver('replacement')
            assert api(0,'broadcast_tx_sync?tx=0x'+replacement['tx'])['code']!=0
            proposal=json.loads(command(operator,'propose-assignment',genesis_file,homes[0]/'app.db',seeds[0],replacement['path']))
            proposed=broadcast(proposal['tx'])
            helper.wait(lambda:height()>=proposed+2,'replacement review interval')
            for i in range(3):broadcast(driver('vote',0,seeds[i],proposal['proposal'])['tx'])
            helper.wait(lambda:all(not driver('state',i)['enabled'] for i in range(4)),'replacement approved, bytes pending')
            publication=json.loads(command(operator,'publish-assignment',genesis_file,homes[0]/'app.db',replacement['path']))
            assert publication['tx']==replacement['tx']
            broadcast(publication['tx'])
            if args.registry:
                helper.wait(lambda:all(driver('state',i)['assignment_epoch']==2 and not driver('state',i)['enabled'] for i in range(4)),'registry bytes pending')
                registry_publication=json.loads(command(operator,'publish-registry',genesis_file,homes[0]/'app.db',replacement['registry_path']))
                broadcast(registry_publication['tx'])
            helper.wait(lambda:all(driver('state',i)['assignment_epoch']==2 and driver('state',i)['enabled'] for i in range(4)),'replacement publication')
            assert all(driver('state',i)['available']==2 for i in range(4))
            if args.registry:
                active_height=min(height(i) for i in range(4))
                helper.wait(lambda:min(height(0),height(1))>=active_height+2,'active registry anchoring headers')
                active={'application_genesis':network['application_genesis'],
                    'bundles':[driver('bundle',i,active_height,f'127.0.0.1:{rpc[i]}') for i in [0,1]]}
                (EVIDENCE/'active-registry-bundles.json').write_text(json.dumps(active,indent=2)+'\n')
            print('LIVE_GOVERNED_ASSIGNMENT_REPLACEMENT_PASS old funded hold retained',flush=True)
        if args.controls:
            assert api(0,'broadcast_tx_sync?tx=0x'+driver('result',0,12)['tx'])['code']!=0
            start=driver('start',0,12)['tx'];broadcast(start)
            replay=api(0,'broadcast_tx_sync?tx=0x'+start,cached_replay=True)
            assert 'error' in replay or replay['code']!=0
            broadcast(driver('result',0,12)['tx'])
            broadcast(driver('cancel',0,12)['tx'])
            assert api(0,'broadcast_tx_sync?tx=0x'+driver('start',0,12)['tx'])['code']!=0
            print('LIVE_REFERENCE_ORDERED_CONTROLS_PASS synthetic result; no executed work',flush=True)
        if args.rotation:
            retirement=json.loads(command(operator,'retire',genesis_file,homes[0]/'app.db',seeds[0]))
            retired_proposal=broadcast(retirement['tx'])
            helper.wait(lambda:height()>=retired_proposal+2,'retirement review interval')
            for i in range(3):broadcast(driver('vote',0,seeds[i],retirement['proposal'])['tx'])
            helper.wait(lambda:all(not driver('state',i)['enabled'] for i in range(4)),'retired replacement policy')
            print('LIVE_GOVERNED_RETIREMENT_PRESERVES_FUNDED_HOLD_PASS',flush=True)
        if args.retention:
            helper.wait(lambda:min(height(i) for i in range(4))>=70,'live application compaction',timeout=60)
            assert all(json.loads(command(operator,'status',genesis_file,home/'app.db'))['replay_checkpoint_height']>0 for home in homes)
            assert all(driver('state',i)['available']==2 for i in range(4))
        stop(engines[3]);stop(apps[3]);start_app(3);start_engine(3)
        helper.wait(lambda:height(3)>=funded+1,'restarted validator catches up')
        h=min(height(i) for i in range(4))
        hashes=[api(i,f'block?height={h}')['block']['header']['app_hash'] for i in range(4)]
        assert len(set(hashes))==1 and hashes[0]
        if args.client_proofs:
            def consistent_proofs():
                values={}
                for kind,key in [('account',network['payer']),('reservation',offer['intent']),('policy',bytes([2]*32).hex()),('assignment',bytes([2]*32).hex()),('account-state',bytes([250]*32).hex()),('reservation-state',bytes([251]*32).hex())]:
                    endpoint='funded-assignment' if args.rotation and kind=='assignment' else kind
                    if endpoint=='funded-assignment':key=offer['intent']
                    response=api(0,f'abci_query?path=%22/dainet/reference/{endpoint}/v1%22&data=0x{key}&prove=true')['response']
                    if response['code']!=0:return False
                    values[kind]=response
                return values if len({int(v['height']) for v in values.values()})==1 else False
            proofs=helper.wait(consistent_proofs,'same-height reference proofs')
            at=int(proofs['account']['height'])
            helper.wait(lambda:min(height(0),height(1))>=at+2,'proof anchoring headers')
            fixture={'application_genesis':network['application_genesis'],'payer':network['payer'],'intent':offer['intent'],'policy':bytes([2]*32).hex(),'blocks':[],'witness_blocks':[]}
            def validator_set(peer,at):
                values=api(peer,f'validators?height={at}&per_page=100')['validators']
                return {'validators':values,'proposer':None,'total_voting_power':str(sum(int(v['voting_power']) for v in values))}
            for at_header in [at,at+1]:
                for peer,field in [(0,'blocks'),(1,'witness_blocks')]:
                    fixture[field].append({'signed_header':api(peer,f'commit?height={at_header}')['signed_header'],'validator_set':validator_set(peer,at_header),'next_validator_set':validator_set(peer,at_header+1),'provider':ids[peer]})
            for name,field in [('account','account'),('reservation','reservation'),('assignment','assignment'),('policy','approval')]:fixture[field]=proofs[name]['value']
            fixture['absent_account']=proofs['account-state']['value']
            fixture['absent_reservation']=proofs['reservation-state']['value']
            fixture['now_unix_nanos']=time.time_ns()
            if args.registry:
                bundle=driver('bundle',0,at,f'127.0.0.1:{rpc[0]}')
                assert bundle['schema_version']==3 and len(bundle['views'])==1
                fixture['funded_registry']=base64.b64encode(bytes.fromhex(bundle['views'][0]['registry_proof'])).decode()
                assert bundle['views'][0]['registry_proof'] != bundle['registry_proof']
                for field,source in [('current_assignment','assignment_proof'),('registry','registry_proof')]:
                    fixture[field]=base64.b64encode(bytes.fromhex(bundle[source])).decode()
                for field,source in [('account','account_proof'),('assignment','assignment_proof'),('approval','policy_proof'),('reservation','reservation_proof')]:
                    assert base64.b64encode(bytes.fromhex(bundle['views'][0][source])).decode()==fixture[field]
                (EVIDENCE/'peer-bundle.json').write_text(json.dumps(bundle,indent=2)+'\n')
                print('LIVE_GOVERNED_REGISTRY_REPLACEMENT_PEER_BUNDLE_PASS',flush=True)
            fixture_file=EVIDENCE/'reference-client.json';fixture_file.write_text(json.dumps(fixture,indent=2)+'\n')
            subprocess.run([str(ROOT/'target/debug/examples/verify-reference-fixture'),str(fixture_file),*(['--scoped-retirement'] if args.scoped_retirement else ['--equivalent-quorums'] if args.equivalent_quorums else ['--registry'] if args.registry else ['--rotation'] if args.rotation else (['--controls'] if args.controls else []))],check=True,timeout=20)
        helper.wait(lambda:all(driver('state',i)['available']==20 for i in range(4)),'ordered deadline refund',timeout=90 if args.controls else 45)
        result={'scope':'four controlled loopback validators; not independent public operators','engine_sha256':hashlib.sha256(ENGINE.read_bytes()).hexdigest(),'source_base_commit':command('git','-C',ROOT,'rev-parse','HEAD').strip(),'source_sha256':{str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [ROOT/'tests/reference-engine.py',ROOT/'crates/consensus-adapter/examples/reference-driver.rs',ROOT/'crates/consensus-adapter/src/bin/dainet-public-bootstrap.rs',ROOT/'crates/public-application/src/reference.rs',ROOT/'crates/settlement/src/reference_funding/reservations.rs']},'policy_quorum':True,'no_quorum_halted_height':halted,'funded_height':funded,'same_header_height':h,'same_header_app_hash':hashes[0],'refund_deadline':offer['deadline'],'payer_initial_and_final':20,'reserved':18,'earned_payments':False,'assignment_rotation':args.rotation,'registry_rotation':args.registry,'ordered_controls':args.controls,'client_finality_verified':args.client_proofs}
        result['application_version'] = 8 if args.scoped_retirement else 7 if args.equivalent_quorums else 6 if args.registry else 5 if args.rotation else 3 if args.controls else 2 if args.client_proofs else 1
        result['equivalent_quorums'] = args.equivalent_quorums
        result['local_checkpoint_retention'] = args.retention
        if args.scoped_retirement:
            helper.wait(lambda:min(height(i) for i in range(4))>offer['deadline']+65,'terminal state retirement',timeout=90)
            states=[driver('state',i) for i in range(4)]
            assert all(s['available']==20 and s['retained_holds']==0 and s['retained_accounts']==1 and s['retained_assignments']==1 and s['retained_registries']==1 for s in states)
            replay=api(0,'broadcast_tx_sync?tx=0x'+offer['tx'],cached_replay=True)
            assert 'error' in replay or replay['code']!=0
            stop(engines[2]);stop(apps[2]);start_app(2);start_engine(2)
            helper.wait(lambda:height(2)>offer['deadline']+65,'retired state restart')
            assert driver('state',2)['retained_holds']==0
            result['terminal_retirement']=states
            print('LIVE_SCOPED_TERMINAL_RETIREMENT_REPLAY_REJECTION_AND_RESTART_PASS',flush=True)
        if args.retention:
            result['retention']=[json.loads(command(operator,'status',genesis_file,home/'app.db')) for home in homes]
            assert all(item['oldest_retained_height']>0 and item['replay_checkpoint_height']>64 for item in result['retention'])
            print('LIVE_CHECKPOINT_ARCHIVE_RESTART_FUNDED_HISTORY_REFUND_PASS',flush=True)
            stop(engines[3]);stop(apps[3])
            archive=homes[3]/'retained.archive'
            exported=json.loads(command(operator,'archive-export',genesis_file,homes[3]/'app.db',archive))
            helper.wait(lambda:min(height(0),height(1))>exported['height'],'archive successor headers')
            roots=[api(i,f'block?height={exported["height"]+1}')['block']['header']['app_hash'].lower() for i in (0,1)]
            assert roots==[exported['state_root']]*2
            recovered=homes[3]/'recovered.db'
            restored=json.loads(command(operator,'archive-restore',genesis_file,archive,exported['height'],roots[0],recovered))
            assert restored==exported
            after=json.loads(command(operator,'status',genesis_file,recovered))
            assert after['height']==exported['height'] and after['state_root']==roots[0]
            damaged=homes[3]/'damaged.archive'
            raw=bytearray(archive.read_bytes());raw[-1]^=1;damaged.write_bytes(raw)
            rejected=homes[3]/'rejected.db'
            assert subprocess.run([str(operator),'archive-restore',str(genesis_file),str(damaged),str(exported['height']),roots[0],str(rejected)],capture_output=True).returncode!=0
            assert not rejected.exists()
            assert subprocess.run([str(operator),'archive-restore',str(genesis_file),str(archive),str(exported['height']),roots[0],str(homes[3]/'app.db')],capture_output=True).returncode!=0
            result['archive_recovery']=restored
            result['archive_recovery']['expected_root_source']='matching successor app hashes from two actual controlled validators; not independent operator evidence'
            print('LIVE_ARCHIVE_EXPORT_RECOVERY_CORRUPTION_AND_OVERWRITE_REJECTION_PASS',flush=True)
        if args.recovery_headers:
            # An intentionally unavailable configured checkpoint demonstrates
            # that this header-only path fetches neither that block nor state.
            historical=[]
            for i in (0,1):
                bundle=driver('recovery-headers',i,10000000,f'127.0.0.1:{rpc[i]}',1,4)
                assert set(bundle)=={'schema_version','light_blocks'} and bundle['schema_version']==4
                assert [int(b['signed_header']['header']['height']) for b in bundle['light_blocks']]==[1,2,3,4]
                for b in bundle['light_blocks']:
                    at=int(b['signed_header']['header']['height'])
                    assert b['signed_header']==api(i,f'commit?height={at}')['signed_header']
                historical.append(bundle)
                rejected=subprocess.run([str(DRIVER),'recovery-headers',str(genesis_file),str(homes[i]/'app.db'),'10000000',f'127.0.0.1:{rpc[i]}','1','5'],capture_output=True)
                assert rejected.returncode!=0
            assert [b['signed_header']['header'] for b in historical[0]['light_blocks']]==[b['signed_header']['header'] for b in historical[1]['light_blocks']]
            (EVIDENCE/'recovery-header-bundles.json').write_text(json.dumps(historical,indent=2)+'\n')
            result['recovery_header_transport']={'configured_checkpoint_unavailable':10000000,'requested_headers':[1,2,3,4],'five_header_request_rejected':True,'scope':'actual controlled CometBFT commits; transport only, not independently approved trust recovery'}
            print('LIVE_RECOVERY_HEADER_TRANSPORT_WITHOUT_APPLICATION_OR_PIN_PROOF_PASS',flush=True)
        (EVIDENCE/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        print('LIVE_REFERENCE_RESERVATION_REPLAY_RECOVERY_REFUND_PASS',flush=True)
    finally:
        for p in engines.values():stop(p)
        for p in apps.values():stop(p)
        for log in logs:log.close()
        shutil.rmtree(work)
if __name__=='__main__':run()
