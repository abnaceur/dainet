#!/usr/bin/env python3
"""Real unprivileged daemon: management revisions, pause, restart and atomic edits."""
import concurrent.futures,copy,json,os,socket,subprocess,sys,tempfile,time,urllib.error,urllib.request
from pathlib import Path
root=Path(__file__).resolve().parent.parent
assert os.geteuid()!=0
with tempfile.TemporaryDirectory(prefix='dn-mgmt-') as name:
    folder=Path(name); config=folder/'config.toml'
    with socket.socket() as available:
        available.bind(('127.0.0.1',0));gateway_port=available.getsockname()[1]
    config.write_text(f'schema_version=1\nmode="private"\nsharing=false\ndata_dir="{folder}/data"\ncache_dir="{folder}/cache"\nsocket_path="{folder}/run/control.sock"\n[gateway]\nlisten="127.0.0.1:{gateway_port}"\nlocal_models=[]\n')
    cli=[str(root/'target/debug/dainet'),'--config',str(config),'management']
    daemon=None
    def call(action,body=None,ok=True):
        r=subprocess.run(cli+[action],input=json.dumps(body) if body is not None else '',capture_output=True,text=True,timeout=10)
        value=json.loads(r.stdout); assert value['ok']==ok,(r.stdout,r.stderr)
        return value.get('result',value.get('error'))
    def start():
        p=subprocess.Popen([str(root/'target/debug/dainetd'),'--config',str(config)],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
        end=time.monotonic()+10
        while time.monotonic()<end:
            r=subprocess.run(cli+['snapshot'],capture_output=True,text=True,timeout=5)
            if r.returncode==0:return p,json.loads(r.stdout)['result']
            if p.poll() is not None:raise AssertionError(p.communicate())
            time.sleep(.1)
        p.kill();p.wait();raise AssertionError('management readiness')
    try:
        daemon,snapshot=start()
        assert snapshot['public_network_ready'] is False and snapshot['balance'] is None
        token=(folder/'data/api.token').read_text()
        launch=call('web-ui-url')
        assert launch=={'version':1,'url':f'http://127.0.0.1:{gateway_port}/#token={token}'}
        token_path=folder/'data/api.token'; saved_token=folder/'data/api.token.saved'
        token_path.chmod(0o644);call('web-ui-url',ok=False);token_path.chmod(0o600)
        token_path.rename(saved_token)
        try:
            token_path.symlink_to(saved_token);call('web-ui-url',ok=False);token_path.unlink()
            os.link(saved_token,token_path);call('web-ui-url',ok=False);token_path.unlink()
            os.mkfifo(token_path,0o600);call('web-ui-url',ok=False);token_path.unlink()
        finally:
            if token_path.exists() or token_path.is_symlink():token_path.unlink()
            saved_token.rename(token_path)
        assert call('web-ui-url')==launch
        def gateway(path,authenticated=False,body=None):
            headers={'Authorization':'Bearer '+token} if authenticated else {}
            if body is not None:headers['Content-Type']='application/json'
            return urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{gateway_port}'+path,headers=headers,data=None if body is None else json.dumps(body).encode()),timeout=3)
        with gateway('/') as response:
            html=response.read().decode();assert '<title>DAInet AI</title>' in html
            assert "default-src 'none'" in response.headers['Content-Security-Policy']
        try:gateway('/v1/status');raise AssertionError('unauthenticated web status accepted')
        except urllib.error.HTTPError as error:assert error.code==401
        with gateway('/v1/status',True) as response:
            status=json.loads(response.read());assert status['version']==1 and status['connected_peers']==0
        call('public-model-preview',ok=False)
        credits=call('credits')
        assert credits['version']==1 and credits['release_stage']=='private-poc'
        assert credits['report'] is None and credits['public_account'] is None and credits['sponsored_allowance'] is None
        assert type(credits['observed_at']) is int
        secret=(folder/'data/identity.key').read_bytes()
        assert secret.hex() not in json.dumps(snapshot) and 'api.token' not in json.dumps(snapshot)
        assert call('pause')['paused'] and call('snapshot')['paused']
        assert not call('resume')['paused']
        sharing={'version':1,'expected_revision':snapshot['saved_revision'],'enabled':True}
        before_sharing=config.read_bytes()
        call('sharing-preview',sharing,ok=False)
        call('sharing-apply',dict(sharing,accept_restart=True),ok=False)
        assert config.read_bytes()==before_sharing and not call('snapshot')['saved_sharing']
        assert snapshot['saved_public_pricing'] is None
        prices={'inference_numerator':2,'inference_denominator':1,'verification_numerator':3,'verification_denominator':1}
        pricing={'version':1,'expected_revision':snapshot['saved_revision'],'pricing':prices}
        before=config.read_bytes()
        assert call('public-pricing-preview',pricing)['pricing']==prices and config.read_bytes()==before
        bad_pricing=copy.deepcopy(pricing);bad_pricing['pricing']['verification_denominator']=0
        call('public-pricing-preview',bad_pricing,False);assert config.read_bytes()==before
        assert call('public-pricing-apply',pricing,False)['code']=='restart_confirmation_required'
        assert call('public-pricing-apply',dict(pricing,accept_restart=True))['restart_pending']
        assert call('public-pricing-apply',dict(pricing,accept_restart=True),False)['code']=='configuration_changed'
        snapshot=call('snapshot')
        assert snapshot['saved_public_pricing']==prices and not snapshot['saved_sharing']
        call('public-quote',{'root':'blake3:'+'00'*32,'prompt':'test','max_tokens':2,'budget':1},False)
        call('public-cancel',{'intent':'00'*32,'accept':True},False)
        assert not (folder/'data/public-finality-watch.json').exists()
        print('MANAGEMENT_PUBLIC_PRICE_REVISION_AND_NO_IMPLICIT_SHARING_GATE_PASS')
        assert snapshot['saved_public_transfer_pricing'] is None
        transfer_prices={'byte_numerator':2,'byte_denominator':1048576,'verification_numerator':1,'verification_denominator':1}
        transfer_edit={'version':1,'expected_revision':snapshot['saved_revision'],'pricing':transfer_prices}
        before=config.read_bytes()
        assert call('public-transfer-pricing-preview',transfer_edit)['pricing']==transfer_prices and config.read_bytes()==before
        malformed=copy.deepcopy(transfer_edit);malformed['pricing']['byte_denominator']=0
        call('public-transfer-pricing-preview',malformed,False);assert config.read_bytes()==before
        malformed=copy.deepcopy(transfer_edit);malformed['pricing']['inference_numerator']=1
        call('public-transfer-pricing-preview',malformed,False);assert config.read_bytes()==before
        assert call('public-transfer-pricing-apply',transfer_edit,False)['code']=='restart_confirmation_required'
        assert call('public-transfer-pricing-apply',dict(transfer_edit,accept_restart=True))['restart_pending']
        assert call('public-transfer-pricing-apply',dict(transfer_edit,accept_restart=True),False)['code']=='configuration_changed'
        snapshot=call('snapshot')
        assert snapshot['saved_public_transfer_pricing']==transfer_prices and snapshot['saved_public_pricing']==prices and not snapshot['saved_sharing']
        print('MANAGEMENT_TRANSFER_PRICE_UNITS_REVISION_NO_IMPLICIT_SHARING_GATE_PASS')
        assert snapshot['saved_public_custody_pricing'] is None
        custody_prices={'byte_second_numerator':2,'byte_second_denominator':62914560,'verification_numerator':1,'verification_denominator':1}
        custody_edit={'version':1,'expected_revision':snapshot['saved_revision'],'pricing':custody_prices}
        before=config.read_bytes()
        assert call('public-custody-pricing-preview',custody_edit)['pricing']==custody_prices and config.read_bytes()==before
        malformed=copy.deepcopy(custody_edit);malformed['pricing']['byte_second_denominator']=0
        call('public-custody-pricing-preview',malformed,False);assert config.read_bytes()==before
        malformed=copy.deepcopy(custody_edit);malformed['pricing']['inference_numerator']=1
        call('public-custody-pricing-preview',malformed,False);assert config.read_bytes()==before
        assert call('public-custody-pricing-apply',custody_edit,False)['code']=='restart_confirmation_required'
        assert call('public-custody-pricing-apply',dict(custody_edit,accept_restart=True))['restart_pending']
        assert call('public-custody-pricing-apply',dict(custody_edit,accept_restart=True),False)['code']=='configuration_changed'
        snapshot=call('snapshot')
        assert snapshot['saved_public_custody_pricing']==custody_prices and snapshot['saved_public_pricing']==prices and not snapshot['saved_sharing']
        print('MANAGEMENT_CUSTODY_PRICE_UNITS_REVISION_NO_IMPLICIT_SHARING_GATE_PASS')
        edit={'version':1,'expected_revision':snapshot['saved_revision'],'resources':copy.deepcopy(snapshot['resources']),'storage_quota':snapshot['storage_quota']}
        edit['resources']['cores']=2
        before=config.read_bytes()
        preview=call('resource-preview',edit)
        assert preview['restart_required'] and config.read_bytes()==before
        assert call('resource-apply',edit,False)['code']=='restart_confirmation_required'
        edit['accept_restart']=True
        assert call('resource-apply',edit)['restart_pending']
        pending=call('snapshot');assert pending['restart_pending'] and pending['resources']['cores']==1 and pending['saved_resources']['cores']==2
        saved=config.read_bytes()
        assert call('resource-apply',edit,False)['code']=='configuration_changed' and config.read_bytes()==saved
        bad=copy.deepcopy(edit);bad['expected_revision']=pending['saved_revision'];bad['resources']['cores']=0
        call('resource-preview',bad,False);assert config.read_bytes()==saved
        daemon.terminate();daemon.wait(timeout=5);daemon,snapshot=start()
        assert snapshot['resources']['cores']==2 and not snapshot['restart_pending']
        assert (folder/'data/identity.key').read_bytes()==secret
        assert call('credits')['report'] is None
        base={'version':1,'expected_revision':snapshot['saved_revision'],'resources':copy.deepcopy(snapshot['saved_resources']),'storage_quota':snapshot['saved_storage_quota'],'accept_restart':True}
        def concurrent_edit(cores):
            edit=copy.deepcopy(base);edit['resources']['cores']=cores
            result=subprocess.run(cli+['resource-apply'],input=json.dumps(edit),capture_output=True,text=True,timeout=10)
            return json.loads(result.stdout)
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:results=list(pool.map(concurrent_edit,[3,4]))
        assert sum(result['ok'] for result in results)==1,results
        newest=call('snapshot');assert newest['saved_resources']['cores'] in [3,4]
        before=config.read_bytes();lock=folder/'.dainet-config.lock';lock.chmod(0o644)
        base['expected_revision']=newest['saved_revision']
        call('resource-apply',base,False);assert config.read_bytes()==before
        lock.chmod(0o600)
        print('MANAGEMENT_AUTHENTICATED_REVISION_PREVIEW_RESTART_GATE_PASS')
        print('MANAGEMENT_CONCURRENT_EDIT_AND_LOCK_PERMISSIONS_GATE_PASS')
        print('MANAGEMENT_UNCONFIGURED_CREDITS_NO_STARTER_ISSUANCE_GATE_PASS')
        print('MANAGEMENT_LOOPBACK_WEB_UI_AUTHORIZATION_GATE_PASS')
        # Real CLI/daemon first join, using isolated transport identities only.
        # No available public peer, account proof or launch acceptance is inferred.
        peers=[];addresses=[]
        for number in range(2):
            contact=folder/f'contact-{number}';contact.mkdir(mode=0o700)
            contact_config=contact/'config.toml'
            environment=dict(os.environ,XDG_DATA_HOME=str(contact/'data'),XDG_CACHE_HOME=str(contact/'cache'),XDG_RUNTIME_DIR=str(contact/'run'))
            subprocess.run([str(root/'target/debug/dainet'),'--config',str(contact_config),'init','--user'],check=True,capture_output=True,env=environment)
            identity=json.loads(subprocess.check_output([str(root/'target/debug/dainet'),'--config',str(contact_config),'identity','show','--json']))
            peers.append(identity['node_id']);addresses.append('/ip4/127.0.0.1/tcp/9/p2p/'+identity['peer_id'])
        profile={'schema_version':3,'kind':'permissionless-testnet','network_id':'management-join-check','genesis_hash':'11'*32,'chain_id':'dainet-'+'11'*20,'checkpoint_height':10,'trusted_checkpoint':'22'*32,'trust_period_seconds':86400,'maximum_header_age_seconds':15,'reservation_genesis':'33'*32,'work_policy':'44'*32,'protocol':'/dainet/identify/6','bootstrap':addresses,'relays':[],'finality_sources':[],'finality_peers':peers}
        profile['schema_version']=int(os.environ.get('DAINET_TEST_PROFILE_SCHEMA','4'))
        assert profile['schema_version'] in (4,5), 'explicit governed profile schema required'
        local_identity=json.loads(subprocess.check_output([str(root/'target/debug/dainet'),'--config',str(config),'identity','show','--json']))
        registry={'network':profile['network_id'],'proposers':[local_identity['node_id']],'validators':peers,'quorum':2,'allow_validation':True}
        registry_input=folder/'registry.json';registry_input.write_text(json.dumps(registry))
        registry_summary=json.loads(subprocess.check_output([str(root/'target/debug/dainet-public-bootstrap'),'registry-description',str(registry_input),str(folder/'registry.pb')]))
        profile['registry_policy']=registry_summary['registry_policy']
        input_profile=folder/'profile.json';input_profile.write_text(json.dumps(profile))
        output_profile=folder/'profile-output';output_profile.mkdir()
        fingerprint=subprocess.check_output([str(root/'target/debug/dainet-profile-generate'),str(input_profile),str(output_profile)],text=True).strip()
        edit={'version':1,'expected_revision':newest['saved_revision'],'profile':profile,'registry':registry,'expected_fingerprint':fingerprint}
        before=config.read_bytes()
        bad=copy.deepcopy(edit);bad['expected_fingerprint']='ff'*32
        call('network-join-preview',bad,False);assert config.read_bytes()==before
        old_state=folder/'data/public-finality.sqlite3';old_state.write_bytes(b'preserved old trust')
        call('network-join-preview',edit,False);assert old_state.read_bytes()==b'preserved old trust' and config.read_bytes()==before
        old_state.unlink() # Disposable fixture only; never installed operator state.
        plan=call('network-join-preview',edit)
        assert plan['profile_fingerprint']==fingerprint and not plan['sharing'] and not plan['production_enabled']
        assert config.read_bytes()==before
        call('network-join-apply',edit,False);assert config.read_bytes()==before
        edit['accept_restart']=True;joined=call('network-join-apply',edit)
        assert joined['restart_pending'] and not joined['sharing'] and not joined['production_enabled']
        import tomllib
        saved_config=tomllib.loads(config.read_text())
        assert saved_config['network_profile']['schema_version']==profile['schema_version'] and not saved_config['registry']['allow_validation']
        saved=config.read_bytes();call('network-join-apply',edit,False);assert config.read_bytes()==saved
        daemon.terminate();daemon.wait(timeout=5);daemon,snapshot=start()
        assert not snapshot['saved_sharing'] and not snapshot['network_join_available'] and not snapshot['public_network_ready']
        assert (folder/'data/identity.key').read_bytes()==secret
        for mode in ['community','auto','pipeline','hybrid']:
            request=subprocess.run([str(root/'target/debug/dainet'),'--config',str(config),'job','submit','blake3:'+'aa'*32,'public authorization check','--mode',mode,'--max-tokens','1','--budget','1'],capture_output=True,text=True,timeout=5)
            assert request.returncode!=0 and ('finalized' in request.stderr or 'funded-work' in request.stderr),request.stderr
        assert call('snapshot')['jobs']==[]
        with gateway('/v1/status',True) as response:
            status=json.loads(response.read());assert status['network_mode']=='permissionless-testnet' and status['credit_kind']=='public-finalized' and status['available_credits'] is None
        with gateway('/v1/public/requests',True) as response:assert json.loads(response.read())['requests']==[]
        quote={'root':'blake3:'+'aa'*32,'prompt':'gateway authorization','max_tokens':1,'budget':1,'mode':'community'}
        for path,body in [('/v1/public/quotes',quote),('/v1/public/requests',{'accept':False}),('/v1/public/requests/'+'00'*32,None),('/v1/public/requests/'+'00'*32+'/cancel',{'accept':True})]:
            try:gateway(path,False,body);raise AssertionError('unauthenticated public gateway operation accepted')
            except urllib.error.HTTPError as error:assert error.code==401
        for path,body,expected in [
            ('/v1/public/quotes',dict(quote,prompt='x'*9000),413),
            ('/v1/public/requests',{'accept':True,'plan_hex':'a'*55000},413),
            # Approval's own bound exceeds the default 16 KiB API body limit.
            ('/v1/public/requests',{'accept':False,'plan_hex':'a'*17000},400),
            ('/v1/public/requests/'+'00'*32,None,400),
            ('/v1/public/requests/'+'00'*32+'/cancel',{'accept':False},400),
            ('/v1/public/requests/'+'00'*32+'/cancel',{'accept':True,'extra':'x'*200},413),
            ('/v1/public/quotes',dict(quote,mode='pipeline'),400),
        ]:
            try:gateway(path,True,body);raise AssertionError('invalid public gateway operation accepted')
            except urllib.error.HTTPError as error:assert error.code==expected,(path,error.code,expected)
        with gateway('/v1/public/requests',True) as response:assert json.loads(response.read())['requests']==[]
        print('PUBLIC_GATEWAY_BEARER_BOUNDS_NO_UNAPPROVED_WORK_PASS')
        if '--browser' in sys.argv:
            subprocess.run(['node','--experimental-websocket',str(root/'tests/web-public-browser.mjs'),launch['url']],check=True,timeout=45)
        print('MANAGEMENT_PEER_ONLY_FIRST_JOIN_PIN_PRESERVATION_NO_PROVISIONAL_PUBLIC_WORK_PASS')
    finally:
        if daemon and daemon.poll() is None:daemon.terminate();daemon.wait(timeout=5)
