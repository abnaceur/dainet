#!/usr/bin/env python3
"""Resolve existing hash-locked wheels into a reviewable, byte-sized Linux catalog.
Uses pip's bundled wheel tag parser for development only; installed tools use JSON.
"""
import concurrent.futures,hashlib,html.parser,json,re,sys,urllib.parse,urllib.request
from pathlib import Path
from pip._vendor.packaging.utils import parse_wheel_filename
from pip._internal.utils.compatibility_tags import get_supported
ROOT=Path(__file__).resolve().parents[1]
class Links(html.parser.HTMLParser):
    def __init__(self):super().__init__();self.links=[]
    def handle_starttag(self,tag,attrs):
        if tag=='a':self.links.extend(v for k,v in attrs if k=='href')
def get(url):
    with urllib.request.urlopen(url,timeout=60) as response:
        data=response.read(8*1024*1024+1)
    if len(data)>8*1024*1024:raise ValueError('metadata size')
    return data
locks={kind:(ROOT/'runtime/python'/('requirements.lock' if kind=='cpu' else 'requirements-cuda.lock')).read_bytes() for kind in ('cpu','cuda')}
requirements={}
for kind,raw in locks.items():
    rows=[]
    for line in raw.decode().replace('\\\n',' ').splitlines():
        match=re.match(r'^([\w.-]+)==([^\s]+)\s+(.*)',line)
        if match:rows.append((match[1],match[2],set(re.findall(r'--hash=sha256:([0-9a-f]{64})',match[3]))))
    requirements[kind]=rows
pairs={(name,version) for rows in requirements.values() for name,version,_ in rows}
def metadata(pair):
    name,version=pair
    if version.endswith('+cpu'):
        parser=Links();parser.feed(get('https://download.pytorch.org/whl/cpu/torch/').decode())
        files=[]
        for link in parser.links:
            url=urllib.parse.urljoin('https://download.pytorch.org/whl/cpu/torch/',link)
            parsed=urllib.parse.urlsplit(url);filename=urllib.parse.unquote(parsed.path.rsplit('/',1)[-1])
            if filename.startswith('torch-'+version+'-') and 'x86_64' in filename:
                files.append({'filename':filename,'url':url.split('#')[0],'digests':{'sha256':parsed.fragment.removeprefix('sha256=')},'size':None})
    else:files=json.loads(get(f'https://pypi.org/pypi/{name}/{version}/json'))['urls']
    return pair,files
with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:available=dict(pool.map(metadata,pairs))
profiles={}
for kind,rows in requirements.items():
    variants={}
    for minor in (10,11,12):
        platforms=[f'manylinux_2_{n}_x86_64' for n in range(35,4,-1)]+['manylinux2014_x86_64','manylinux2010_x86_64','manylinux1_x86_64','linux_x86_64']
        tags={tag:i for i,tag in enumerate(get_supported(version=f'3{minor}',platforms=platforms,impl='cp',abis=[f'cp3{minor}','abi3','none']))}
        selected=[]
        for name,version,hashes in rows:
            choices=[]
            for item in available[(name,version)]:
                if not item['filename'].endswith('.whl') or item['digests']['sha256'] not in hashes:continue
                wheel=parse_wheel_filename(item['filename'])
                rank=min((tags[t] for t in wheel[3] if t in tags),default=None)
                if rank is not None:choices.append((rank,item['filename'],item))
            if not choices:raise ValueError(f'No locked wheel: {kind} Python 3.{minor} {name}=={version}')
            item=min(choices,key=lambda v:(v[0],v[1]))[2]
            if item['size'] is None:
                with urllib.request.urlopen(urllib.request.Request(item['url'],method='HEAD'),timeout=60) as response:
                    length=response.headers.get('Content-Length')
                if not length:
                    with urllib.request.urlopen(urllib.request.Request(item['url'],headers={'Range':'bytes=0-0'}),timeout=60) as response:
                        length=response.headers['Content-Range'].rsplit('/',1)[1]
                item['size']=int(length)
            selected.append({'name':name,'version':version,'filename':item['filename'],'url':item['url'],'sha256':item['digests']['sha256'],'size':item['size']})
        variants[f'3.{minor}']={'download_bytes':sum(v['size'] for v in selected),'wheels':selected}
    profiles[kind]={'lock_sha256':hashlib.sha256(locks[kind]).hexdigest(),'python':variants}
out=ROOT/'runtime/python/downloads.json'
out.write_text(json.dumps({'version':1,'platform':'linux-x86_64-glibc>=2.35','profiles':profiles},indent=2,sort_keys=True)+'\n')
for kind,p in profiles.items():print(kind,{py:v['download_bytes'] for py,v in p['python'].items()})
