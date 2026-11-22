#!/usr/bin/env python3
"""Isolated CUDA worker; the CPU worker and its payment commitment are unchanged."""
import importlib.util
import os
from pathlib import Path
import pwd
import sys

def load(name):
    spec=importlib.util.spec_from_file_location('dainet_'+name,Path(__file__).with_name(name+'.py'))
    module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);return module
wire=load('wire')
def execute():
    if pwd.getpwuid(os.geteuid()).pw_name!='dainet-worker' or os.access('/var/lib/dainet/identity.key',os.R_OK):raise ValueError('runtime isolation required')
    request=wire.read(sys.stdin.buffer,wire.REQUEST)
    load('smollm_cuda').execute(request,Path('/run/dainet-job/model'),wire,sys.stdout.buffer)
if __name__=='__main__':
    try:execute()
    except Exception:
        wire.write(sys.stdout.buffer,{1:1,3:3,6:'cuda_runtime_failed'},wire.EVENT)
        sys.exit(1)
