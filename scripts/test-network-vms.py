#!/usr/bin/env python3
"""Controlled four-host protocol gate, with an isolated loopback Ethernet hub."""
import argparse,concurrent.futures,hashlib,json,os,select,shlex,socket,struct,subprocess,tempfile,threading,time
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--package-version',default='0.1.0~m10');p.add_argument('--milestone',choices=['m6','m7','m8','m9','m10'],default='m10');args=p.parse_args()
ROOT=Path(__file__).resolve().parent.parent
IMAGE=ROOT/'.build/vm-images/noble.qcow2'
digest=hashlib.sha256()
with IMAGE.open('rb') as stream:
    for chunk in iter(lambda:stream.read(1048576),b''):digest.update(chunk)
assert digest.hexdigest()==IMAGE.with_suffix('.source').read_text().splitlines()[1]
class Hub:
    def __init__(self):
        self.server=socket.socket();self.server.bind(('127.0.0.1',0));self.server.listen(4);self.port=self.server.getsockname()[1];self.stop=False;self.thread=threading.Thread(target=self.run,daemon=True);self.thread.start()
    def run(self):
        clients={}
        try:
            while not self.stop:
                for stream in select.select([self.server,*clients],[],[],.2)[0]:
                    if stream is self.server:
                        connection,_=stream.accept();connection.settimeout(1)
                        if len(clients)>=4:connection.close()
                        else:clients[connection]=bytearray()
                        continue
                    try:
                        data=stream.recv(65536)
                        if not data:raise OSError('closed')
                        buffer=clients[stream];buffer.extend(data)
                        while len(buffer)>=4:
                            size=struct.unpack('!I',buffer[:4])[0]
                            if not 14<=size<=65536:raise OSError('Ethernet frame bound')
                            if len(buffer)<size+4:break
                            frame=bytes(buffer[:size+4]);del buffer[:size+4]
                            for other in list(clients):
                                if other is not stream:
                                    try:other.sendall(frame)
                                    except OSError:clients.pop(other,None);other.close()
                    except OSError:clients.pop(stream,None);stream.close()
        finally:
            for stream in clients:stream.close()
            self.server.close()
    def close(self):self.stop=True;self.thread.join(timeout=3)
