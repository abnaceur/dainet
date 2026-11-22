#!/usr/bin/env python3
"""Exercise actual HTTP range/restart behavior without downloading a VM image."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import importlib.util
from pathlib import Path
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('fetch_images', ROOT / 'scripts/fetch-test-images.py')
images = importlib.util.module_from_spec(spec)
spec.loader.exec_module(images)
data = bytes(range(256)) * 8192


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        start = int(self.headers['Range'].split('=')[1].split('-')[0])
        if start == len(data):
            self.send_response(416)
            self.end_headers()
            return
        if self.path == '/ignore':
            start = 0
            self.send_response(200)
        else:
            self.send_response(206)
            self.send_header('Content-Range', f'bytes {start+1 if self.path == "/wrong" else start}-{len(data)-1}/{len(data)}')
        self.send_header('Content-Length', str(len(data) - start))
        self.end_headers()
        try:
            self.wfile.write(data[start:])
        except (BrokenPipeError, ConnectionResetError):
            pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
thread = threading.Thread(target=server.serve_forever, daemon=True)
thread.start()
try:
    with tempfile.TemporaryDirectory(prefix='dainet-image-range-') as name:
        partial = Path(name) / 'image.partial'
        for path in ('/range', '/ignore'):
            partial.write_bytes(data[:51])
            images.download(f'http://127.0.0.1:{server.server_port}' + path, partial)
            assert partial.read_bytes() == data
            images.download(f'http://127.0.0.1:{server.server_port}/range', partial)
            assert partial.read_bytes() == data
        partial.write_bytes(data[:51])
        try:
            images.download(f'http://127.0.0.1:{server.server_port}/wrong', partial)
        except ValueError:
            pass
        else:
            raise AssertionError('Wrong range accepted')
        assert partial.read_bytes() == data[:51]
        assert not images.checksum(partial, '0' * 64)
    print('IMAGE_HTTP_RESUME_IGNORED_RANGE_COMPLETE_AND_WRONG_RANGE_REJECTION_PASS')
finally:
    server.shutdown()
    server.server_close()
    thread.join(timeout=5)
