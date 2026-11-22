#!/usr/bin/env python3
"""Real pinned-artifact import into a disposable daemon; no GPU execution claim."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
ROOT=Path(__file__).resolve().parents[1]
assert os.geteuid()!=0
spec=importlib.util.spec_from_file_location('fetch_model',ROOT/'runtime/python/fetch_model.py')
fetch=importlib.util.module_from_spec(spec);spec.loader.exec_module(fetch)
old={'__name__':'prior_catalog','__file__':str(ROOT/'runtime/python/fetch_model.py')}
exec(compile(subprocess.check_output(['git','show','HEAD:runtime/python/fetch_model.py']),old['__file__'],'exec'),old)
assert old['import_spec']()==fetch.import_spec('cpu'),'existing CPU catalog identity changed'
with tempfile.TemporaryDirectory(prefix='dainet-cuda-catalog-') as name:
    home=Path(name);config=home/'config.toml'
    env=dict(os.environ,XDG_DATA_HOME=str(home/'data'),XDG_CACHE_HOME=str(home/'cache'),XDG_RUNTIME_DIR=str(home/'run'))
    cli=[str(ROOT/'target/debug/dainet'),'--config',str(config)]
    subprocess.run(cli+['init','--user'],env=env,check=True,capture_output=True)
    log=(home/'daemon.log').open('wb')
    process=subprocess.Popen([str(ROOT/'target/debug/dainetd'),'--config',str(config)],stdout=log,stderr=log)
    def call(*args):return json.loads(subprocess.check_output(cli+list(args),stderr=subprocess.PIPE))
    try:
        deadline=time.monotonic()+15
        while True:
            try:call('management','snapshot');break
            except subprocess.CalledProcessError:
                if time.monotonic()>=deadline:raise
                time.sleep(.1)
        roots={}
        for profile in ('cpu','cuda'):
            document=home/(profile+'.json');document.write_text(json.dumps(fetch.import_spec(profile)))
            roots[profile]=call('model','import',str(document),str(ROOT/'.build/smollm2-135m'))['root']
        assert roots['cpu']!=roots['cuda']
        models={key:call('model','inspect',root) for key,root in roots.items()}
        assert models['cpu']['artifacts']==models['cuda']['artifacts']
        assert models['cpu']['minimum_vram']==0 and models['cuda']['minimum_vram']==2*1024**3
        assert models['cuda']['runtime']=='smollm2-135m-instruct-cuda-v1'
        assert models['cpu']['runtime']=='smollm2-135m-instruct-v1'
        state=call('management','snapshot')['result']
        assert not state['sharing'] and not state['saved_resources']['enabled']
        for root in roots.values():assert call('model','health',root)['verified_chunks']>0
        print(json.dumps({'gate':'ACTUAL_TRAINED_CPU_CUDA_SEPARATE_MANIFEST_SHARED_PINNED_BYTES_NO_IMPLICIT_EXECUTION_PASS','roots':roots,'existing_cpu_import_spec_unchanged':True,'scope':'real disposable node and pinned artifacts; no GPU execution or public admission claim'}),flush=True)
    finally:
        process.terminate();process.wait(timeout=5);log.close()
