#!/usr/bin/python3 -I
"""Download/verify the fixed trained-model candidate as an ordinary Linux user."""
import argparse
import fcntl
import importlib.util
import json
import os
from pathlib import Path
import stat
import time
import urllib.request

spec = importlib.util.spec_from_file_location('dainet_catalog', Path(__file__).with_name('smollm.py'))
catalog = importlib.util.module_from_spec(spec)
spec.loader.exec_module(catalog)

class HTTPSOnly(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, msg, headers, url):
        if not url.startswith('https://'):
            raise ValueError('HTTPS required for model download')
        return super().redirect_request(request, fp, code, msg, headers, url)

def private_file(path):
    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    info = os.fstat(fd)
    if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid() or info.st_nlink != 1 or info.st_mode & 0o077:
        os.close(fd)
        raise ValueError('unsafe download file')
    return os.fdopen(fd, 'r+b')

def download(directory, name, expected, progress):
    path = directory / name
    if path.exists() or path.is_symlink():
        catalog.verify_file(path, expected)
        progress(expected[0])
        return
    opener = urllib.request.build_opener(HTTPSOnly)
    temporary = path.with_name(name + '.partial')
    with private_file(temporary) as output:
        offset = output.seek(0, os.SEEK_END)
        if offset > expected[0]:
            raise ValueError('oversized partial download; inspect and remove it before retrying')
        deadline = time.monotonic() + 900
        if offset < expected[0]:
            url = f'https://huggingface.co/{catalog.REPOSITORY}/resolve/{catalog.REVISION}/{name}'
            headers = {'Accept-Encoding': 'identity', 'User-Agent': 'DAInet-catalog/1'}
            if offset:
                headers['Range'] = f'bytes={offset}-'
            with opener.open(urllib.request.Request(url, headers=headers), timeout=30) as source:
                if source.status == 200:
                    output.seek(0); output.truncate(); offset = 0
                elif source.status != 206 or source.headers.get('Content-Range') != f'bytes {offset}-{expected[0]-1}/{expected[0]}':
                    raise ValueError('invalid download range')
                while offset < expected[0]:
                    if time.monotonic() >= deadline:
                        raise ValueError('download deadline; retry to resume')
                    block = source.read(min(1024 * 1024, expected[0] - offset))
                    if not block:
                        raise ValueError('download interrupted; retry to resume')
                    output.write(block); offset += len(block); progress(offset)
                if source.read(1):
                    raise ValueError('oversized download')
        output.flush(); os.fsync(output.fileno())
    catalog.verify_file(temporary, expected)
    # The directory is exclusive to this user, and a flock serializes tools.
    os.replace(temporary, path)

def import_spec(profile="cpu"):
    if profile not in ("cpu","cuda"):raise ValueError("unsupported model runtime profile")
    return {'version': 1, 'name': catalog.REPOSITORY, 'model_version': catalog.REVISION,
        'source': f'https://huggingface.co/{catalog.REPOSITORY}/tree/{catalog.REVISION}',
        'author': 'HuggingFaceTB', 'license': 'Apache-2.0', 'architecture': 'llama',
        'task': 'text-generation', 'quantization': 'bfloat16', 'runtime': catalog.RUNTIME if profile=='cpu' else 'smollm2-135m-instruct-cuda-v1',
        'runtime_version': '1', 'strategies': ['whole'], 'minimum_ram': catalog.MINIMUM_RAM,
        'minimum_vram': 0 if profile=='cpu' else 2*1024**3, 'tested_compatibility': 'bounded CPU float32 execution; 512-token context; GPU unsupported' if profile=='cpu' else 'bounded CUDA 12.8 float32/eager adapter; NVIDIA compute capability >=7.5; 512-token context; whole-device allocation required',
        'validation_suite': 'local-owner-smollm2-v1', 'chunk_size': 4 * 1024**2,
        'weight_format': 'safetensors', 'artifacts': [{'path': name} for name in catalog.ARTIFACTS]}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    parser.add_argument('--offline', action='store_true', help='Verify already downloaded pinned files without networking')
    args = parser.parse_args()
    if os.getuid() == 0:
        raise ValueError('Download as an ordinary user; model import is a separate node authorization')
    directory = args.directory.absolute()
    if '..' in directory.parts:
        raise ValueError('ambiguous directory')
    for ancestor in directory.parents:
        if ancestor.is_symlink():
            raise ValueError('download parent symlink')
    directory.mkdir(mode=0o700, parents=False, exist_ok=True)
    info = directory.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid() or info.st_mode & 0o077:
        raise ValueError('download directory must be owned by you with mode 0700')
    files = {**catalog.ARTIFACTS, **catalog.NOTICES}
    total = sum(value[0] for value in files.values())
    with private_file(directory / '.download.lock') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        disk = os.statvfs(directory)
        missing = sum(size for name, (size, _) in files.items() if not (directory / name).exists())
        if not args.offline and disk.f_bavail * disk.f_frsize < missing + 100 * 1024**2:
            raise ValueError('insufficient free disk for bounded download and reserve')
        completed = 0
        for name, expected in files.items():
            def progress(current):
                print(json.dumps({'phase': 'verify' if args.offline else 'download', 'file': name,
                    'completed_bytes': completed + current, 'total_bytes': total}), flush=True)
            if args.offline:
                catalog.verify_file(directory / name, expected); progress(expected[0])
            else:
                download(directory, name, expected, progress)
            completed += expected[0]
        # A derived manifest specification, not network admission or a key.
        with private_file(directory / 'import.json.partial') as out:
            out.seek(0); out.truncate(); out.write((json.dumps(import_spec(), indent=2) + '\n').encode()); out.flush(); os.fsync(out.fileno())
        os.replace(directory / 'import.json.partial', directory / 'import.json')
        print(json.dumps({'phase': 'complete', 'revision': catalog.REVISION,
            'directory': str(directory), 'verified_bytes': total, 'network_admitted': False}), flush=True)

if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError) as error:
        # Never print signed redirect URLs or server exception bodies.
        print(json.dumps({'phase': 'failed', 'error': str(error) if isinstance(error, ValueError) else type(error).__name__}), flush=True)
        raise SystemExit(1)
