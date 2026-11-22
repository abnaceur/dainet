"""Bounded pinned-wheel downloader shared by the fixed runtime installer/planner."""
import fcntl,hashlib,json,os,re,stat,time,urllib.parse,urllib.request
from pathlib import Path
MAX_CATALOG=512*1024
class HTTPSOnly(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,request,fp,code,msg,headers,url):
        target=urllib.parse.urlsplit(url)
        if target.scheme!='https' or target.username or target.password or not (target.hostname=='files.pythonhosted.org' or (target.hostname or '').endswith('.pytorch.org')):
            raise ValueError('runtime download redirect rejected')
        return super().redirect_request(request,fp,code,msg,headers,url)
def private(file):
    info=os.fstat(file.fileno())
    if not stat.S_ISREG(info.st_mode) or info.st_uid!=os.getuid() or info.st_mode & 0o077 or info.st_nlink!=1:raise ValueError('unsafe runtime download file')
def source_file(path,maximum):
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    with os.fdopen(fd,'rb') as source:
        info=os.fstat(source.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size>maximum:raise ValueError('invalid runtime catalog file')
        value=source.read(maximum+1)
    if len(value)>maximum:raise ValueError('runtime catalog size')
    return value
def selected(catalog_path,lock_path,profile,python):
    if profile not in ('cpu','cuda') or python not in ('3.10','3.11','3.12'):raise ValueError('unsupported runtime profile/Python')
    raw=source_file(catalog_path,MAX_CATALOG);catalog=json.loads(raw)
    lock=source_file(lock_path,1024*1024)
    if catalog['version']!=1 or catalog['platform']!='linux-x86_64-glibc>=2.35':raise ValueError('unsupported runtime download catalog')
    item=catalog['profiles'][profile]
    if item['lock_sha256']!=hashlib.sha256(lock).hexdigest():raise ValueError('runtime download catalog differs from lock')
    plan=item['python'][python];wheels=plan['wheels'];names=set();total=0
    if not 1<=len(wheels)<=128:raise ValueError('runtime wheel count')
    allowed={}
    for line in lock.decode().replace('\\\n',' ').splitlines():
        match=re.match(r'^([\w.-]+)==([^\s]+)\s+(.*)',line)
        if match:allowed[(match[1],match[2])]=set(re.findall(r'--hash=sha256:([0-9a-f]{64})',match[3]))
    requirements=set()
    for wheel in wheels:
        if set(wheel)!={'name','version','filename','url','sha256','size'}:raise ValueError('runtime artifact fields')
        if not re.fullmatch(r'[A-Za-z0-9_.+%-]+\.whl',wheel['filename']) or wheel['filename'] in names:raise ValueError('runtime wheel name')
        names.add(wheel['filename']);requirement=(wheel['name'],wheel['version'])
        if requirement in requirements or wheel['sha256'] not in allowed.get(requirement,set()):raise ValueError('runtime wheel lock/hash mismatch')
        requirements.add(requirement)
        if type(wheel['size']) is not int or not 1<=wheel['size']<=2*1024**3:raise ValueError('runtime wheel size')
        url=urllib.parse.urlsplit(wheel['url'])
        if url.scheme!='https' or url.hostname not in ('files.pythonhosted.org','download.pytorch.org','download-r2.pytorch.org') or url.username or url.password or url.fragment or urllib.parse.unquote(url.path.rsplit('/',1)[-1])!=wheel['filename']:raise ValueError('runtime artifact URL')
        total+=wheel['size']
    if requirements!=set(allowed) or total!=plan['download_bytes'] or total>10*1024**3:raise ValueError('runtime download total/requirements')
    return dict(plan,lock_sha256=item['lock_sha256'],catalog_sha256=hashlib.sha256(raw).hexdigest())
def verify(path,wheel):
    fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    with os.fdopen(fd,'rb') as source:
        private(source)
        if os.fstat(source.fileno()).st_size!=wheel['size']:raise ValueError('runtime artifact size')
        digest=hashlib.sha256()
        for block in iter(lambda:source.read(1024*1024),b''):digest.update(block)
    if digest.hexdigest()!=wheel['sha256']:raise ValueError('runtime artifact hash')
def download(plan,directory,progress):
    directory=Path(directory)
    if directory.is_symlink():raise ValueError('runtime cache symlink')
    directory.mkdir(mode=0o700,parents=False,exist_ok=True)
    info=directory.stat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid!=os.getuid() or info.st_mode & 0o077:raise ValueError('runtime cache permissions')
    fd=os.open(directory/'.lock',os.O_RDWR|os.O_CREAT|os.O_NOFOLLOW|os.O_NONBLOCK,0o600)
    with os.fdopen(fd,'r+b') as lock:
        private(lock);fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        completed=0;opener=urllib.request.build_opener(HTTPSOnly())
        for wheel in plan['wheels']:
            path=directory/wheel['filename'];partial=path.with_name(path.name+'.partial')
            if path.exists() or path.is_symlink():
                verify(path,wheel);completed+=wheel['size'];progress(completed,plan['download_bytes'],wheel['filename']);continue
            fd=os.open(partial,os.O_RDWR|os.O_CREAT|os.O_NOFOLLOW|os.O_NONBLOCK,0o600)
            with os.fdopen(fd,'r+b') as output:
                private(output);offset=os.fstat(output.fileno()).st_size
                if offset>wheel['size']:raise ValueError('oversized runtime partial')
                if offset<wheel['size']:
                    headers={'Range':f'bytes={offset}-'} if offset else {}
                    with opener.open(urllib.request.Request(wheel['url'],headers=headers),timeout=60) as response:
                        if response.status==206:
                            if response.headers.get('Content-Range')!=f'bytes {offset}-{wheel["size"]-1}/{wheel["size"]}':raise ValueError('runtime resume range mismatch')
                        elif response.status==200:
                            offset=0;output.seek(0);output.truncate()
                        else:raise ValueError('runtime HTTP status')
                        length=response.headers.get('Content-Length')
                        if length is not None and int(length)!=wheel['size']-offset:raise ValueError('runtime HTTP length mismatch')
                        output.seek(offset);last=0.0
                        while offset<wheel['size']:
                            block=response.read(min(1024*1024,wheel['size']-offset))
                            if not block:raise ValueError('runtime download interrupted; retry to resume')
                            output.write(block);offset+=len(block)
                            if time.monotonic()-last>=0.5:progress(completed+offset,plan['download_bytes'],wheel['filename']);last=time.monotonic()
                        if response.read(1):raise ValueError('oversized runtime response')
                output.flush();os.fsync(output.fileno())
            try:verify(partial,wheel)
            except ValueError:
                # Generated cache only: a corrupt complete partial cannot resume.
                partial.unlink();raise
            os.link(partial,path);partial.unlink()
            parent=os.open(directory,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW)
            try:os.fsync(parent)
            finally:os.close(parent)
            completed+=wheel['size'];progress(completed,plan['download_bytes'],wheel['filename'])
