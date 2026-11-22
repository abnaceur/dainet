#!/usr/bin/env python3
"""Actual peer daemons and CometBFT; generated storage bytes and local identities.
Never public/independent/ML acceptance. Preserves campaign data and failure logs.
"""
import argparse, base64, datetime, hashlib, importlib.util, json, os
from pathlib import Path
import secrets, signal, subprocess, sys, time, urllib.request, sqlite3
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'tests'))
from public_settlement_audit import inspect as inspect_settlement
spec=importlib.util.spec_from_file_location('transfer_consensus_helpers',ROOT/'tests/consensus-engine.py')
consensus=importlib.util.module_from_spec(spec);spec.loader.exec_module(consensus)
BIN=ROOT/'target/debug';ENGINE=ROOT/'.build/tools/cometbft-v0.38.25'
def run(*args,body=None,timeout=60):
    p=subprocess.run([str(v) for v in args],input=body,text=True,capture_output=True,timeout=timeout)
    if p.returncode:raise RuntimeError(f'{Path(args[0]).name} failed: {p.stdout[-2000:]} {p.stderr[-1000:]}')
    return p.stdout.strip()
def js(*args,**kw):return json.loads(run(*args,**kw))
def rpc(port,method):
    with urllib.request.urlopen(f'http://127.0.0.1:{port}/{method}',timeout=10) as response:raw=response.read(1048577)
    assert len(raw)<=1048576
    value=json.loads(raw);assert 'error' not in value,value
    return value['result']
def wait(check,label,seconds=120):
    end=time.monotonic()+seconds;error=None
    while time.monotonic()<end:
        try:
            value=check()
            if value:return value
        except (OSError,ValueError,KeyError,RuntimeError,subprocess.SubprocessError) as e:error=str(e)
        time.sleep(.5)
    raise AssertionError(f'timeout {label}: {error}')