class Guest:
    def __init__(self,work,index,hub):
        self.folder=work/str(index);self.folder.mkdir();self.index=index
        def run(*cmd):subprocess.run(cmd,check=True,stdout=subprocess.DEVNULL)
        run('ssh-keygen','-q','-t','ed25519','-N','','-f',str(self.folder/'ssh'))
        mac=f'52:54:00:da:16:{index+10:02x}';self.ip=f'10.44.0.{index+11}'
        user={'users':[{'name':'tester','shell':'/bin/bash','sudo':'ALL=(ALL) NOPASSWD:ALL','ssh_authorized_keys':[(self.folder/'ssh.pub').read_text().strip()]}],'ssh_pwauth':False,'disable_root':True,'package_update':False,'package_upgrade':False}
        (self.folder/'user-data').write_text('#cloud-config\n'+json.dumps(user));(self.folder/'meta-data').write_text(f'instance-id: {work.name}-{index}\nlocal-hostname: dainet-{index}\n')
        (self.folder/'network').write_text(json.dumps({'version':2,'ethernets':{'uplink':{'match':{'macaddress':f'52:54:00:da:15:{index+10:02x}'},'dhcp4':True},'dnlan':{'match':{'macaddress':mac},'set-name':'dnlan','addresses':[self.ip+'/24']}}}))
        run('cloud-localds','--network-config',str(self.folder/'network'),str(self.folder/'seed.img'),str(self.folder/'user-data'),str(self.folder/'meta-data'))
        run('qemu-img','create','-f','qcow2','-F','qcow2','-b',str(IMAGE),str(self.folder/'disk.qcow2'),'8G')
        with socket.socket() as probe:probe.bind(('127.0.0.1',0));self.port=probe.getsockname()[1]
        self.log=(self.folder/'serial.log').open('w')
        self.process=subprocess.Popen(['qemu-system-x86_64','-enable-kvm','-cpu','host','-m','2048','-smp','2','-nographic','-monitor','none','-drive',f'file={self.folder}/disk.qcow2,if=virtio','-drive',f'file={self.folder}/seed.img,if=virtio,format=raw','-netdev',f'user,id=wan,hostfwd=tcp:127.0.0.1:{self.port}-:22','-device',f'virtio-net-pci,netdev=wan,mac=52:54:00:da:15:{index+10:02x}','-netdev',f'socket,id=lan,connect=127.0.0.1:{hub.port}','-device',f'virtio-net-pci,netdev=lan,mac={mac}'],stdout=self.log,stderr=subprocess.STDOUT)
        self.ssh=['ssh','-i',str(self.folder/'ssh'),'-p',str(self.port),'-o','StrictHostKeyChecking=accept-new','-o',f'UserKnownHostsFile={self.folder}/known_hosts','-o','ConnectTimeout=3','-o','BatchMode=yes','tester@127.0.0.1']
    def command(self,*args,check=True,timeout=90):
        try:value=subprocess.run(self.ssh+[shlex.join(args)],capture_output=True,text=True,timeout=timeout)
        except subprocess.TimeoutExpired as error:
            def tail(value):return (value.decode(errors='replace') if isinstance(value,bytes) else value or '')[-4000:]
            print(f'node {self.index} timed-out command output: {tail(error.stdout)} {tail(error.stderr)}',flush=True)
            raise
        if check and value.returncode:raise RuntimeError(f'node {self.index}: {args[:3]} failed: {value.stdout[-2000:]} {value.stderr[-2000:]}')
        return value
    def cli(self,*args,check=True):return self.command('sudo','dainet',*args,check=check,timeout=240)
    def copy(self,*files):subprocess.run(['scp','-q','-i',str(self.folder/'ssh'),'-P',str(self.port),'-o',f'UserKnownHostsFile={self.folder}/known_hosts','-o','BatchMode=yes',*[str(f) for f in files],'tester@127.0.0.1:/tmp/dainet-test/'],check=True,timeout=120)
    def ready(self):
        end=time.monotonic()+180
        while time.monotonic()<end:
            if self.process.poll() is not None:raise RuntimeError('guest stopped')
            if self.command('true',check=False).returncode==0:break
            time.sleep(1)
        else:raise RuntimeError('guest SSH timeout')
        self.command('sudo','cloud-init','status','--wait',timeout=120);self.command('mkdir','-p','/tmp/dainet-test')
        package=ROOT/'dist'/f'dainet_{args.package_version}_amd64.deb'
        self.copy(package,Path(str(package)+'.sha256'),Path(str(package)+'.sha256.asc'),ROOT/'dist/install.py',ROOT/'.build/test-release.gpg',ROOT/'.build/runtime-fixtures.tar')
        # Desktop candidates install GTK/Polkit and their distribution packages
        # on each clean host. Bound provisioning separately from protocol and
        # inference deadlines; the old daemon-only 180s fixture budget is too
        # short for this dependency set on the public distribution mirrors.
        self.command('sudo','python3','/tmp/dainet-test/install.py','/tmp/dainet-test/'+package.name,'--version',args.package_version,'--keyring','/tmp/dainet-test/test-release.gpg',timeout=300)
        self.command('tar','-xf','/tmp/dainet-test/runtime-fixtures.tar','-C','/tmp/dainet-test',timeout=120)
        self.command('sudo','apt-get','update',timeout=180);self.command('sudo','apt-get','-y','--no-install-recommends','install','python3-venv',timeout=180)
        self.command('sudo','dainet-install-runtime','--offline','--wheelhouse','/tmp/dainet-test/ml-wheels',timeout=360)
        self.identity=json.loads(self.cli('identity','show','--json').stdout)
        print(f'node {self.index}: installed pinned runtime; unique identity created',flush=True)
    def close(self):
        self.process.terminate()
        try:self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:self.process.kill();self.process.wait()
        self.log.close()
