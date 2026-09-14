#!/usr/bin/env python3
"""Record exact installed versions and official wheel hashes for supported Python ABIs."""
import argparse,hashlib,html.parser,json,re,urllib.request,urllib.parse
from pathlib import Path
root=Path(__file__).resolve().parent.parent
class Links(html.parser.HTMLParser):
    def __init__(self):super().__init__();self.links=[]
    def handle_starttag(self,tag,attrs):
        if tag=='a':self.links.extend(v for k,v in attrs if k=='href')
def get(url):
    with urllib.request.urlopen(url,timeout=60) as response:
        value=response.read(16*1024*1024+1)
        if len(value)>16*1024*1024:raise ValueError('metadata size limit')
        return value
parser=argparse.ArgumentParser();parser.add_argument('--versions',default='.build/ml-freeze.txt');parser.add_argument('--output',default='runtime/python/requirements.lock');args=parser.parse_args()
requirements=(root/args.versions).read_text().splitlines()
lines=['# Generated exact versions; hashes come from PyPI or the official PyTorch CPU index.','--extra-index-url https://download.pytorch.org/whl/cpu','--only-binary=:all:','']
if not any(line.startswith('torch==') and '+cpu' in line for line in requirements):lines.remove('--extra-index-url https://download.pytorch.org/whl/cpu')
for requirement in requirements:
    name,version=requirement.split('==');hashes=[]
    if name=='torch' and '+cpu' in version:
        links=Links();links.feed(get('https://download.pytorch.org/whl/cpu/torch/').decode())
        for url in links.links:
            decoded=urllib.parse.unquote(url)
            if f'torch-{version}-' in decoded and re.search(r'-cp31[012]-cp31[012]-.*x86_64.whl',decoded):
                digest=urllib.parse.urlparse(url).fragment.removeprefix('sha256=')
                if re.fullmatch('[0-9a-f]{64}',digest):hashes.append(digest)
    else:
        metadata=json.loads(get('https://pypi.org/pypi/'+urllib.parse.quote(name)+'/'+urllib.parse.quote(version)+'/json'))
        hashes=[file['digests']['sha256'] for file in metadata['urls'] if file['filename'].endswith('.whl') and ('none-any' in file['filename'] or 'manylinux' in file['filename'] and 'x86_64' in file['filename'])]
    if not hashes:raise ValueError('No supported official wheel: '+requirement)
    lines.append(requirement+' \\\n    '+' \\\n    '.join('--hash=sha256:'+h for h in sorted(set(hashes))))
(root/args.output).write_text('\n'.join(lines)+'\n')
print('Recorded',len(requirements),'packages')
