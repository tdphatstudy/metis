"""Real external-script execution must respect the entire document byte budget."""
import pathlib
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session


def script(padding, result):
    return b'/*' + padding + b'*/document.getElementById("result").textContent="' + result + b'";'


LARGE = script(b'x' * 1_210_000, b'Large script executed')
SECOND = script(b'x' * 900_000, b'OVERBUDGET SCRIPT RAN')
FOLLOWUP = script(b'x' * 900_000, b'Followup executed')
ENCODED = script(b'\xe9' * 700_000, b'Encoded script executed')


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        mime = 'text/html; charset=utf-8'
        body = b'<h1 id=result>Original document remains</h1>'
        if self.path in ['/large', '/aggregate', '/bad-integrity']:
            integrity = b' integrity="sha256-wrong"' if self.path == '/bad-integrity' else b''
            body += b'<script src="/large.js"' + integrity + b'></script>'
        if self.path in ['/encoded', '/encoded-aggregate']:
            body += b'<script src="/encoded.js"></script>'
        if self.path in ['/aggregate', '/encoded-aggregate', '/bad-integrity']:
            body += b'<script src="/second.js"></script>'
        if self.path in ['/too-big', '/unknown-length']:
            body += b'<script src="' + self.path.encode() + b'.js"></script>'
        if self.path == '/truncated':
            body += b'<script src="/partial.js"></script><script src="/followup.js"></script>'
        if self.path == '/style-first':
            body += b'<link rel="stylesheet" href="/huge.css"><script src="/large.js"></script>'
        if self.path == '/script-order':
            body += b'''<link rel="stylesheet" href="/huge.css">
                <script src="/first.js"></script><script src="/last.js"></script>'''
        if self.path == '/template-inert':
            body += b'''<template id="inert"><base href="/wrong-base/"><meta http-equiv="Content-Security-Policy" content="script-src 'none'; style-src 'none'"><style>h1{display:none}</style><link rel="stylesheet" href="/inert-template.css"><script src="/inert-template.js"></script><script>throw new Error('Inert template script ran');</script><p>Invisible template content</p></template><script src="/template-active.js"></script>'''
        if self.path == '/huge.css':
            mime = 'text/css'
            body = b'/*' + b'x' * 2_000_001 + b'*/'
        if self.path.endswith('.js'):
            mime = 'application/javascript; charset=windows-1252' if self.path == '/encoded.js' else 'application/javascript'
            body = {'/large.js': LARGE, '/second.js': SECOND, '/encoded.js': ENCODED,
                    '/partial.js': b'/*' + b'x' * 600_000, '/followup.js': FOLLOWUP}.get(
                self.path, b'/*' + b'x' * 2_000_001 + b'*/')
            if self.path == '/template-active.js':
                body = b"const template=document.getElementById('inert');if(!(template instanceof HTMLTemplateElement) || template.childNodes.length || template.content.ownerDocument.defaultView!==null)throw new Error('Template boundary');document.getElementById('result').textContent='Template boundaries verified';"
            if self.path == '/first.js':
                body = b'globalThis.resourceOrder="first";'
            if self.path == '/last.js':
                body = b'document.getElementById("result").textContent=resourceOrder+" then last";'
        self.send_response(200)
        self.send_header('Content-Type', mime)
        if self.path != '/unknown-length.js':
            self.send_header('Content-Length', str(len(body) + (100 if self.path == '/partial.js' else 0)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    for limit in [2_000_000, 1_000_000]:
        with tempfile.TemporaryDirectory(prefix='metis-resources-') as data:
            config = pathlib.Path(data, 'config/metis/profiles/resource/config.toml')
            config.parent.mkdir(parents=True)
            config.write_text(f'[limits]\nresource_bytes = {limit}\n')
            s = Session(data)
            try:
                s.wait_for('Create profile')
                s.send(b'resource\r')
                s.wait_for('Welcome to Metis')
                for path in ['/large', '/aggregate', '/encoded', '/encoded-aggregate', '/bad-integrity', '/too-big', '/unknown-length', '/truncated', '/style-first', '/script-order', '/template-inert']:
                    before = len(server.requests)
                    s.send(('\x0c' + base + path + '\r').encode())
                    s.wait_loaded(base + path)
                    expected = 'Original document remains'
                    if limit == 2_000_000 and path in ['/large', '/aggregate', '/style-first']:
                        expected = 'Large script executed'
                    if limit == 2_000_000 and path in ['/encoded', '/encoded-aggregate']:
                        expected = 'Encoded script executed'
                    if limit == 2_000_000 and path == '/truncated':
                        expected = 'Followup executed'
                    if path == '/script-order':
                        expected = 'first then last'
                    if path == '/template-inert':
                        expected = 'Template boundaries verified'
                    s.wait_for(expected)
                    assert 'OVERBUDGET SCRIPT RAN' not in s.screen_text()
                    if path == '/template-inert':
                        assert server.requests[before:] == ['/template-inert', '/template-active.js'], server.requests[before:]
                        assert 'Invisible template content' not in s.screen_text()
                        s.send(b'\x1b[19~'); s.wait_for('No document warnings')
                        s.send(b'\x1b'); s.wait_for(expected)

                    if path in ['/style-first', '/script-order']:
                        requests = server.requests[before:]
                        first_script = '/large.js' if path == '/style-first' else '/first.js'
                        assert requests[1] == first_script, requests
                        if path == '/script-order':
                            assert requests[2:] == ['/last.js', '/huge.css'], requests
                    if limit == 1_000_000 and path in ['/aggregate', '/encoded-aggregate', '/bad-integrity']:
                        assert '/second.js' not in server.requests[before:], server.requests[before:]
                    # F8 explains the actual resource rejection, rather than hiding
                    # byte/UTF-8/integrity errors behind an indistinguishable warning.
                    if path in ['/too-big', '/unknown-length', '/bad-integrity', '/script-order']:
                        s.send(b'\x1b[19~')
                        detail = 'Resource integrity mismatch' if path == '/bad-integrity' and limit == 2_000_000 else 'Resource exceeds byte limit'
                        s.wait_for(detail)
                        s.wait_for('Subresource unavailable (stylesheet)' if path == '/script-order' else 'Subresource unavailable (script)')
                        s.send(b'\x1b')
                        s.wait_for(expected)
                s.send(('\x0c' + base + '/large\r').encode())
                s.wait_loaded(base + '/large')
                s.wait_for('Large script executed' if limit == 2_000_000 else 'Original document remains')
                s.send(b'q')
                assert s.process.wait(timeout=5) == 0
            finally:
                s.close()
    print('PASS: 1.21 MB scripts, script fetch priority/execution order, aggregate/tightened budgets, charset expansion, failed SRI/partial reads, unknown-length bounds, diagnostics and recovery')
finally:
    server.shutdown()
    server.server_close()
