"""document.cookie through the real TUI: a double-submit login, HttpOnly secrecy, persistence."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

seen = []


class Handler(BaseHTTPRequestHandler):
    def answer(self):
        self.rfile.read(int(self.headers.get('Content-Length') or 0))
        sent = self.headers.get('Cookie') or ''
        seen.append((self.path, sent, self.headers.get('X-CSRF') or ''))
        cookies, kind = [], 'text/html'
        if self.path == '/login':
            cookies = ['sid=secret; HttpOnly; Path=/; Max-Age=9999', 'csrf=token7; Path=/', 'scoped=no; Path=/elsewhere']
            body = """<h1>Login</h1><p id=r>waiting</p><script>
              const first=document.cookie;
              document.cookie='theme=dark; Path=/; Max-Age=9999';
              document.cookie='sid=forged; Path=/';
              document.cookie='planted=1; HttpOnly; Path=/';
              const token=/csrf=([^;]+)/.exec(document.cookie)[1];
              fetch('/session',{method:'POST',headers:{'X-CSRF':token},body:'x'}).then(r=>r.text()).then(text=>setTimeout(()=>{
                document.getElementById('r').textContent='First['+first+'] server['+text+'] now['+document.cookie.split('; ').sort().join(' ')+']';
              },0));</script>"""
        elif self.path == '/session':
            good = 'sid=secret' in sent and 'csrf=token7' in sent and 'theme=dark' in sent and self.headers.get('X-CSRF') == 'token7'
            cookies, kind = ['user=ann; Path=/', 'csrf=; Path=/; Max-Age=0'], 'text/plain'
            body = 'accepted' if good and 'forged' not in sent and 'planted' not in sent else 'refused ' + sent
        else:
            body = "<h1>Later</h1><p id=r>x</p><script>document.getElementById('r').textContent='Sees['+document.cookie.split('; ').sort().join(' ')+']'</script>"
        body = body.encode()
        self.send_response(200)
        self.send_header('Content-Type', kind)
        for cookie in cookies:
            self.send_header('Set-Cookie', cookie)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    do_GET = do_POST = answer

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
site = f'http://127.0.0.1:{server.server_port}'


def visit(session, address, text):
    session.send(('\x0c' + address + '\r').encode())
    session.wait_loaded(address)
    session.wait_for(text)


try:
    with tempfile.TemporaryDirectory(prefix='metis-page-cookies-') as data:
        session = Session(data)
        try:
            session.wait_for('Create profile'); session.send(b'cookies\r'); session.wait_for('Welcome to Metis')
            visit(session, site + '/login', 'First[csrf=token7] server[accepted]')
            session.wait_for('now[theme=dark user=ann]')
            visit(session, site + '/later', 'Sees[theme=dark user=ann]')
            assert 'sid=secret' in seen[-1][1], seen[-1]
            # Another host is another cookie jar.
            visit(session, site.replace('127.0.0.1', 'localhost') + '/later', 'Sees[]')
            session.send(b'q'); session.wait_exit()
        finally:
            session.close()
        session = Session(data, extra_args=['--profile', 'cookies', site + '/later'])
        try:
            # Only the cookie with a lifetime survives a restart.
            session.wait_for('Sees[theme=dark]', timeout=20)
            assert 'sid=secret' in seen[-1][1] and 'user=' not in seen[-1][1], seen[-1]
            session.send(b'q'); session.wait_exit()
        finally:
            session.close()
finally:
    server.shutdown()
print('PASS: script cookies, HttpOnly secrecy, host separation and persistence')
