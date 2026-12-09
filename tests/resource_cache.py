"""Persistent subresource cache: reuse, revalidation, privacy, corruption and slow links."""
import pathlib
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

SCRIPTS = {
    '/app.js': ('public, max-age=3600', '"app1"', 'Cached script ran'),
    '/rv.js': ('no-cache', '"rv1"', 'Revalidated script ran'),
    '/p.js': ('private, max-age=3600', '"p1"', 'Private script ran'),
    '/slow.js': (None, None, 'Slow script ran'),
}
PAGES = {'/a': '/app.js', '/b': '/app.js', '/r1': '/rv.js', '/r2': '/rv.js',
         '/p1': '/p.js', '/p2': '/p.js', '/c1': '/app.js', '/c2': '/app.js', '/s': '/slow.js'}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path in PAGES:
            body = f'<h1 id=result>Original document</h1><script src="{PAGES[self.path]}"></script>'.encode()
            self.send_response(200)
            self.send_header('Content-Type', 'text/html; charset=utf-8')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path not in SCRIPTS:
            self.send_response(404)
            self.end_headers()
            return
        self.server.requests.append((self.path, self.headers.get('If-None-Match')))
        control, etag, text = SCRIPTS[self.path]
        body = f'document.getElementById("result").textContent="{text}";'.encode()
        if self.path == '/slow.js':
            # Slower than the old 20 s document deadline but never stalled.
            padding = b'/*' + b'x' * 60_000 + b'*/'
            body = padding * 10 + body
            self.send_response(200)
            self.send_header('Content-Type', 'application/javascript')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            step = len(body) // 25 + 1
            for i in range(0, len(body), step):
                self.wfile.write(body[i:i + step])
                self.wfile.flush()
                time.sleep(1)
            return
        if etag and self.headers.get('If-None-Match') == etag:
            self.send_response(304)
            self.send_header('Cache-Control', control)
            self.send_header('ETag', etag)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header('Content-Type', 'application/javascript')
        self.send_header('Cache-Control', control)
        self.send_header('ETag', etag)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'


def visit(s, path, expected):
    s.send(('\x0c' + base + path + '\r').encode())
    s.wait_loaded(base + path, 60)
    s.wait_for(expected, 60)


def fetches(path):
    return [r for r in server.requests if r[0] == path]


with tempfile.TemporaryDirectory(prefix='metis-rcache-') as data:
    config = pathlib.Path(data, 'config/metis/profiles/rc/config.toml')
    config.parent.mkdir(parents=True)
    config.write_text('[limits]\nresource_bytes = 2000000\n')
    s = Session(data)
    try:
        s.wait_for('Create profile')
        s.send(b'rc\r')
        s.wait_for('Welcome to Metis')
        visit(s, '/a', 'Cached script ran')
        visit(s, '/b', 'Cached script ran')
        assert len(fetches('/app.js')) == 1, server.requests
        visit(s, '/r1', 'Revalidated script ran')
        visit(s, '/r2', 'Revalidated script ran')
        rv = fetches('/rv.js')
        assert len(rv) == 2 and rv[0][1] is None and rv[1][1] == '"rv1"', rv
        visit(s, '/p1', 'Private script ran')
        visit(s, '/p2', 'Private script ran')
        assert len(fetches('/p.js')) == 2, server.requests
        files = list(pathlib.Path(data).rglob('resource-cache/*.rc'))
        assert files, 'cache was not written'
        assert not any(b'Private script' in f.read_bytes() for f in files)
        for f in files:
            f.write_bytes(f.read_bytes()[:-5])
        visit(s, '/c1', 'Cached script ran')
        assert len(fetches('/app.js')) == 2, server.requests
        visit(s, '/c2', 'Cached script ran')
        assert len(fetches('/app.js')) == 2, server.requests
        started = time.monotonic()
        visit(s, '/s', 'Slow script ran')
        assert time.monotonic() - started > 20, 'slow transfer finished too quickly to test'
    finally:
        s.close()
print('PASS: cache reuse, revalidation (304), private not stored, corrupt entries refetch, slow transfers outlive the old deadline')
