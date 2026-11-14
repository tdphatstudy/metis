"""Registry redirects must preserve same-origin auth and strip it before a CDN."""
import importlib.util
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from pathlib import Path
import threading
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
for server in [cdn,registry]:threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    base=f'http://127.0.0.1:{registry.server_port}'
    headers={'Authorization':'Bearer fixture-token','Cookie':'fixture=1','Proxy-Authorization':'fixture'}
    with linux.get(base+'/same',headers)as response:assert response.read()==b'manifest bytes'
    with linux.get(base+'/blob',headers)as response:assert response.read()==b'layer bytes'
    try:linux.RegistryRedirect().redirect_request(urllib.request.Request('https://registry.invalid/blob'),None,302,'redirect',{},'http://cdn.invalid/layer')
    except urllib.error.HTTPError:pass
    else:raise AssertionError('HTTPS downgrade accepted')
finally:
    for server in [cdn,registry]:server.shutdown();server.server_close()
print('PASS: same-origin registry auth, cross-origin credential stripping, HTTPS downgrade refusal')
