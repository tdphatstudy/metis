"""A page with nothing to read says why, in the terminal and in --dump."""
import os
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import BINARY, Session

WALL = '<title>Wait</title><script src="/cdn-cgi/challenge-platform/check.js"></script>'


def site(other_port):
    """Pages by path: status, headers, body."""
    refused = ('<title>App</title><script>const s = document.createElement("script");'
               f's.src = "http://127.0.0.1:{other_port}/app.js"; document.body.append(s);</script>')
    return {
        '/forbidden': (403, {}, ''),
        '/wall': (403, {}, WALL),
        '/mitigated': (403, {'cf-mitigated': 'challenge'}, '<p>Checking your browser before you go on</p>'),
        '/missing': (404, {}, ''),
        '/broken': (200, {}, '<title>Broken</title><script>start_the_app()</script>'),
        '/refused': (200, {}, refused),
        # Blank until a script over the 2 MB Standard budget has run.
        '/big': (200, {}, '<title>Big</title><p id=r></p><script src="/big.js"></script>'),
        # Neither file is over the budget; the stylesheet and the added script together are.
        '/styled': (200, {}, '<title>Styled</title><link rel=stylesheet href="/big.css"><p id=r></p><script>'
                    'const s=document.createElement("script");s.src="/late.js";document.body.append(s);</script>'),
        '/ordinary': (403, {}, '<h1>Forbidden</h1><p>Members only</p>'),
        # More files than Standard asks for; the last one writes the page.
        '/many': (200, {}, '<title>Many</title><p id=r></p>'
                  + ''.join(f'<script src="/part{n}.js"></script>' for n in range(40))),
    }


class Handler(BaseHTTPRequestHandler):
    pages = {}

    def do_GET(self):
        status, headers, body = self.pages.get(self.path, (200, {}, ''))
        data = body.encode()
        kind = 'text/javascript' if self.path.endswith('.js') else 'text/html'
        if self.path == '/big.js':
            data = (b'document.getElementById("r").textContent="big script ran";\n'
                    + (b'//' + b'x' * 78 + b'\n') * 30000)
        if self.path in ('/big.css', '/late.js'):
            data = b'/*' + b'x' * 1_200_000 + b'*/'
            if self.path == '/late.js':
                data += b'document.getElementById("r").textContent="late script ran"'
            else:
                kind = 'text/css'
        if self.path == '/app.js':
            data = b'document.body.textContent = "the app ran"'
        if self.path.startswith('/part'):
            data = b'document.getElementById("r").textContent="last part ran"' if self.path == '/part39.js' else b''
        self.send_response(status)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(data)))
        for name, value in headers.items():
            self.send_header(name, value)
        # A server that keeps its script to itself.
        if self.path == '/app.js':
            self.send_header('Cross-Origin-Resource-Policy', 'same-origin')
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_):
        pass


def dump(url, home, *options):
    environment = {**os.environ, 'XDG_DATA_HOME': home, 'XDG_CONFIG_HOME': home}
    return subprocess.run([BINARY, '--dump', *options, url], capture_output=True, text=True,
                          timeout=60, env=environment)


with tempfile.TemporaryDirectory(prefix='metis-why-') as data, \
        ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server, \
        ThreadingHTTPServer(('127.0.0.1', 0), Handler) as other:
    for each in (server, other):
        threading.Thread(target=each.serve_forever, daemon=True).start()
    Handler.pages = site(other.server_port)
    base = f'http://127.0.0.1:{server.server_port}'
    try:
        for path, expected in [
            ('/forbidden', 'the server refused the request (HTTP 403)'),
            ('/wall', 'only a regular browser passes (HTTP 403)'),
            ('/missing', 'no such page (HTTP 404)'),
            ('/broken', 'a script of the page failed'),
            ('/refused', "the site's scripts were refused"),
        ]:
            result = dump(base + path, data)
            assert result.returncode != 0 and expected in result.stderr, (path, result.stderr)
        # A refusal with something to read is shown, and is not called a check.
        result = dump(base + '/ordinary', data)
        assert result.returncode == 0 and 'Members only' in result.stdout, result
        assert 'regular browser' not in result.stderr
        # A name that does not resolve is said in words.
        result = dump('http://no-such-host.invalid/', data)
        assert 'could not be looked up' in result.stderr, result.stderr

        session = Session(data, extra_args=['--profile', 'why', base + '/wall'])
        try:
            session.wait_for('only a regular browser passes')
            session.send(b'\x0c' + (base + '/mitigated').encode() + b'\r')
            session.wait_for('Checking your browser before you go on')
            session.wait_for('Why: the site asks for a check')
            session.send(b'q')
            assert session.wait_exit() == 0
        finally:
            session.close()

        # A page that only fits the larger budget gets it without being asked, once; a budget
        # that was chosen is kept.
        for path, shown in [('/big', 'big script ran'), ('/styled', 'late script ran'), ('/many', 'last part ran')]:
            result = dump(base + path, data)
            assert result.returncode == 0 and shown in result.stdout, (path, result.stderr)
            result = dump(base + path, data, '--resource-mode', 'standard')
            assert shown not in result.stdout, (path, result.stdout)
        # The terminal does the same.
        for path, shown in [('/big', 'big script ran'), ('/styled', 'late script ran'), ('/many', 'last part ran')]:
            with tempfile.TemporaryDirectory(prefix='metis-why-') as fresh:
                session = Session(fresh, extra_args=['--profile', 'auto', base + path])
                try:
                    session.wait_for(shown, 40)
                    session.wait_for('· Expanded ›')
                    session.send(b'q')
                    assert session.wait_exit() == 0
                finally:
                    session.close()
    finally:
        server.shutdown()
        other.shutdown()
print('PASS: refusals, checks, missing pages, script failures and refused scripts each say why, '
      'and an over-budget page is reopened with the larger one')
