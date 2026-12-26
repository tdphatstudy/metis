"""Classic scripts from another origin load as on the web, and stay at arm's length:
no cookies or Origin go with them, their servers may refuse, and their errors are muted."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

seen = []

# What each script of the other origin adds to the page, and the headers it is sent with.
SCRIPTS = {
    '/plain.js': ('plain', []),
    '/site.js': ('site', [('Cross-Origin-Resource-Policy', 'same-site')]),
    '/own.js': ('own', [('Cross-Origin-Resource-Policy', 'same-origin')]),
    '/moved.js': ('moved', []),
    '/data.js': ('data', []),
    '/boom.js': (None, []),
}


class Other(BaseHTTPRequestHandler):
    def do_GET(self):
        seen.append((self.path, self.headers.get('Cookie'), self.headers.get('Origin')))
        if self.path == '/redirect.js':
            self.send_response(302)
            self.send_header('Location', '/moved.js')
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        word, headers = SCRIPTS[self.path]
        body = "throw new Error('secret detail')" if word is None else f"seen.push('{word}')"
        kind = 'application/json' if self.path == '/data.js' else 'text/javascript'
        self.answer(body.encode(), kind, headers)

    def answer(self, body, kind, headers=()):
        self.send_response(200)
        self.send_header('Content-Type', kind)
        for name, value in headers:
            self.send_header(name, value)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


START = """<p id=r>waiting</p><script>
var seen=[],errors=[];
onerror=(message)=>{errors.push(message);return false};
function done(){document.getElementById('r').textContent='Ran['+seen.join(' ')+'] error['+errors.join(' ')+']'}
</script>"""


class Page(Other):
    def do_GET(self):
        port = other.server_port
        near, far = f'http://127.0.0.1:{port}', f'http://localhost:{port}'
        if self.path == '/written':
            names = ['plain', 'site', 'own', 'redirect', 'data', 'boom']
            body = START + ''.join(f'<script src="{near}/{name}.js"></script>' for name in names)
            body += '<script>done()</script>'
        elif self.path == '/added':
            names = ['plain', 'site', 'own', 'redirect', 'data', 'boom']
            body = START + f"""<script>(async()=>{{
              for(const name of {names}){{
                await new Promise(next=>{{const s=document.createElement('script');
                  s.onload=s.onerror=next;s.src='{near}/'+name+'.js';document.head.append(s)}});
              }}
              done()}})()</script>"""
        else:
            # Another site may not use what is offered to one site only.
            body = START + f'<script src="{far}/site.js"></script><script>done()</script>'
        self.answer(body.encode(), 'text/html', [('Set-Cookie', 'sid=private; Path=/')])


other = ThreadingHTTPServer(('127.0.0.1', 0), Other)
server = ThreadingHTTPServer(('127.0.0.1', 0), Page)
for each in (other, server):
    threading.Thread(target=each.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'


def visit(session, path, text):
    session.send(('\x0c' + base + path + '\r').encode())
    session.wait_loaded(base + path)
    session.wait_for(text, 30)


try:
    with tempfile.TemporaryDirectory(prefix='metis-foreign-') as data:
        session = Session(data)
        try:
            session.wait_for('Create profile'); session.send(b'foreign\r'); session.wait_for('Welcome to Metis')
            # The first answer sets the cookie that none of the script requests may carry.
            for path in ['/written', '/added']:
                visit(session, path, 'Ran[plain site moved] error[Script error.]')
            visit(session, '/far', 'Ran[] error[]')
            paths = {path for path, _, _ in seen}
            assert paths >= {'/plain.js', '/site.js', '/own.js', '/redirect.js', '/moved.js', '/boom.js'}, seen
            assert all(cookie is None and origin is None for _, cookie, origin in seen), seen
            assert 'secret detail' not in session.screen_text()
            session.send(b'q'); session.wait_exit()
        finally:
            session.close()
finally:
    server.shutdown()
    other.shutdown()
print('PASS: scripts of another origin run, without cookies, refusable and muted')
