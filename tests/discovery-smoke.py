#!/usr/bin/env python3
"""Three independent daemons discover, exchange signed records, and lose bootstrap."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
root=Path(__file__).resolve().parent.parent
cli=root/'target/debug/dainet'; daemon=root/'target/debug/dainetd'
assert os.geteuid()!=0
with tempfile.TemporaryDirectory(prefix='dn-net-') as name:
    folder=Path(name); nodes={}; processes=[]
    def command(node,*args): return [str(cli),'--config',str(nodes[node]['config']),*args]
    def snapshot(node):
        return json.loads(subprocess.check_output(command(node,'network','status','--json'),stderr=subprocess.DEVNULL))
    def wait(predicate,reason,seconds=30):
        end=time.monotonic()+seconds
        while time.monotonic()<end:
            try:
                if predicate(): return
            except (subprocess.CalledProcessError,KeyError): pass
            time.sleep(.2)
        raise AssertionError(reason)
    def start(node):
        log=(folder/(node+'.log')).open('ab')
        process=subprocess.Popen([str(daemon),'--config',str(nodes[node]['config'])],stdout=log,stderr=log)
        processes.append((process,log)); nodes[node]['process']=process
        wait(lambda:len(snapshot(node)['listeners'])>0,'listener startup '+node)
    try:
        for node in ['bootstrap','b','c']:
            home=folder/node; home.mkdir(mode=0o700); config=home/'config.toml'
            env=dict(os.environ,XDG_DATA_HOME=str(home/'data'),XDG_CACHE_HOME=str(home/'cache'),XDG_RUNTIME_DIR=str(home/'run'))
            subprocess.run([str(cli),'--config',str(config),'init','--user'],check=True,stdout=subprocess.DEVNULL,env=env)
            identity=json.loads(subprocess.check_output([str(cli),'--config',str(config),'identity','show','--json']))
            nodes[node]={'config':config,**identity}
        allow=[nodes[n]['node_id'] for n in nodes]
        def configure(node,bootstrap):
            with nodes[node]['config'].open('a') as out:
                listen='/ip4/127.0.0.1/udp/0/quic-v1' if '--quic' in sys.argv else '/ip4/127.0.0.1/tcp/0'
                out.write('\n[network]\nlisten='+json.dumps([listen])+'\nallowlist='+json.dumps(allow)+'\nbootstrap='+json.dumps(bootstrap)+'\n')
                out.write('\n[registry]\nnetwork="empty-credit-transport"\nproposers='+json.dumps([allow[0]])+'\nvalidators='+json.dumps(allow)+'\nquorum=2\nallow_validation=false\n')
        configure('bootstrap',[]); start('bootstrap')
        bootstrap=snapshot('bootstrap')['listeners'][0]+'/p2p/'+nodes['bootstrap']['peer_id']
        for node in ['b','c']: configure(node,[bootstrap]); start(node)
        def connected(left,right):
            return any(p['peer_id']==nodes[right]['peer_id'] and p['connected'] and p['signed_record_fresh'] for p in snapshot(left)['peers'])
        wait(lambda:connected('b','c') and connected('c','b'),'DHT discovery and authenticated signed capability exchange')
        def sequence(left,right): return next(p['record_sequence'] for p in snapshot(left)['peers'] if p['peer_id']==nodes[right]['peer_id'])
        empty=json.loads(subprocess.check_output(command('b','credits','reconcile',nodes['c']['peer_id']),timeout=40))
        assert empty['converged'] and empty['balance']['objects']==0 and empty['balance']['available']==0
        print('EMPTY_LEDGER_PEER_RECONCILIATION_GATE_PASS')
        old_b,old_c=sequence('b','c'),sequence('c','b')
        nodes['bootstrap']['process'].terminate(); nodes['bootstrap']['process'].wait(timeout=5)
        time.sleep(6)
        wait(lambda:connected('b','c') and connected('c','b') and sequence('b','c')>old_b and sequence('c','b')>old_c,'fresh DHT updates after bootstrap shutdown')
        peer=nodes['c']['peer_id']
        subprocess.run(command('b','peer','ban',peer),check=True)
        wait(lambda:any(p['peer_id']==peer and p['banned'] and not p['connected'] for p in snapshot('b')['peers']),'ban enforcement')
        nodes['b']['process'].terminate(); nodes['b']['process'].wait(timeout=5); start('b')
        wait(lambda:any(p['peer_id']==peer and p['banned'] for p in snapshot('b')['peers']),'ban persistence')
        subprocess.run(command('b','peer','unban',peer),check=True)
        wait(lambda:any(p['peer_id']==peer and not p['banned'] for p in snapshot('b')['peers']),'unban persistence')
        wait(lambda:connected('b','c') and connected('c','b'),'reconnect from persisted addresses without bootstrap')
        print('DISCOVERY_BOOTSTRAP_SHUTDOWN_GATE_PASS')
    except Exception:
        for node in nodes:
            try:print(node+' snapshot '+json.dumps(snapshot(node)))
            except (OSError,subprocess.CalledProcessError):pass
        for path in folder.glob('*.log'): print(path.name+'\n'+path.read_text()[-4000:])
        raise
    finally:
        for process,log in processes:
            if process.poll() is None:
                process.terminate()
                try: process.wait(timeout=5)
                except subprocess.TimeoutExpired: process.kill(); process.wait()
            log.close()