def wait(test,reason,seconds=40):
    end=time.monotonic()+seconds
    while time.monotonic()<end:
        try:
            if test():return
        except (RuntimeError,KeyError,json.JSONDecodeError):pass
        time.sleep(.2)
    raise AssertionError(reason)
with tempfile.TemporaryDirectory(prefix='dainet-four-',dir=ROOT/'.build') as directory:
    guests=[];hub=Hub()
    try:
        for i in range(4):guests.append(Guest(Path(directory),i,hub))
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:list(pool.map(lambda g:g.ready(),guests))
        identities=[g.identity['node_id'] for g in guests];assert len(set(identities))==4
        for g in guests:
            bootstrap=[f'/ip4/{other.ip}/tcp/4011/p2p/{other.identity["peer_id"]}' for other in guests if other is not g]
            text='\n[network]\nserve_storage=true\nserve_compute='+str(args.milestone in ('m7','m8','m9','m10') and (g.index in (1,2) or args.milestone in ('m9','m10') and g.index==3)).lower()+'\nlisten='+json.dumps([f'/ip4/{g.ip}/tcp/4011'])+'\nbootstrap='+json.dumps(bootstrap)+'\nallowlist='+json.dumps(identities)+'\n[resources]\nenabled=true\nmax_seconds=60\n[registry]\nnetwork="controlled-m6"\nproposers='+json.dumps([identities[0]])+'\nvalidators='+json.dumps(identities[:3])+'\nquorum=2\nallow_validation=true\n[gateway]\nlisten="127.0.0.1:8123"\nlocal_models=[]\n'
            text=text.replace('max_seconds=60','max_seconds=180') if args.milestone in ('m8','m9','m10') else text
            extra=g.folder/'policy.toml';extra.write_text(text);g.copy(extra)
            g.command('sudo','python3','-c',"from pathlib import Path; p=Path('/etc/dainet/config.toml');s=p.read_text();s=s.replace('sharing = false','sharing = true') if "+repr(args.milestone in ('m7','m8','m9','m10') and (g.index in (1,2) or args.milestone in ('m9','m10') and g.index==3))+" else s;p.write_text(s+Path('/tmp/dainet-test/policy.toml').read_text())")
            g.command('sudo','systemctl','restart','dainet-runtime','dainet')
        for g in guests:wait(lambda:len(json.loads(g.cli('peer','list','--json').stdout)['peers'])>=3,'four-host encrypted discovery')
        proposer,a,b,observer=guests
        root=json.loads(proposer.cli('model','import','/tmp/dainet-test/tiny-gpt2/import.json','/tmp/dainet-test/tiny-gpt2').stdout)['root']
        assert json.loads(proposer.cli('model','propose',root).stdout)['state']=='pending'
        assert proposer.cli('model','validate',root,check=False).returncode!=0
        for g in guests[1:]:
            g.cli('model','fetch',root,proposer.identity['peer_id']);g.cli('model','sync',root,proposer.identity['peer_id'])
            assert json.loads(g.cli('model','admission',root).stdout)['state']=='pending'
        assert observer.cli('job','submit',root,'hello world',check=False).returncode!=0
        assert json.loads(a.cli('model','validate',root).stdout)['approvals']==1
        assert json.loads(b.cli('model','validate',root).stdout)['approvals']==1
        providers=a.identity['peer_id']+','+b.identity['peer_id']
        assert json.loads(observer.cli('model','sync',root,providers).stdout)['state']=='admitted'
        proposer.command('sudo','systemctl','stop','dainet')
        assert observer.cli('job','submit',root,'hello world','--max-tokens','4').stdout.strip()=='world world world world'
        if args.milestone in ('m7','m8','m9','m10'):
            a.cli('model','sync',root,b.identity['peer_id'])
            b.cli('model','sync',root,a.identity['peer_id'])
            wait(lambda:sum(p['compute'] and p['connected'] for p in json.loads(observer.cli('peer','list','--json').stdout)['peers'])==2,'compute advertisements')
            receipt_baseline=0
            if args.milestone in ('m9','m10'):
                assert json.loads(observer.cli('credits','balance').stdout)['available']==0
                assert observer.cli('job','submit',root,'hello','--mode','community','--max-tokens','1','--budget','1',check=False).returncode!=0
                for contributor in [a,b]:
                    assert json.loads(contributor.cli('credits','reconcile',observer.identity['peer_id']).stdout)['converged']
                    assert json.loads(contributor.cli('credits','balance').stdout)['available']==8
                    contributor.cli('job','submit',root,'hello world','--mode','community','--providers',observer.identity['peer_id'],'--max-tokens','8','--budget','8')
                observer.cli('credits','reconcile',providers)
                assert json.loads(observer.cli('credits','balance').stdout)['available']==16
                receipt_baseline=len(json.loads(observer.cli('credits','receipts').stdout));assert receipt_baseline==2
                print('USEFUL_CONTRIBUTION_EARNS_SPENDABLE_PROVISIONAL_CREDITS_GATE_PASS',flush=True)
            observer.cli('model','unpin',root);assert json.loads(observer.cli('model','gc').stdout)['ids']
            observer.command('sudo','python3','-c',"from pathlib import Path;assert not list(Path('/var/cache/dainet/models/chunks').iterdir())")
            observer.command('sudo','systemctl','stop','dainet-runtime')
            assert observer.cli('job','submit',root,'hello world','--max-tokens','4','--mode','community','--budget','3',check=False).returncode!=0
            remote=observer.cli('job','submit',root,'hello world','--max-tokens','4','--mode','community','--budget','4','--providers',b.identity['peer_id'])
            assert remote.stdout.strip()=='world world world world',remote.stdout
            receipts=json.loads(observer.cli('credits','receipts').stdout);assert len(receipts)==receipt_baseline+1 and receipts[0]['acknowledged'] and receipts[0]['provisional_units']==4
            wait(lambda:any(r['acknowledged'] for r in json.loads(b.cli('credits','receipts').stdout)),'provider receives signed acknowledgment')
            print('COMMUNITY_STREAM_AND_SIGNED_RECEIPT_GATE_PASS',flush=True)
            def units(g):return g.command('sudo','systemctl','list-units','--all','--plain','--no-legend','dainet-job-*.service').stdout.splitlines()
            with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
                running=pool.submit(lambda:observer.cli('job','submit',root,'hello world','--max-tokens','4','--mode','community','--budget','4','--providers',a.identity['peer_id'],check=False))
                wait(lambda:bool(units(a)),'remote reservation starts actual worker')
                unit=units(a)[0].split()[0]
                a.command('sudo','systemctl','kill','--kill-who=main','--signal=STOP',unit)
                blocked=observer.cli('job','submit',root,'hello','--max-tokens','4','--mode','community','--budget','4','--providers',a.identity['peer_id'],check=False)
                assert blocked.returncode!=0,'provider oversubscribed reserved capacity'
                a.command('sudo','systemctl','stop','dainet')
                assert running.result(timeout=15).returncode!=0
            assert len(json.loads(observer.cli('credits','receipts').stdout))==receipt_baseline+1,'failed provider produced an extra charge'
            a.command('sudo','systemctl','start','dainet')
            wait(lambda:not units(a),'lost provider releases worker')
            with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
                running=pool.submit(lambda:observer.cli('job','submit',root,'hello world','--max-tokens','4','--mode','community','--budget','4','--providers',b.identity['peer_id'],check=False))
                wait(lambda:bool(units(b)),'cancel target starts actual worker')
                unit=units(b)[0].split()[0];b.command('sudo','systemctl','kill','--kill-who=main','--signal=STOP',unit)
                job=json.loads(observer.cli('job','history').stdout)[0]['id']
                assert json.loads(observer.cli('job','cancel',job).stdout)['state']=='CANCELLED'
                assert running.result(timeout=15).returncode!=0
            wait(lambda:not units(b),'cancelled reservation releases worker')
            assert len(json.loads(observer.cli('credits','receipts').stdout))==receipt_baseline+1
            print('REMOTE_RESERVATION_LOSS_CANCEL_NO_DOUBLE_CHARGE_GATE_PASS',flush=True)
        if args.milestone in ('m8','m9','m10'):
            proposer.command('sudo','systemctl','start','dainet')
            proposer.command('/opt/dainet/runtime/venv/bin/python3','/usr/lib/dainet/runtime/make_fixture.py','/tmp/dainet-test/pipeline','--pipeline')
            pipeline=json.loads(proposer.cli('model','import','/tmp/dainet-test/pipeline/import.json','/tmp/dainet-test/pipeline').stdout)['root']
            proposer.cli('model','propose',pipeline)
            for g in [a,b]:
                g.cli('model','fetch',pipeline,proposer.identity['peer_id']);g.cli('model','sync',pipeline,proposer.identity['peer_id'])
                assert json.loads(g.cli('model','validate',pipeline).stdout)['approvals']==1
            for g,other in [(a,b),(b,a)]:g.cli('model','sync',pipeline,other.identity['peer_id'])
            observer.cli('model','sync',pipeline,providers)
            if args.milestone in ('m9','m10'):observer.cli('credits','reconcile',providers)
            for g,stage in [(a,1),(b,2)]:
                g.cli('model','unpin',pipeline);g.cli('model','gc')
                g.cli('model','fetch',pipeline,proposer.identity['peer_id'],'--stage',str(stage))
                manifest=json.loads(g.cli('model','inspect',pipeline).stdout)
                absent=[c['hash'][7:] for artifact in manifest['artifacts'] if artifact['path']==f'stage{3-stage}.safetensors' for c in artifact['chunks']]
                g.command('sudo','python3','-c',"from pathlib import Path;assert all(not (Path('/var/cache/dainet/models/chunks')/h).exists() for h in "+repr(absent)+")")
            proposer.command('sudo','systemctl','stop','dainet')
            start=time.monotonic();result=observer.cli('job','submit',pipeline,'hello world','--mode','pipeline','--providers',providers,'--max-tokens','2','--budget','4',check=False)
            assert result.returncode==0 and result.stdout.strip()=='world world',(time.monotonic()-start,result.stdout,result.stderr)
            stage_receipts=[r for r in json.loads(observer.cli('credits','receipts').stdout) if r['work'].startswith('stage')]
            assert len(stage_receipts)==4 and all(r['acknowledged'] for r in stage_receipts)
            print(f'TWO_PEER_REAL_SHARDS_REFERENCE_GATE_PASS elapsed_seconds={time.monotonic()-start:.2f}',flush=True)
            observer.cli('model','fetch',pipeline,a.identity['peer_id'],'--stage','1');observer.command('sudo','systemctl','start','dainet-runtime')
            result=observer.cli('job','submit',pipeline,'hello world','--mode','hybrid','--providers',b.identity['peer_id'],'--max-tokens','2','--budget','2')
            assert result.stdout.strip()=='world world'
            print('HYBRID_LOCAL_STAGE_REMOTE_STAGE_GATE_PASS',flush=True)
            with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
                running=pool.submit(lambda:observer.cli('job','submit',pipeline,'hello world','--mode','pipeline','--providers',providers,'--max-tokens','2','--budget','4',check=False))
                wait(lambda:bool(units(a)),'pipeline stage worker starts')
                a.command('sudo','systemctl','stop','dainet')
                assert running.result(timeout=15).returncode!=0
            a.command('sudo','systemctl','start','dainet');wait(lambda:not units(a),'stage-loss cleanup')
            print('PIPELINE_STAGE_LOSS_BOUNDED_FAILURE_GATE_PASS',flush=True)
        # Corruption is detected before validation and preserved as a signed rejection.
        model=json.loads(b.cli('model','inspect',root).stdout)
        corruption=b.folder/'corrupt.py';corruption.write_text("from pathlib import Path\np=Path('/var/cache/dainet/models/chunks')/"+repr(model['artifacts'][0]['chunks'][0]['hash'][7:])+"\np.write_bytes(b'corrupt')\n")
        b.copy(corruption);b.command('sudo','python3','/tmp/dainet-test/corrupt.py')
        assert json.loads(b.cli('model','validate',root).stdout)['state']=='rejected'
        assert json.loads(observer.cli('model','sync',root,b.identity['peer_id']).stdout)['state']=='rejected'
        assert observer.cli('job','submit',root,'hello',check=False).returncode!=0
        assert json.loads(a.cli('model','revoke',root).stdout)['state']=='revoked'
        assert json.loads(observer.cli('model','sync',root,a.identity['peer_id']).stdout)['state']=='revoked'
        observer.command('sudo','systemctl','restart','dainet');assert json.loads(observer.cli('model','admission',root).stdout)['records']>=5
        proposer.command('sudo','systemctl','start','dainet')
        proposer.command('sudo','python3','-c',"import json;from pathlib import Path;p=Path('/tmp/dainet-test/tiny-gpt2/import.json');v=json.loads(p.read_text());v['remote_code']=True;p.write_text(json.dumps(v))")
        assert proposer.cli('model','import','/tmp/dainet-test/tiny-gpt2/import.json','/tmp/dainet-test/tiny-gpt2',check=False).returncode!=0
        print('FOUR_HOST_MODEL_ADMISSION_REJECTION_REVOCATION_GATE_PASS',flush=True)
        if args.milestone in ('m9','m10'):
            all_other=','.join(g.identity['peer_id'] for g in guests if g is not observer)
            merged=json.loads(observer.cli('credits','reconcile',all_other).stdout);assert merged['converged']
            states=[json.loads(g.cli('credits','balance').stdout) for g in guests]
            assert len({v['digest'] for v in states})==1 and all(v['status']=='PROVISIONAL' for v in states)
            assert states[3]['available']==6
            for g in guests:
                view=json.loads(g.cli('management','credits').stdout)['result']
                assert view['public_account'] is None and view['sponsored_allowance'] is None
                report=view['report'];balance=report['balance']
                assert balance['provisional'] and balance['status']=='PROVISIONAL'
                assert report['received']-report['spent']==balance['net']
                assert report['service_received']+report['private_grants_received']==report['received']
                assert all(row['evidence']['sender']==g.identity['node_id'] or row['evidence']['recipient']==g.identity['node_id'] for row in report['recent'])
                assert len(report['recent'])<=32
            assert report['service_received']==16 and report['private_grants_received']==0 and report['spent']==10
            print('MANAGEMENT_REAL_EARN_SPEND_RECEIPT_PROJECTION_GATE_PASS',flush=True)
            reputation=json.loads(observer.cli('reputation','show').stdout)
            assert reputation['contribution_units']==16 and reputation['dimensions']['execution_correctness']['confidence']==0
            print('SIGNED_ACCOUNTING_RECONCILIATION_AND_REPUTATION_GATE_PASS',flush=True)
            if args.milestone=='m10':
                for g in guests:
                    g.cli('model','sync',pipeline,','.join(p.identity['peer_id'] for p in [a,b] if p is not g))
                    policy=g.folder/'replication.toml'
                    policy.write_text('\n[replication]\nenabled=true\nroots='+json.dumps([pipeline])+'\nminimum=2\nmaximum=3\nminimum_domains=2\ninterval_seconds=5\nlease_seconds=60\ndomain="vm-'+str(g.index)+'"\n')
                    g.copy(policy)
                    g.command('sudo','python3','-c',"from pathlib import Path;p=Path('/etc/dainet/config.toml');p.write_text(p.read_text()+Path('/tmp/dainet-test/replication.toml').read_text())")
                    g.command('sudo','systemctl','restart','dainet')
                    if g in [b,observer]:g.cli('node','pause')
                def health(g):return json.loads(g.cli('model','health',pipeline,'--network').stdout)
                wait(lambda:health(a)['live_replicas']==2,'autonomous initial replication with two eligible custodians',seconds=150)
                wait(lambda:sum(health(g)['successful_challenges'] for g in [proposer,a])>0,'independent sampled custody proof',seconds=90)
                initial=[health(g) for g in [proposer,a]]
                assert sum(h['repaired_bytes'] for h in initial)>0
                stopped=int(time.time())
                proposer.command('sudo','systemctl','stop','dainet')
                for g in [b,observer]:
                    local=json.loads(g.cli('model','health',pipeline).stdout)
                    assert local['verified_chunks']<local['total_chunks'],'replacement must initially lack a complete replica'
                    g.cli('node','resume')
                wait(lambda:sum(health(g)['repaired_bytes'] for g in [b,observer])>0,'replacement downloads missing data after custodian loss',seconds=150)
                wait(lambda:all(health(g)['live_replicas']>=2 and health(g)['last_check']>stopped+5 for g in [a,b,observer]),'repair after bootstrap custodian loss',seconds=150)
                # Each live complete copy must consist of independently verified chunks.
                complete=0
                for g in [a,b,observer]:
                    h=json.loads(g.cli('model','health',pipeline).stdout)
                    if h['verified_chunks']==h['total_chunks']:complete+=1
                assert complete>=2
                print('AUTONOMOUS_REPLICATION_LOSS_REPAIR_AND_CUSTODY_PROOF_GATE_PASS',flush=True)
                proposer.command('sudo','systemctl','start','dainet')
                observer.cli('credits','reconcile',all_other)
                observer.cli('credits','export','/var/lib/dainet/repair-evidence')
                receipts=json.loads(observer.cli('credits','receipts').stdout)
                assert any(r['work']=='storage-proof' and 0<r['verified_bytes']<=256 for r in receipts)
                assert health(observer)['target']<=3
                print('CAPPED_REPLICATION_HEALTH_AND_SIGNED_STORAGE_ACCOUNTING_GATE_PASS',flush=True)
            helper=ROOT/'target/x86_64-unknown-linux-musl/release/examples/adversarial_receipt'
            for g in [observer,a]:g.copy(helper)
            observer.cli('credits','export','/var/lib/dainet/test-credit-export')
            observer.command('sudo','chown','dainet:dainet','/var/lib/dainet/test-credit-export')
            observer.command('sudo','runuser','-u','dainet','--','/tmp/dainet-test/adversarial_receipt','alter','/var/lib/dainet/identity.key','/var/lib/dainet/jobs.sqlite3','/var/lib/dainet/test-credit-export','/var/lib/dainet/test-conflict-partial',a.identity['node_id'])
            partial=a.folder/'partial';partial.write_text(observer.command('sudo','cat','/var/lib/dainet/test-conflict-partial').stdout);a.copy(partial)
            a.command('sudo','runuser','-u','dainet','--','/tmp/dainet-test/adversarial_receipt','ack','/var/lib/dainet/identity.key','/var/lib/dainet/jobs.sqlite3','/tmp/dainet-test/partial','/var/lib/dainet/test-conflict',a.identity['node_id'])
            a.cli('credits','import','/var/lib/dainet/test-conflict')
            assert json.loads(a.cli('credits','balance').stdout)['status']=='DISPUTED'
            observer.cli('credits','reconcile',all_other)
            states=[json.loads(g.cli('credits','balance').stdout) for g in guests]
            assert all(v['status']=='DISPUTED' and v['available']==0 and v['disputed_jobs']==1 for v in states)
            for g in guests:
                report=json.loads(g.cli('management','credits').stdout)['result']['report']
                assert report['balance']['status']=='DISPUTED' and report['balance']['available']==0
                assert report['received']-report['spent']==report['balance']['net']
            print('MANAGEMENT_DISPUTED_CREDITS_FAIL_CLOSED_GATE_PASS',flush=True)
            print('COLLUDING_SIGNED_RECEIPTS_RETAINED_DISPUTED_NO_SILENT_BALANCE_GATE_PASS',flush=True)
    except Exception:
        for g in guests:
            try:print(f'node {g.index} logs:',g.command('sudo','journalctl','--no-pager','-n','25','-u','dainet','-u','dainet-runtime',check=False,timeout=10).stdout[-4000:],flush=True)
            except Exception:pass
        raise
    finally:
        for g in guests:g.close()
        hub.close()
