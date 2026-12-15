"""CSS @import: imported sheets apply (nested, conditional) and bad imports fail without breaking the page."""
import hashlib
import base64
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

PAGE = ('<link rel=stylesheet href="{css}"><p class=hidden>HIDDEN_ONE</p><p class=deep>DEEP_ONE</p>'
        '<p class=print>PRINT_ONE</p><p class=bad>BAD_ONE</p><p>VISIBLE_ONE</p>')
SHEETS = {
    '/integrity.css': ('text/css', '@import "/a.css";'),
    '/cycle.css': ('text/css', '@import "/other.css";.hidden{display:none}'),
    '/other.css': ('text/css', '@import "/cycle.css";.deep{display:none}'),
    '/main.css': ('text/css', '@charset "utf-8";\n@import url("/a.css");\n@import "/c.css" print;\n'),
    '/a.css': ('text/css', '@import url(/b.css);\n.hidden{display:none}'),
    '/b.css': ('text/css', '.deep{display:none}'),
    '/c.css': ('text/css', '.print{display:none}'),
    '/fail.css': ('text/css', '@import url(/missing.css);@import url(/plain.css);'
                              '@import url(http://localhost:{port}/cross.css);'),
    '/plain.css': ('text/plain', '.bad{display:none}'),
    '/cross.css': ('text/css', '.bad{display:none}'),
}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.seen.append(self.path)
        if self.path in ('/integrity', '/mismatch'):
            raw = SHEETS['/integrity.css'][1].encode()
            digest = hashlib.sha256(raw if self.path == '/integrity' else b'wrong').digest()
            integrity = 'sha256-' + base64.b64encode(digest).decode()
            body = PAGE.format(css='/integrity.css').replace('<link ', f'<link integrity="{integrity}" ').encode()
            kind = 'text/html; charset=utf-8'
        elif self.path == '/cycle':
            body = PAGE.format(css='/cycle.css').encode()
            kind = 'text/html; charset=utf-8'
        elif self.path in ('/ok', '/fail'):
            body = PAGE.format(css=self.path.replace('/ok', '/main.css').replace('/fail', '/fail.css')).encode()
            kind = 'text/html; charset=utf-8'
        elif self.path in SHEETS:
            kind, text = SHEETS[self.path]
            body = text.replace('{port}', str(self.server.server_port)).encode()
        else:
            self.send_response(404)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.seen = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'

with tempfile.TemporaryDirectory(prefix='metis-import-') as data:
    s = Session(data)
    try:
        s.wait_for('Create profile')
        s.send(b'imp\r')
        s.wait_for('Welcome to Metis')
        s.send(('\x0c' + base + '/ok\r').encode())
        s.wait_loaded(base + '/ok', 60)
        s.wait_for('VISIBLE_ONE', 60)
        text = s.screen_text()
        assert 'HIDDEN_ONE' not in text, 'an @import was not applied'
        assert 'DEEP_ONE' not in text, 'a nested @import was not applied'
        assert 'PRINT_ONE' in text, 'a print-only @import leaked onto the screen'
        s.send(('\x0c' + base + '/fail\r').encode())
        s.wait_loaded(base + '/fail', 60)
        s.wait_for('VISIBLE_ONE', 60)
        text = s.screen_text()
        for name in ('HIDDEN_ONE', 'DEEP_ONE', 'PRINT_ONE', 'BAD_ONE'):
            assert name in text, f'{name} vanished: a failed @import must be ignored'
        assert '/cross.css' not in server.seen
        for path in ['/integrity', '/mismatch', '/cycle']:
            server.seen.clear()
            s.send(('\x0c' + base + path + '\r').encode())
            s.wait_loaded(base + path, 60)
            s.wait_for('VISIBLE_ONE')
            text = s.screen_text()
            if path == '/mismatch':
                assert 'HIDDEN_ONE' in text and '/a.css' not in server.seen
            else:
                assert 'HIDDEN_ONE' not in text and 'DEEP_ONE' not in text, (path, text)
            if path == '/cycle':
                assert server.seen.count('/other.css') == 1 and len(server.seen) <= 4
    finally:
        s.close()
print('PASS: nested and conditional @import apply; 404, wrong MIME and cross-origin imports are ignored')
