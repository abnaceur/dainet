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
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--client-proofs',action='store_true')
    parser.add_argument('--controls',action='store_true',help='reference v3 role controls and client proofs')
    args=parser.parse_args()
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
        apps[i]=subprocess.Popen([str(ADAPTER),'--reference',str(genesis_file),str(homes[i]/'app.db'),str(sock)],stdout=log,stderr=log)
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
        network=json.loads(command(DRIVER,'init-v3' if args.controls else ('init-v2' if args.client_proofs else 'init'),genesis_file,*seeds))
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
        if args.controls:
            assert api(0,'broadcast_tx_sync?tx=0x'+driver('result',0,12)['tx'])['code']!=0
            start=driver('start',0,12)['tx'];broadcast(start)
            replay=api(0,'broadcast_tx_sync?tx=0x'+start,cached_replay=True)
            assert 'error' in replay or replay['code']!=0
            broadcast(driver('result',0,12)['tx'])
            broadcast(driver('cancel',0,12)['tx'])
            assert api(0,'broadcast_tx_sync?tx=0x'+driver('start',0,12)['tx'])['code']!=0
            print('LIVE_REFERENCE_ORDERED_CONTROLS_PASS synthetic result; no executed work',flush=True)
        stop(engines[3]);stop(apps[3]);start_app(3);start_engine(3)
        helper.wait(lambda:height(3)>=funded+1,'restarted validator catches up')
        h=min(height(i) for i in range(4))
        hashes=[api(i,f'block?height={h}')['block']['header']['app_hash'] for i in range(4)]
        assert len(set(hashes))==1 and hashes[0]
        if args.client_proofs:
            def consistent_proofs():
                values={}
                for kind,key in [('account',network['payer']),('reservation',bytes([12]*32).hex()),('policy',bytes([2]*32).hex()),('assignment',bytes([2]*32).hex())]:
                    response=api(0,f'abci_query?path=%22/dainet/reference/{kind}/v1%22&data=0x{key}&prove=true')['response']
                    if response['code']!=0:return False
                    values[kind]=response
                return values if len({int(v['height']) for v in values.values()})==1 else False
            proofs=helper.wait(consistent_proofs,'same-height reference proofs')
            at=int(proofs['account']['height'])
            helper.wait(lambda:min(height(0),height(1))>=at+2,'proof anchoring headers')
            fixture={'application_genesis':network['application_genesis'],'payer':network['payer'],'intent':bytes([12]*32).hex(),'policy':bytes([2]*32).hex(),'blocks':[],'witness_blocks':[]}
            def validator_set(peer,at):
                values=api(peer,f'validators?height={at}&per_page=100')['validators']
                return {'validators':values,'proposer':None,'total_voting_power':str(sum(int(v['voting_power']) for v in values))}
            for at_header in [at,at+1]:
                for peer,field in [(0,'blocks'),(1,'witness_blocks')]:
                    fixture[field].append({'signed_header':api(peer,f'commit?height={at_header}')['signed_header'],'validator_set':validator_set(peer,at_header),'next_validator_set':validator_set(peer,at_header+1),'provider':ids[peer]})
            for name,field in [('account','account'),('reservation','reservation'),('assignment','assignment'),('policy','approval')]:fixture[field]=proofs[name]['value']
            fixture['now_unix_nanos']=time.time_ns()
            fixture_file=EVIDENCE/'reference-client.json';fixture_file.write_text(json.dumps(fixture,indent=2)+'\n')
            subprocess.run([str(ROOT/'target/debug/examples/verify-reference-fixture'),str(fixture_file),*(['--controls'] if args.controls else [])],check=True,timeout=20)
        helper.wait(lambda:all(driver('state',i)['available']==20 for i in range(4)),'ordered deadline refund',timeout=90 if args.controls else 45)
        result={'scope':'four controlled loopback validators; not independent public operators','engine_sha256':hashlib.sha256(ENGINE.read_bytes()).hexdigest(),'source_base_commit':command('git','-C',ROOT,'rev-parse','HEAD').strip(),'source_sha256':{str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [ROOT/'tests/reference-engine.py',ROOT/'crates/consensus-adapter/examples/reference-driver.rs']},'policy_quorum':True,'no_quorum_halted_height':halted,'funded_height':funded,'same_header_height':h,'same_header_app_hash':hashes[0],'refund_deadline':offer['deadline'],'payer_initial_and_final':20,'reserved':18,'earned_payments':False,'ordered_controls':args.controls,'client_finality_verified':args.client_proofs}
        (EVIDENCE/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        print('LIVE_REFERENCE_RESERVATION_REPLAY_RECOVERY_REFUND_PASS',flush=True)
    finally:
        for p in engines.values():stop(p)
        for p in apps.values():stop(p)
        for log in logs:log.close()
        shutil.rmtree(work)
if __name__=='__main__':run()
