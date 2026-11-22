"""Desktop transport. System mode authorizes one bounded helper session through Polkit."""
import json
from pathlib import Path
import select
import subprocess
import threading
from bridge import execute, stream, MAX_FRAME

class Client:
    def __init__(self, config=None, cli='/usr/bin/dainet'):
        self.config=config;self.cli=cli;self.process=None;self.sequence=0;self.lock=threading.Lock();self.cancelled=threading.Event()
    def call(self, operation, arguments=None):
        with self.lock:
            self.sequence+=1
            request={'version':1,'id':self.sequence,'operation':operation,'arguments':arguments or {}}
            if operation=='public-model-download':self.cancelled.clear()
            if self.config is not None:reply=execute(request,self.cli,self.config,self.cancelled.is_set if operation=='public-model-download' else lambda:False)
            elif operation in {'runtime-install','catalog-install','update-install'}:
                setup=Client()
                helper={'runtime-install':'runtime-setup-helper.py','catalog-install':'catalog-install-helper.py','update-install':'update-helper.py'}[operation]
                setup.process=subprocess.Popen(['/usr/bin/pkexec','/usr/lib/dainet/desktop/'+helper],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,bufsize=0)
                try:reply=setup.exchange(request,existing_only=True)
                finally:setup.close()
            else:reply=self.exchange(request)
            if reply.get('version')!=1 or reply.get('id')!=request['id']:raise RuntimeError('Incompatible management response')
            if not reply.get('ok'):raise RuntimeError(reply.get('error',{}).get('message','Node request failed'))
            return reply['result']
    def exchange(self,request,existing_only=False):
        if self.process is None or self.process.poll() is not None:
            if existing_only:raise RuntimeError('Runtime installation authorization was cancelled')
            self.process=subprocess.Popen(['/usr/bin/pkexec','/usr/lib/dainet/desktop/privileged-helper.py'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,bufsize=0)
        payload=(json.dumps(request)+'\n').encode()
        if len(payload)>MAX_FRAME:raise RuntimeError('Request is too large')
        self.send(self.process,payload)
        if not select.select([self.process.stdout],[],[],780 if request['operation']=='public-model-download' else 360 if request['operation']=='catalog-install' else 120)[0]:
            self.close();raise RuntimeError('Authorization or node request timed out')
        raw=self.process.stdout.readline(MAX_FRAME+1)
        if not raw or len(raw)>MAX_FRAME:
            self.close();raise RuntimeError('Authorization was cancelled or the helper stopped')
        return json.loads(raw)
    def stream(self,arguments):
        self.cancelled.clear();self.sequence+=1
        request={'version':1,'id':self.sequence,'operation':'infer','arguments':arguments}
        if self.config is not None:
            yield from stream(request,self.cli,self.config,self.cancelled.is_set)
            return
        self.process=subprocess.Popen(['/usr/bin/pkexec','/usr/lib/dainet/desktop/privileged-helper.py'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,bufsize=0)
        process=self.process
        self.send(process,(json.dumps(request)+'\n').encode())
        try:
            while not self.cancelled.is_set():
                if not select.select([process.stdout],[],[],120)[0]:raise RuntimeError('Authorization or inference stream timed out')
                raw=process.stdout.readline(MAX_FRAME+1)
                if not raw or len(raw)>MAX_FRAME:raise RuntimeError('Inference helper stopped')
                value=json.loads(raw)
                if value.get('version')!=1 or value.get('id')!=request['id']:raise RuntimeError('Incompatible inference response')
                yield value
                if value.get('event') in ['completed','failed']:break
        finally:self.close()
    @staticmethod
    def send(process,payload):
        view=memoryview(payload)
        while view:
            written=process.stdin.write(view)
            if not written:raise RuntimeError('Helper input closed')
            view=view[written:]
    def close(self):
        self.cancelled.set()
        process=self.process;self.process=None
        if process:
            try:
                if process.stdin:process.stdin.close()
            except OSError:pass
            try:process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                try:process.terminate()
                except (PermissionError,ProcessLookupError):pass