def main():
    global BIN
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--state',type=Path,required=True);parser.add_argument('--custody',action='store_true');parser.add_argument('--lease-seconds',type=int,default=30);parser.add_argument('--response-seconds',type=int,default=15);parser.add_argument('--desktop',action='store_true');parser.add_argument('--large',action='store_true');parser.add_argument('--crash-provider-after-receipt',action='store_true');parser.add_argument('--restart-custody-witness',action='store_true');parser.add_argument('--cache-repair',action='store_true');parser.add_argument('--catalog',action='store_true');parser.add_argument('--account-totals',action='store_true');parser.add_argument('--replicas',action='store_true');parser.add_argument('--replica-repair',action='store_true');parser.add_argument('--binary-dir',type=Path,default=BIN);args=parser.parse_args()
    BIN=args.binary_dir.resolve()
    state=args.state.resolve();assert state.parent.is_dir() and not state.exists()
    assert hashlib.sha256(ENGINE.read_bytes()).hexdigest()=='348463586476e618b41fa69bfe1c83b9327482d01687a5bf37a741c6aa97d8d3'
    fixture=js(BIN/'examples/prepare-transfer-fixture',state,*(['--large'] if args.large else []),*(['--custody'] if args.custody else []),*(['--extra-peer'] if args.replica_repair else []))
    assert not (args.custody and (args.large or args.crash_provider_after_receipt)), 'custody campaign excludes transfer-only large and receipt-crash options'
    assert not args.cache_repair or not (args.custody or args.large or args.crash_provider_after_receipt or args.restart_custody_witness), 'cache repair runs as its own bounded owner-only scenario'
    assert not args.restart_custody_witness or (args.custody and not args.desktop), 'witness restart requires CLI custody campaign'
    assert not args.catalog or not (args.custody or args.cache_repair or args.large), 'catalog campaign funds transfer in a nondefault slot'
    service='custody' if args.custody else 'transfer'
    assert not (args.large and args.desktop), 'large campaign has a separate CLI assertion'
    price_denominator=1048576 if args.large else 32768
    (state/'fixture.json').write_text(json.dumps(fixture,indent=2)+'\n')
    paused=[];processes=[];logs=[];daemons={};result={'scope':'same-host loopback daemons and four actual validators; generated storage bytes and synthetic registry votes; not ML or independent evidence','passed':False,'binary_directory':str(BIN),'binary_sha256':{name:hashlib.sha256((BIN/name).read_bytes()).hexdigest() for name in (['dainet','dainetd','dainet-consensus-adapter','dainet-public-bootstrap','dainet-profile-generate','examples/prepare-transfer-fixture','examples/inspect-custody-settlement'] + (['examples/inspect-custody-review'] if args.custody else []))}}
    def start(argv,name):
        log=(state/(name+'.log')).open('ab');logs.append(log)
        p=subprocess.Popen([str(v) for v in argv],stdout=log,stderr=subprocess.STDOUT);processes.append(p);return p
    def cli(index,*argv,**kw):return js(BIN/'dainet','--config',state/f'node-{index}/config.toml',*argv,**kw)
    def management(index,action,value=None):
        response=cli(index,'management',action,body=json.dumps(value) if value is not None else None)
        assert response.get('ok') is True,response
        return response['result']
    try:
        homes=[];rpcs=[];p2ps=[];keys=[];ids=[]
        for i in range(4):
            home=state/f'v{i}';home.mkdir(mode=0o700);run(ENGINE,'init','--home',home)
            key=json.loads((home/'config/priv_validator_key.json').read_text());path=home/'governance.key'
            path.write_bytes(base64.b64decode(key['priv_key']['value'])[:32]);path.chmod(0o600)
            homes.append(home);rpcs.append(consensus.port());p2ps.append(consensus.port());keys.append(key['pub_key']);ids.append(run(ENGINE,'show-node-id','--home',home))
        node_ids=[v['node_id'] for v in fixture['identities']]
        specification={'schema_version':8 if args.account_totals else 7 if (args.catalog or args.replicas) else 6,'network_seed':secrets.token_hex(32),
            'governance':{'review_blocks':2,'voting_blocks':15,'activation_delay_blocks':2,'min_members':4,'max_members':16,
                'members':[{'operator':hashlib.sha256(f'local-transfer-{i}'.encode()).hexdigest(),'key':'ed25519:'+base64.b64decode(k['value']).hex()} for i,k in enumerate(keys)]},
            'assignment':{'policy':secrets.token_hex(32),'epoch':1,'model':fixture['root'][7:],'runtime':fixture['custody_runtime'] if args.catalog else fixture['runtime'],'suite':fixture['custody_suite'] if args.catalog else fixture['suite'],
                'reviewers':node_ids[2:6],'adjudicators':node_ids[6:10],'challenge_blocks':8,'maximum_lifetime_blocks':600},
            'allocations':[{'account':node_ids[0],'amount':1000}],'registry':fixture['registry']}
        spec_path=state/'genesis-spec.json';spec_path.write_text(json.dumps(specification));genesis_path=state/'genesis.pb';tool=BIN/'dainet-public-bootstrap'
        summary=js(tool,'generate',spec_path,genesis_path)
        genesis=json.loads((homes[0]/'config/genesis.json').read_text());genesis.update(chain_id=summary['chain_id'],initial_height='1',app_state={'reference_genesis':genesis_path.read_bytes().hex()})
        genesis['validators']=[{'address':hashlib.sha256(base64.b64decode(k['value'])).hexdigest()[:40].upper(),'pub_key':k,'power':'1','name':f'local-{i}'} for i,k in enumerate(keys)]
        genesis['consensus_params']['block']['max_bytes']='524288';genesis['consensus_params']['evidence']['max_bytes']='65536'
        for i,home in enumerate(homes):
            (home/'config/genesis.json').write_text(json.dumps(genesis))
            consensus.configure(home/'config/config.toml',{('','proxy_app'):f'unix://{home}/abci.sock',('','log_level'):'error',
                ('rpc','laddr'):f'tcp://127.0.0.1:{rpcs[i]}',('p2p','laddr'):f'tcp://127.0.0.1:{p2ps[i]}',
                ('p2p','persistent_peers'):','.join(f'{ids[j]}@127.0.0.1:{p2ps[j]}' for j in range(4) if j!=i),
                ('p2p','addr_book_strict'):False,('p2p','allow_duplicate_ip'):True,('p2p','pex'):False,
                ('consensus','timeout_commit'):'1s',('consensus','timeout_propose'):'2s'})
            start([BIN/'dainet-consensus-adapter','--reference',genesis_path,home/'app.db',home/'abci.sock'],f'app-{i}');wait(lambda:(home/'abci.sock').exists(),'ABCI')
            start([ENGINE,'start','--home',home],f'consensus-{i}')
        def height():return int(rpc(rpcs[0],'status')['sync_info']['latest_block_height'])
        wait(lambda:height()>=4,'consensus start')
        def govern(action,index=0,*extra):return js(tool,action,genesis_path,homes[index]/'app.db',*extra)
        def broadcast(tx):
            response=rpc(rpcs[0],'broadcast_tx_commit?tx=0x'+tx)
            assert response['check_tx']['code']==response['tx_result']['code']==0,response
        proposal=govern('propose',0,homes[0]/'governance.key');broadcast(proposal['tx'])
        wait(lambda:govern('status')['height']>=govern('status')['pending'][0]['vote_start'],'voting')
        for i in range(3):broadcast(govern('vote',i,homes[i]/'governance.key',proposal['proposal'])['tx'])
        wait(lambda:govern('status')['work_policy_enabled'],'governed policy')
        if args.catalog:
            slot_file=state/'transfer-assignment.pb';slot_policy=secrets.token_hex(32)
            slot=js(BIN/'examples/prepare-transfer-fixture','catalog-assignment',genesis_path,slot_file,slot_policy)
            proposal=govern('propose-assignment',0,homes[0]/'governance.key',slot_file);broadcast(proposal['tx'])
            pending=next(p for p in govern('status')['pending'] if p['id']==proposal['proposal'])
            wait(lambda:govern('status')['height']>=pending['vote_start'],'catalog voting')
            for i in range(3):broadcast(govern('vote',i,homes[i]/'governance.key',proposal['proposal'])['tx'])
            wait(lambda:govern('status')['height']>pending['activation'],'catalog approval journal')
            broadcast(govern('publish-assignment',0,slot_file)['tx'])
            result['catalog_slot']={'policy':slot_policy,'assignment':slot['assignment'],'default_policy':summary['work_policy']}
        ports=[consensus.port() for _ in node_ids]
        source_indices=[10,11]
        bootstrap_indices=[0,1,2,3,4,5][:8-len(source_indices)]+source_indices
        bootstrap=[f"/ip4/127.0.0.1/tcp/{ports[i]}/p2p/{fixture['identities'][i]['peer_id']}" for i in bootstrap_indices]
        h=height();profile={'schema_version':summary['profile_schema_version'],'kind':'invited-testnet','network_id':fixture['registry']['network'],
            'genesis_hash':summary['genesis_hash'],'chain_id':summary['chain_id'],'checkpoint_height':h,
            'trusted_checkpoint':rpc(rpcs[0],f'commit?height={h}')['signed_header']['commit']['block_id']['hash'].lower(),
            'trust_period_seconds':86400,'maximum_header_age_seconds':30,'reservation_genesis':summary['reservation_genesis'],
            'work_policy':summary['work_policy'],'protocol':'/dainet/identify/7','bootstrap':bootstrap,'relays':[],
            'finality_sources':[],'finality_peers':node_ids[10:12],'registry_policy':summary['registry_policy']}
        source=state/'profile-input.json';source.write_text(json.dumps(profile));fingerprint=run(BIN/'dainet-profile-generate',source,state)
        profile=json.loads((state/'network-profile.json').read_text())
        for i in range(len(node_ids)):
            folder=state/f'node-{i}'
            text=f'schema_version=1\nmode="public-testnet"\nproduction_enabled=false\nsharing=true\ndata_dir={json.dumps(str(folder))}\ncache_dir={json.dumps(str(folder/"store"))}\nsocket_path={json.dumps(str(folder/"control.sock"))}\nstorage_quota=16777216\ntrusted_profile_fingerprint={json.dumps(fingerprint)}\n'
            if i in source_indices:text+=f'consensus_rpc="127.0.0.1:{rpcs[i-10]}"\n'
            sections={'network':{'mode':'public-testnet','serve_storage':True,'serve_compute':True,'listen':[f'/ip4/127.0.0.1/tcp/{ports[i]}'],'bootstrap':bootstrap,'allowlist':node_ids},
                'resources':{'enabled':True,'cores':1,'ram_bytes':268435456,'reserve_ram_bytes':67108864,'max_jobs':1,'max_seconds':300 if args.custody else 120,'pause_on_battery':False,'ingress_bytes_per_second':1048576,'egress_bytes_per_second':1048576},
                'public_transfer_pricing':{'byte_numerator':1,'byte_denominator':price_denominator,'verification_numerator':1,'verification_denominator':1},
                'registry':fixture['registry'],'network_profile':profile}
            if args.custody:sections['public_custody_pricing']={'byte_second_numerator':1,'byte_second_denominator':price_denominator*args.lease_seconds,'verification_numerator':1,'verification_denominator':1}
            for name,values in sections.items():text+='\n['+name+']\n'+''.join(key+'='+json.dumps(value)+'\n' for key,value in values.items() if value is not None)
            path=folder/'config.toml';path.write_text(text);path.chmod(0o600);run(BIN/'dainet','--config',path,'config','validate')
            daemons[i]=start([BIN/'dainetd','--config',path],f'node-{i}')
        wait(lambda:management(0,'credits').get('public_account',{}).get('status')=='finalized','payer finality')
        for i in range(1,10):
            wait(lambda i=i:management(i,'credits').get('public_account',{}).get('status')=='finalized',f'role {i} finality')
        wait(lambda:all(len(cli(i,'peer','list','--json')['peers'])>=8 for i in range(10)),'peer discovery')
        wait(lambda:any(p['node_id']==node_ids[1] and p['connected'] and p['signed_record_fresh'] and fixture['root'] in p['model_roots'] for p in cli(0,'peer','list','--json')['peers']),'fresh provider advertisement')
        if args.catalog:
            catalog=management(0,'public-model-catalog')
            assert len(catalog['models'])==2 and {m['service'] for m in catalog['models']}=={'transfer','custody'},catalog
            for item in catalog['models']:
                selected=management(0,'public-model-select',{'assignment':item['assignment']})
                assert selected['root']==fixture['root'] and selected['assignment']==item['assignment'],selected
            assert next(m for m in catalog['models'] if m['service']=='transfer')['assignment']==slot['assignment']
            result['catalog']=catalog
        print('TRANSFER_CONSENSUS_AND_PEERS_READY',flush=True)
        if args.cache_repair:
            before=management(0,'credits')['public_account']
            original=(state/'node-0/config.toml').read_bytes()
            snapshot=management(0,'snapshot')
            edit={'version':1,'expected_revision':snapshot['saved_revision'],'enabled':True,'roots':[fixture['root']],
                  'max_cycle_bytes':65540,'interval_seconds':5}
            plan=management(0,'public-cache-preview',edit)
            assert plan['spends_credits'] is False and plan['creates_credits'] is False
            assert (state/'node-0/config.toml').read_bytes()==original
            try:management(0,'public-cache-apply',edit)
            except RuntimeError:pass
            else:raise AssertionError('cache repair accepted without restart confirmation')
            assert (state/'node-0/config.toml').read_bytes()==original
            if args.desktop:
                result['desktop_configure']=js('/usr/bin/python3',ROOT/'tests/public-cache-desktop.py',state/'node-0/config.toml',fixture['root'],
                    '--cli',BIN/'dainet','--phase','configure','--xvfb',ROOT/'.build/xserver/root/usr/bin/Xvfb',timeout=180)
            else:management(0,'public-cache-apply',dict(edit,accept_restart=True))
            try:management(0,'public-cache-apply',dict(edit,accept_restart=True))
            except RuntimeError:pass
            else:raise AssertionError('stale cache edit accepted')
            daemons[0].terminate();daemons[0].wait(timeout=15)
            daemons[0]=start([BIN/'dainetd','--config',state/'node-0/config.toml'],'node-0-repair')
            def local_health():return cli(0,'model','health',fixture['root'])
            partial=wait(lambda:(h if 0<h['verified_chunks']<h['total_chunks'] else None) if (h:=local_health()) else None,'first bounded repaired chunk')
            daemons[1].terminate();daemons[1].wait(timeout=15)
            def failed_donors():
                values=management(0,'snapshot')['cache_repair'].values()
                return next((h for h in values if h['root']==fixture['root'] and h['error']),None)
            unavailable=wait(failed_donors,'donor loss reported')
            assert not unavailable['verified_local_copy'],unavailable
            management(0,'pause');time.sleep(1)
            paused_health=local_health()
            daemons[1]=start([BIN/'dainetd','--config',state/'node-1/config.toml'],'node-1-repair-restarted')
            time.sleep(7)
            assert local_health()['verified_chunks']==paused_health['verified_chunks'],'paused repair continued'
            management(0,'resume')
            last_progress=[0]
            def completed_repair():
                h=local_health()
                if time.monotonic()-last_progress[0]>=5:
                    last_progress[0]=time.monotonic()
                    snap=management(0,'snapshot')
                    print(json.dumps({'cache_progress':h,'repair':snap.get('cache_repair'),'donor':next((p for p in snap['network']['peers'] if p['node_id']==node_ids[1]),None)}),flush=True)
                return h if h['verified_chunks']==h['total_chunks'] else None
            complete=wait(completed_repair,'repair resumed and completed')
            def ready_health():
                return next((h for h in management(0,'snapshot')['cache_repair'].values() if h['root']==fixture['root'] and h.get('verified_local_copy')),None)
            report=wait(ready_health,'verified local cache report')
            after=management(0,'credits')['public_account']
            assert after['available']==before['available'] and after['sequence']==before['sequence']
            assert management(0,'public-requests')['requests']==[]
            # Legacy private custody does not leak into public owner-local work.
            with sqlite3.connect(f"file:{state}/node-0/jobs.sqlite3?mode=ro",uri=True) as db:
                assert db.execute('SELECT count(*) FROM settlement_custody_reviews').fetchone()[0]==0
            if args.desktop:
                result['desktop_stop']=js('/usr/bin/python3',ROOT/'tests/public-cache-desktop.py',state/'node-0/config.toml',fixture['root'],
                    '--cli',BIN/'dainet','--phase','stop','--xvfb',ROOT/'.build/xserver/root/usr/bin/Xvfb',timeout=240)
                assert local_health()['verified_chunks']==complete['verified_chunks']
            result.update(passed=True,cache_repair={'partial':partial,'donor_loss':unavailable,'completed':complete,
                'health':report,'pause_preserved_progress':True,'public_balance_unchanged':True,'no_paid_requests':True})
            print('PUBLIC_OWNER_CACHE_REPAIR_DONOR_LOSS_PAUSE_RESUME_NO_CREDITS_PASS',flush=True)
            return
        if args.replicas:
            assert args.custody and not args.catalog and not args.cache_repair and not args.restart_custody_witness
            from public_replica_scenario import exercise
            result['replicas']=exercise(state,fixture,node_ids,management,cli,daemons,start,wait,BIN,ROOT,args.desktop,args.replica_repair)
            result['passed']=True
            print('PUBLIC_FINITE_REPLICA_RENEWAL_RESTART_CEILING_STOP_PASS',flush=True)
            return
        if args.desktop:
            gui=js('/usr/bin/python3',ROOT/'tests/public-transfer-desktop.py',state/'node-0/config.toml',fixture['root'],
                '--cli',BIN/'dainet','--xvfb',ROOT/'.build/xserver/root/usr/bin/Xvfb',*(['--account-totals'] if args.account_totals else []),*(['--catalog'] if args.catalog else []),*(['--custody','--lease-seconds',str(args.lease_seconds),'--response-seconds',str(args.response_seconds)] if args.custody else []),timeout=720)
            result['desktop']=gui;quote={'intent':gui['intent'],'reserved':gui['outcome']['charged']+gui['outcome']['refunded']}
        else:
            quote_input={'root':fixture['root'],'chunks':[v['hash'] for v in fixture['chunks']],'budget':40,'provider':node_ids[1]}
            if args.custody:quote_input.update(lease_seconds=args.lease_seconds,response_seconds=args.response_seconds)
            quote=management(0,'public-'+service+'-quote',quote_input)
            assert quote['content_bytes']==fixture['bytes'] and quote['work_class']==service,quote
            result['quote']={k:v for k,v in quote.items() if k!='plan_hex'}
            # Preview does not authorize a request. Rejected consent remains zero-spend.
            try:management(0,'public-'+service+'-submit',{'plan_hex':quote['plan_hex'],'intent':quote['intent'],'maximum_debit':40,'accept':False})
            except RuntimeError:pass
            else:raise AssertionError('unconfirmed transfer accepted')
            assert management(0,'public-requests')['requests']==[]
            if args.restart_custody_witness:
                for i in (3,4,5):
                    daemons[i].send_signal(signal.SIGSTOP);paused.append(daemons[i])
            approval={'plan_hex':quote['plan_hex'],'intent':quote['intent'],'maximum_debit':40,'accept':True}
            management(0,'public-'+service+'-submit',approval);management(0,'public-'+service+'-submit',approval)
        if args.restart_custody_witness:
            # Other witnesses have not admitted work: no final quorum can exist.
            until=time.monotonic()+150;observation=None
            while time.monotonic()<until:
                with sqlite3.connect(f"file:{state}/node-2/jobs.sqlite3?mode=ro",uri=True) as db:
                    row=db.execute('SELECT payload FROM settlement_custody_reviews WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchone()
                if row:
                    daemons[2].send_signal(signal.SIGSTOP)
                    observation=row[0]
                    with sqlite3.connect(f"file:{state}/node-2/jobs.sqlite3?mode=ro",uri=True) as db:
                        staged=db.execute('SELECT count(*) FROM settlement_votes WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchone()[0]
                    with sqlite3.connect(f"file:{state}/node-2/public-finality.sqlite3?mode=ro",uri=True) as db:
                        admission=db.execute('SELECT * FROM runtime_admissions WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchall()
                    assert len(admission)==1 and admission[0][3]==2,admission
                    daemons[2].kill();daemons[2].wait(timeout=10)
                    daemons[2]=start([BIN/'dainetd','--config',state/'node-2/config.toml'],'node-2-restarted')
                    wait(lambda:management(2,'credits'),'restarted witness management')
                    with sqlite3.connect(f"file:{state}/node-2/public-finality.sqlite3?mode=ro",uri=True) as db:
                        recovered=db.execute('SELECT * FROM runtime_admissions WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchall()
                    assert recovered==admission,'witness admission changed before quorum'
                    for process in paused:process.send_signal(signal.SIGCONT)
                    paused.clear()
                    result['custody_witness_restart']={'node':2,'observation_sha256':hashlib.sha256(observation).hexdigest(),'vote_already_staged':bool(staged),'before_quorum':True,'same_admission_before_quorum':True,'admission_before_restart':[[v.hex() if isinstance(v,bytes) else v for v in row] for row in admission]}
                    break
                time.sleep(.005)
            assert observation is not None,'no durable custody observation before restart deadline'
        if args.crash_provider_after_receipt:
            assert not args.desktop,'crash injection runs separately from GUI review'
            until=time.monotonic()+120;crashed=False
            while time.monotonic()<until:
                with sqlite3.connect(f"file:{state}/node-1/jobs.sqlite3?mode=ro",uri=True) as db:
                    row=db.execute('SELECT job,receipt FROM settlement_transfer_receipts WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchone()
                    staged=db.execute('SELECT count(*) FROM settlement_provider_results WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchone()[0]
                if row:
                    assert not staged,'missed pre-completion crash window'
                    daemons[1].kill();daemons[1].wait(timeout=10)
                    daemons[1]=start([BIN/'dainetd','--config',state/'node-1/config.toml'],'node-1-restarted')
                    result['provider_crashed_after_durable_receipt']=True;crashed=True;break
                time.sleep(.005)
            assert crashed,'no durable provider receipt before crash deadline'
        last={}
        def settled():
            nonlocal last
            if args.large and 'delivery_seconds_since_admission' not in result:
                with sqlite3.connect(f"file:{state}/node-1/jobs.sqlite3?mode=ro",uri=True) as db:
                    received=db.execute('SELECT count(*) FROM settlement_transfer_receipts WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchone()[0]
                if received:
                    with sqlite3.connect(f"file:{state}/node-1/public-finality.sqlite3?mode=ro",uri=True) as db:
                        admitted=db.execute('SELECT admitted_at FROM runtime_admissions WHERE intent=? AND role=1',(bytes.fromhex(quote['intent']),)).fetchone()[0]
                    result['delivery_seconds_since_admission']=time.time()-datetime.datetime.fromisoformat(admitted.replace('Z','+00:00')).timestamp()
            last=management(0,'public-request-status',{'intent':quote['intent']})
            return 'accepted' in last
        wait(settled,'funded transfer settlement',seconds=600)
        result['outcome']=last
        if args.catalog:
            rows=management(0,'public-requests')['requests']
            result['catalog_requests']=rows
            # The approved quote and final request must use the nondefault slot.
            if not args.desktop:
                assert quote['assignment']==slot['assignment'],quote

        if args.large:assert result['delivery_seconds_since_admission']>31,result
        fees=inspect_settlement(state/'node-0/config.toml',BIN,quote['intent'],fixture['bytes']*(args.lease_seconds if args.custody else 1),fixture['bytes']//price_denominator)
        result['fee_audit']=fees
        assert last['accepted'] and last['charged']==fees['charged'] and last['refunded']==fees['refunded'] and last['charged']+last['refunded']==quote['reserved'],(last,fees)
        assert str(fixture['bytes']) in last['text'] and last['finality'] is True,last
        if args.custody:
            histories=[]
            for i in range(2,6):
                with sqlite3.connect(f"file:{state}/node-{i}/jobs.sqlite3?mode=ro",uri=True) as db:
                    rows=db.execute('SELECT payload FROM settlement_custody_reviews WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchall()
                for (payload,) in rows:
                    decoded=js(BIN/'examples/inspect-custody-review',body=payload.hex())
                    assert decoded['intent']==quote['intent'] and decoded['bytes']==fixture['bytes'] and decoded['lease_seconds']==args.lease_seconds,decoded
                    assert decoded['last_acknowledged_at']-decoded['started_at']>=args.lease_seconds and decoded['rounds']==3,decoded
                    decoded['node']=i;histories.append(decoded)
            assert len(histories)>=3,histories
            result['custody_observations']=histories
            health=cli(1,'model','health',fixture['root']);assert health['verified_chunks']==health['total_chunks']==len(fixture['chunks']),health
            payer_health=cli(0,'model','health',fixture['root']);assert payer_health['verified_chunks']==0,payer_health
            result['provider_content']=health;result['payer_content']=payer_health
        else:
            health=cli(0,'model','health',fixture['root']);assert health['verified_chunks']==health['total_chunks']==len(fixture['chunks']),health
            result['verified_content']=health
        daemons[0].terminate();daemons[0].wait(timeout=15)
        daemons[0]=start([BIN/'dainetd','--config',state/'node-0/config.toml'],'node-0-restarted')
        restored=wait(lambda:management(0,'public-request-status',{'intent':quote['intent']}),'restart outcome')
        assert restored==last,(restored,last)
        assert len(management(0,'public-requests')['requests'])==1
        if args.account_totals:
            def accounted(index):
                value=management(index,'credits')['public_account']
                return value if value['status']=='finalized' and value.get('account_totals') else None
            accounts=[wait(lambda i=i:accounted(i),'fresh committed totals') for i in range(10)]
            totals=[a['account_totals'] for a in accounts]
            assert totals[0]=={'version':1,'allocated':'1000','received':'0','spent':str(last['charged']),'refunded':str(last['refunded']),'reserved':'0'},totals[0]
            assert sum(int(t['received']) for t in totals)==last['charged'],totals
            for a,t in zip(accounts,totals):
                assert int(t['allocated'])+int(t['received'])==a['available']+int(t['reserved'])+int(t['spent']),(a,t)
            result['committed_account_totals']=totals
            result['totals_survive_requester_restart']=True
        if args.restart_custody_witness:
            with sqlite3.connect(f"file:{state}/node-2/jobs.sqlite3?mode=ro",uri=True) as db:
                saved=db.execute('SELECT payload FROM settlement_custody_reviews WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchall()
            assert saved==[(observation,)],'observation changed or repeated after restart'
            with sqlite3.connect(f"file:{state}/node-2/public-finality.sqlite3?mode=ro",uri=True) as db:
                restored_admission=db.execute('SELECT * FROM runtime_admissions WHERE intent=?',(bytes.fromhex(quote['intent']),)).fetchall()
                archives=db.execute('SELECT payload,signature FROM work_archives ORDER BY ordinal').fetchall()
            archived=[]
            from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
            key=Ed25519PublicKey.from_public_bytes(bytes.fromhex(node_ids[2].removeprefix('ed25519:')))
            for payload,signature in archives:
                key.verify(signature,b'dainet/local-work-retirement/v1\0'+payload)
                value=json.loads(payload)
                for row in value['rows']:
                    if row['table']=='runtime_admissions' and row['cells'][0]==['blob',quote['intent']]:
                        archived.append(tuple(bytes.fromhex(v) if kind=='blob' else v for kind,v in row['cells']))
            assert restored_admission+archived==admission,'restart changed or duplicated admission/history'
            result['custody_witness_restart']['same_observation_and_admission']=True
            result['custody_witness_restart']['admission_retired_to_signed_archive']=bool(archived)
        if args.catalog:
            retirement=govern('retire-policy',0,homes[0]/'governance.key',slot_policy);broadcast(retirement['tx'])
            pending=next(p for p in govern('status')['pending'] if p['id']==retirement['proposal'])
            wait(lambda:govern('status')['height']>=pending['vote_start'],'selected retirement voting')
            for i in range(3):broadcast(govern('vote',i,homes[i]/'governance.key',retirement['proposal'])['tx'])
            wait(lambda:govern('status')['height']>pending['activation'],'selected retirement activation')
            current=govern('status')['current_assignments']
            assert next(a for a in current if a['policy']==slot_policy)['enabled'] is False
            assert next(a for a in current if a['policy']==summary['work_policy'])['enabled'] is True
            def retired_catalog():
                models=management(0,'public-model-catalog')['models']
                return models if len(models)==1 and models[0]['service']=='custody' else None
            result['catalog_after_selected_retirement']=wait(retired_catalog,'retirement catalog propagation')
            assert management(0,'public-request-status',{'intent':quote['intent']})==last
            result['selected_retirement_preserved_other_service_and_outcome']=True
        result['restart_identical']=True;result['passed']=True
        print('FUNDED_'+service.upper()+'_LOOPBACK_SETTLEMENT_RESTART_PASS',flush=True)
    except Exception as error:
        result['error']=str(error)
        if args.cache_repair and 0 in daemons and daemons[0].poll() is None:
            try:result['failure_snapshot']=management(0,'snapshot')
            except Exception as snapshot_error:result['failure_snapshot_error']=str(snapshot_error)
        raise
    finally:
        (state/'result.json').write_text(json.dumps(result,indent=2)+'\n')
        for process in paused:
            if process.poll() is None:process.send_signal(signal.SIGCONT)
        for process in reversed(processes):
            if process.poll() is None:process.terminate()
        for process in reversed(processes):
            try:process.wait(timeout=15)
            except subprocess.TimeoutExpired:process.kill();process.wait(timeout=5)
        for log in logs:log.close()
if __name__=='__main__':main()
