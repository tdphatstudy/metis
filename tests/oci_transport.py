"""Registry redirects must preserve same-origin auth and strip it before a CDN."""
import importlib.util
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from pathlib import Path
import threading
import hashlib
import io
import tempfile
from unittest import mock
import urllib.request
import urllib.error

spec=importlib.util.spec_from_file_location('linux_validation',Path(__file__).resolve().parents[1]/'scripts/linux_validation.py')
linux=importlib.util.module_from_spec(spec);spec.loader.exec_module(linux)
class CDN(BaseHTTPRequestHandler):
    def do_GET(self):
        clean=not any(self.headers.get(name)for name in ['Authorization','Proxy-Authorization','Cookie'])
        self.send_response(200 if clean else 400);self.end_headers();self.wfile.write(b'layer bytes')
    def log_message(self,*_):pass
class Registry(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path in ('/retry', '/unavailable', '/forbidden'):
            count = self.server.attempts.get(self.path, 0) + 1
            self.server.attempts[self.path] = count
            if self.path == '/forbidden' or self.path == '/unavailable' or count < 3:
                self.send_response({'/forbidden': 403, '/unavailable': 503, '/retry': 429}[self.path])
                if self.path == '/retry':
                    self.send_header('Retry-After', '1')
                self.end_headers()
                return
        if self.path=='/blob':
            self.send_response(302);self.send_header('Location',f'http://127.0.0.1:{cdn.server_port}/layer');self.end_headers()
        elif self.path=='/same':
            self.send_response(302);self.send_header('Location','/auth');self.end_headers()
        else:
            self.send_response(200 if self.headers.get('Authorization')=='Bearer fixture-token'else 401)
            self.end_headers();self.wfile.write(b'manifest bytes')
    def log_message(self,*_):pass
cdn=ThreadingHTTPServer(('127.0.0.1',0),CDN)
registry=ThreadingHTTPServer(('127.0.0.1',0),Registry)
registry.attempts = {}
for server in [cdn,registry]:threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    base=f'http://127.0.0.1:{registry.server_port}'
    headers={'Authorization':'Bearer fixture-token','Cookie':'fixture=1','Proxy-Authorization':'fixture'}
    with linux.get(base+'/same',headers)as response:assert response.read()==b'manifest bytes'
    with linux.get(base+'/blob',headers)as response:assert response.read()==b'layer bytes'
    with mock.patch.object(linux.time, 'sleep') as sleep:
        with linux.get(base + '/retry',headers) as response:
            assert response.read() == b'manifest bytes'
        assert sleep.call_args_list == [mock.call(1), mock.call(1)]
        sleep.reset_mock()
        for path, status, attempts in [('/forbidden', 403, 1), ('/unavailable', 503, 5)]:
            try:
                linux.get(base + path, headers)
            except urllib.error.HTTPError as error:
                assert error.code == status
                error.close()
            else:
                raise AssertionError('Expected a registry failure')
            assert registry.attempts[path] == attempts
        assert sleep.call_args_list == [mock.call(n) for n in (2,4,8,16)]
    try:linux.RegistryRedirect().redirect_request(urllib.request.Request('https://registry.invalid/blob'),None,302,'redirect',{},'http://cdn.invalid/layer')
    except urllib.error.HTTPError:pass
    else:raise AssertionError('HTTPS downgrade accepted')
finally:
    for server in [cdn,registry]:server.shutdown();server.server_close()
print('PASS: same-origin registry auth, cross-origin credential stripping, HTTPS downgrade refusal')

for image in linux.IMAGES:
    linux.pin(image)

with tempfile.TemporaryDirectory() as temp, mock.patch.object(linux, 'CACHE', Path(temp)):
    data = b'pinned layer'
    digest = hashlib.sha256(data).hexdigest()
    pinned = {'layers':['sha256:' + digest]}
    with mock.patch.object(linux, 'registry_headers', return_value={}), \
         mock.patch.object(linux, 'get', return_value=io.BytesIO(data)) as download:
        archive, = linux.layer_files('fedora', pinned)
        assert download.call_count == 1 and archive.read_bytes() == data
    with mock.patch.object(linux, 'get', side_effect=AssertionError('Unexpected network request')):
        assert list(linux.layer_files('fedora', pinned)) == [archive]
        archive.write_bytes(b'damaged')
        try:
            list(linux.layer_files('fedora', pinned))
        except ValueError as error:
            assert 'digest mismatch' in str(error)
        else:
            raise AssertionError('Corrupt cached layer accepted')
    archive.unlink()
    with mock.patch.object(linux, 'registry_headers', return_value={}), \
         mock.patch.object(linux, 'get', return_value=io.BytesIO(b'wrong bytes')):
        try:
            list(linux.layer_files('fedora', pinned))
        except ValueError as error:
            assert 'digest mismatch' in str(error)
        else:
            raise AssertionError('Corrupt downloaded layer accepted')
        assert not archive.exists()
print('PASS: bounded registry retries, Retry-After, pinned offline restore and digest checks')
