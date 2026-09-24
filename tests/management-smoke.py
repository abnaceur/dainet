#!/usr/bin/env python3
"""Real unprivileged daemon: management revisions, pause, restart and atomic edits."""
import concurrent.futures,copy,json,os,socket,subprocess,tempfile,time,urllib.error,urllib.request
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
        def gateway(path,authenticated=False):
            headers={'Authorization':'Bearer '+token} if authenticated else {}
            return urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{gateway_port}'+path,headers=headers),timeout=3)
        with gateway('/') as response:
            html=response.read().decode();assert '<title>DAInet AI</title>' in html
            assert "default-src 'none'" in response.headers['Content-Security-Policy']
        try:gateway('/v1/status');raise AssertionError('unauthenticated web status accepted')
        except urllib.error.HTTPError as error:assert error.code==401
        with gateway('/v1/status',True) as response:
            status=json.loads(response.read());assert status['version']==1 and status['connected_peers']==0
        credits=call('credits')
        assert credits['version']==1 and credits['release_stage']=='private-poc'
        assert credits['report'] is None and credits['public_account'] is None and credits['sponsored_allowance'] is None
        assert type(credits['observed_at']) is int
        secret=(folder/'data/identity.key').read_bytes()
        assert secret.hex() not in json.dumps(snapshot) and 'api.token' not in json.dumps(snapshot)
        assert call('pause')['paused'] and call('snapshot')['paused']
        assert not call('resume')['paused']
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
    finally:
        if daemon and daemon.poll() is None:daemon.terminate();daemon.wait(timeout=5)
