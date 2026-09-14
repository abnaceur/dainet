#!/usr/bin/env python3
"""Required M4 real-daemon transfer, restart, integrity and GC scenario."""
import json, os, signal, subprocess, tempfile, time, tomllib
from pathlib import Path
ROOT=Path(__file__).resolve().parent.parent
CLI=ROOT/'target/debug/dainet'; DAEMON=ROOT/'target/debug/dainetd'
assert os.geteuid()!=0
with tempfile.TemporaryDirectory(prefix='dn-store-') as folder:
    folder=Path(folder); nodes={}; processes=[]
    def cmd(node,*args): return [str(CLI),'--config',str(nodes[node]['config']),*args]
    def run(node,*args): return json.loads(subprocess.check_output(cmd(node,*args),stderr=subprocess.PIPE))
    def wait(test,reason,seconds=30):
        end=time.monotonic()+seconds
        while time.monotonic()<end:
            try:
                if test():return
            except (subprocess.CalledProcessError,KeyError,FileNotFoundError):pass
            time.sleep(.05)
        raise AssertionError(reason)
    def providers_connected():
        peers=run('requester','network','status')['peers']
        return all(any(p['peer_id']==nodes[name]['peer_id'] and p['connected']
                       and p['signed_record_fresh'] for p in peers) for name in ('a','b'))
    def start(node):
        log=(folder/(node+'.log')).open('ab');p=subprocess.Popen([str(DAEMON),'--config',str(nodes[node]['config'])],stdout=log,stderr=log);processes.append((p,log));nodes[node]['process']=p
        wait(lambda:run(node,'network','status')['listeners'],'startup '+node)
    try:
        for node in ['a','b','requester']:
            home=folder/node;home.mkdir(mode=0o700);config=home/'config.toml'
            env=dict(os.environ,XDG_DATA_HOME=str(home/'data'),XDG_CACHE_HOME=str(home/'cache'),XDG_RUNTIME_DIR=str(home/'run'))
            subprocess.run([str(CLI),'--config',str(config),'init','--user'],env=env,check=True,stdout=subprocess.DEVNULL)
            identity=json.loads(subprocess.check_output([str(CLI),'--config',str(config),'identity','show','--json']))
            parsed=tomllib.loads(config.read_text());nodes[node]={'config':config,'cache':Path(parsed['cache_dir']),**identity}
        allow=[n['node_id'] for n in nodes.values()]
        for node in nodes:
            bootstrap=[] if node=='a' else [run('a','network','status')['listeners'][0]+'/p2p/'+nodes['a']['peer_id']]
            with nodes[node]['config'].open('a') as f:f.write('\n[network]\nserve_storage=true\nlisten=["/ip4/127.0.0.1/tcp/0"]\nallowlist='+json.dumps(allow)+'\nbootstrap='+json.dumps(bootstrap)+'\n')
            start(node)
        wait(providers_connected,'both authenticated provider connections')
        source=folder/'source';source.mkdir();data=os.urandom(2*1024*1024);(source/'weights.safetensors').write_bytes(data)
        spec={'version':1,'name':'store-fixture','model_version':'1','source':'project generated integrity fixture','author':'dainet','license':'Apache-2.0','architecture':'fixture','task':'storage-integrity','quantization':'none','runtime':'none','runtime_version':'1','strategies':['whole'],'tested_compatibility':'not an executable model','validation_suite':'store-smoke-v1','chunk_size':131072,'weight_format':'safetensors','artifacts':[{'path':'weights.safetensors'}]}
        specfile=folder/'spec.json';specfile.write_text(json.dumps(spec))
        root=run('a','model','import',str(specfile),str(source))['root']
        run('b','model','fetch',root,nodes['a']['peer_id'])
        peers=nodes['a']['peer_id']+','+nodes['b']['peer_id']
        transfer=subprocess.Popen(cmd('requester','model','fetch',root,peers),stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        partial=nodes['requester']['cache']/'partial'
        saved={}
        def freeze_partial():
            # Killing the CLI does not cancel an in-flight daemon append. Freeze
            # that process before inspecting partial files to avoid racing its
            # verified atomic rename. No product timing or test hook is changed.
            if not any(p.stat().st_size>0 for p in partial.iterdir()):return False
            process=nodes['requester']['process']
            process.send_signal(signal.SIGSTOP)
            _,status=os.waitpid(process.pid,os.WUNTRACED)
            assert os.WIFSTOPPED(status),'requester exited before interruption'
            saved.update({p.name:p.stat().st_size for p in partial.iterdir()
                          if 0<p.stat().st_size<spec['chunk_size']})
            if saved:return True
            process.send_signal(signal.SIGCONT)
            return False
        wait(freeze_partial,'partial transfer frozen before completion',10)
        transfer.kill();transfer.communicate(timeout=5)
        assert saved and any(saved.values())
        nodes['requester']['process'].kill();nodes['requester']['process'].wait(timeout=5);start('requester')
        assert all((partial/name).stat().st_size>=size for name,size in saved.items())
        wait(providers_connected,'both provider connections recover after requester crash')
        # A corrupt source must fail closed; requester can retrieve from B.
        model=run('a','model','inspect',root)
        corrupt=model['artifacts'][0]['chunks'][4]['hash'][7:]
        (nodes['a']['cache']/'chunks'/corrupt).write_bytes(b'corrupt provider bytes')
        done=run('requester','model','fetch',root,peers)
        assert len(done['bytes_by_peer'])==2,done
        assert run('requester','model','health',root)['verified_chunks']==16
        assembled=b''.join((nodes['requester']['cache']/'chunks'/c['hash'][7:]).read_bytes() for c in model['artifacts'][0]['chunks'])
        assert assembled==data
        assert run('a','model','health',root)['verified_chunks']==15
        assert run('requester','model','health',root,nodes['a']['peer_id'])['verified_chunks']==15
        wait(lambda:any(root in p['model_roots'] for p in run('requester','network','status')['peers']),'signed model discovery pointers')
        assert run('requester','model','gc')['ids']==[]
        subprocess.run(cmd('requester','model','unpin',root),check=True,stdout=subprocess.DEVNULL)
        assert len(run('requester','model','gc')['ids'])==16
        print('STORE_MULTISOURCE_RESUME_CORRUPTION_GATE_PASS')
    except Exception as error:
        if isinstance(error,subprocess.CalledProcessError):print('command stderr: '+(error.stderr or b'').decode(errors='replace')[-3000:])
        for path in folder.glob('*.log'):print(path.name+'\n'+path.read_text()[-3000:])
        raise
    finally:
        for process,log in processes:
            if process.poll() is None:
                process.send_signal(signal.SIGCONT)
                process.terminate()
                try:process.wait(timeout=5)
                except subprocess.TimeoutExpired:process.kill();process.wait()
            log.close()
