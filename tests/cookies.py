"""Cookie quotas, failed saves and clearing through the real TUI."""
import pathlib
import sqlite3
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session


started = threading.Event()
release = threading.Event()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path
        cookies = []
        if path == '/pending':
            started.set()
            assert release.wait(15)
            cookies = ['login=1; Max-Age=9999; Path=/', 'session=1; Path=/']
        elif path.startswith('/large'):
            cookies = [f'l{path[6:]}_{i}={"x" * 3900}; Max-Age=9999; Path=/large' for i in range(60)]
        elif path.startswith('/many'):
            cookies = [f'm{path[5:]}_{i}=1; Max-Age=9999; Path=/many' for i in range(90)]
        elif path == '/login':
            cookies = ['login=1; Max-Age=9999; Path=/', 'session=1; Path=/']
        elif path == '/unsaved':
            # Only a changed cookie needs saving, so this page must change one.
            cookies = ['unsaved=1; Max-Age=9999; Path=/unsaved']
        sent = self.headers.get('Cookie') or ''
        state = ' '.join(name for name in ('login', 'session') if name + '=1' in sent) or 'none'
        body = f'<title>t</title><h1>page {path} cookies: {state}.</h1>'.encode()
        if path == '/begin':
            body += b"""<p id=r>Waiting</p><script>fetch('/pending').then(() => {
                document.getElementById('r').textContent='Late response delivered';
            });</script>"""
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        for cookie in cookies:
            self.send_header('Set-Cookie', cookie)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
hostile = f'http://127.0.0.1:{server.server_port}'
other = f'http://localhost:{server.server_port}'


def visit(session, address, text):
    session.send(('\x0c' + address + '\r').encode())
    session.wait_loaded(address)
    session.wait_for(text)


try:
    with tempfile.TemporaryDirectory(prefix='metis-cookies-') as data:
        database = pathlib.Path(data, 'metis/cookies/browser.sqlite')
        session = Session(data)
        try:
            session.wait_for('Create profile'); session.send(b'cookies\r'); session.wait_for('Welcome to Metis')
            # Over 1.3 MB of persistent cookies used to fail every later navigation.
            for index in range(6):
                visit(session, f'{hostile}/large{index}', f'page /large{index}')
            for index in range(6):
                visit(session, f'{hostile}/many{index}', f'page /many{index}')
            visit(session, other + '/login', 'page /login')
            visit(session, other + '/check', 'cookies: login session.')
            with sqlite3.connect(database) as db:
                assert db.execute('SELECT LENGTH(data) FROM cookie_store').fetchone()[0] <= 1_000_000
                db.execute("CREATE TRIGGER refuse BEFORE INSERT ON cookie_store BEGIN SELECT RAISE(ABORT,'refused'); END")
            visit(session, other + '/unsaved', 'page /unsaved')
            session.send(b'\x1b[19~'); session.wait_for('Cookies were not saved'); session.send(b'\x1b')
            with sqlite3.connect(database) as db:
                db.execute('DROP TRIGGER refuse')
            visit(session, other + '/again', 'cookies: login session.')
            visit(session, other + '/begin', 'Waiting')
            assert started.wait(5), 'fetch did not start'
            session.send(b's'); session.wait_for('Clear all cookies')
            session.send(b'\x1b[B' * 8 + b'\r'); session.wait_for('Enter confirms')
            # Any other key withdraws the confirmation.
            session.send(b'\x1b[A\x1b[B'); session.wait_until(lambda: 'Enter confirms' not in session.screen_text(), label='withdrawn')
            session.send(b'\r'); session.wait_for('Enter confirms')
            session.send(b'\r'); session.wait_for('Cookies and site data cleared')
            session.send(b'\x1b')
            release.set()
            session.wait_for('Late response delivered')
            visit(session, other + '/cleared', 'cookies: none.')
            session.send(b'\x03'); assert session.wait_exit() == 0
        finally:
            session.close()
        session = Session(data)
        try:
            session.wait_for('Profiles'); session.send(b'\r'); session.wait_for('Welcome to Metis')
            visit(session, other + '/reopened', 'cookies: none.')
        finally:
            session.close()
finally:
    release.set()
    server.shutdown()
    server.server_close()
print('PASS: cookie site quotas, oversized jars, failed-save warning, confirmed clearing and restart')
