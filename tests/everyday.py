"""Real PTY: signing in to a protected site, choosing a form button, moving bookmarks, search
keywords, numbered tabs, clearing history and a private session. Run after cargo build."""
import base64, os, pathlib, sqlite3, subprocess, tempfile, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse
from startup import BINARY, Session

FORM = ('<title>Edit</title><form action="/saved" method="post"><input type="email" name="mail" aria-label="Mail">'
        '<button name="do" value="keep">Keep it</button>'
        '<button name="do" value="drop" formaction="/dropped">Drop it</button></form>'
        '<p id="seen">none</p><script>document.querySelector("form").addEventListener("submit",e=>{'
        'if(e.submitter.value==="keep"){e.preventDefault();document.getElementById("seen").textContent="Script saw "+e.submitter.value;}});</script>')
LOGIN = 'Basic ' + base64.b64encode('ann:s3cret:é'.encode()).decode()
seen = []


class Handler(BaseHTTPRequestHandler):
    def reply(self, body, status=200, **headers):
        data = body.encode()
        self.send_response(status)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.send_header('Content-Length', str(len(data)))
        for name, value in headers.items():
            self.send_header(name.replace('_', '-'), value)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urlparse(self.path)
        host = self.headers['Host']
        auth = self.headers.get('Authorization')
        seen.append((host, url.path, auth))
        if url.path == '/members':
            if auth == LOGIN:
                other = f'http://localhost:{self.server.server_port}/other.css'
                return self.reply('<title>Members</title><link rel=stylesheet href="/own.css">'
                                  f'<link rel=stylesheet href="{other}"><p>Welcome ann</p><a href="/leave">Leave</a>')
            return self.reply('<p>Denied</p>', 401, WWW_Authenticate='Basic realm="Staff area"')
        if url.path == '/leave':
            return self.reply('', 302, Location=f'http://localhost:{self.server.server_port}/elsewhere')
        if url.path == '/form':
            return self.reply(FORM)
        if url.path == '/search':
            return self.reply(f'<title>Found</title><p>Wiki has {parse_qs(url.query)["q"][0]}</p>')
        self.reply(f'<title>Page</title><p>At {url.path}</p><a href="/target">Target</a>'
                   '<script>localStorage.setItem("visited","yes")</script>')

    def do_POST(self):
        fields = parse_qs(self.rfile.read(int(self.headers['Content-Length'])).decode())
        self.reply(f'<title>Done</title><p>{self.path} got {fields["do"][0]} from {fields["mail"][0]}</p>')

    def log_message(self, *_):
        pass


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    port = server.server_port
    base = f'http://127.0.0.1:{port}'
    try:
        with tempfile.TemporaryDirectory(prefix='metis-everyday-') as data:
            os.environ['TMPDIR'] = str(pathlib.Path(data, 'tmp'))
            pathlib.Path(data, 'tmp').mkdir()
            config = pathlib.Path(data, 'config/metis/profiles/day/config.toml')
            config.parent.mkdir(parents=True)
            config.write_text(f'[search_keywords]\nw = "{base}/search?q={{query}}"\n')
            subprocess.run([str(BINARY), 'profile', 'create', 'day'], check=True, capture_output=True,
                           env={**os.environ, 'XDG_DATA_HOME': data})
            profile = pathlib.Path(data, 'metis/day')
            session = Session(data, extra_args=['--profile', 'day', base + '/members'])

            def visit(address, text):
                session.send(('\x0c' + address + '\r').encode())
                session.wait_for(text)

            try:
                # A wrong password is refused and forgotten, the right one opens the page.
                session.wait_for('Sign in to ' + base)
                session.wait_for('The site says: "Staff area"')
                assert 'not encrypted' not in session.screen_text(), 'loopback needs no warning'
                session.send(b'ann\rwrong')
                session.wait_for('Password: *****')
                assert 'wrong' not in session.screen_text()
                session.send(b'\r')
                session.wait_for('did not accept')
                session.send('ann\rs3cret:é\r'.encode())
                session.wait_for('Welcome ann')
                # The login goes to its own origin only, also across a redirect.
                assert (f'127.0.0.1:{port}', '/own.css', LOGIN) in seen
                assert (f'localhost:{port}', '/other.css', None) in seen
                session.send(b'\r')
                session.wait_for('At /elsewhere')
                assert (f'localhost:{port}', '/elsewhere', None) in seen
                # Declining leaves the server's own page.
                visit(f'http://localhost:{port}/members', 'Sign in to')
                session.send(b'\x1b')
                session.wait_for('Denied')

                # A bad value is named, each button submits as itself and the page sees which.
                visit(base + '/form', 'Edit')
                session.send(b'f\rnobody\r\x1b[B\r')
                session.wait_for('Not submitted: Mail needs an email address')
                session.send(b'\x1b[A\r' + b'\x7f' * 6 + b'a@b.example\r\x1b[B')
                session.wait_for('> [ Keep it ]')
                session.send(b'\r')
                session.wait_for('Script saw keep')
                session.send(b'f\x1b[B\x1b[B')
                session.wait_for('> [ Drop it ]')
                session.send(b'\r')
                session.wait_for('/dropped got drop from a@b.example')

                visit('w rust book', 'Wiki has rust book')

                # Bookmarks go out to a file and come back from one.
                visit(base + '/kept', 'At /kept')
                session.send(b'b')
                session.wait_for('Bookmark saved')
                session.send(b'c')
                assert session.clipboard() == base + '/target'
                session.send(b'W')
                session.wait_for('1 bookmark saved in')
                exported = profile / 'downloads/bookmarks.html'
                assert f'HREF="{base}/kept"' in exported.read_text()
                incoming = pathlib.Path(data, 'in.html')
                incoming.write_text('<!DOCTYPE NETSCAPE-Bookmark-file-1><DL><p><DT><H3>Folder</H3><DL><p>'
                                    f'<DT><A HREF="{base}/new">Imported &amp; named</A><DT><A HREF="{base}/kept">Again</A>'
                                    '<DT><A HREF="javascript:alert(1)">Script</A></DL></DL>')
                session.send(f'BI{incoming}\r'.encode())
                session.wait_for('1 bookmark added')
                session.wait_for('Imported & named')
                assert 'Script' not in session.screen_text()
                session.send(f'I{data}/missing.html\r'.encode())
                session.wait_for('Bookmarks were not imported')

                # Alt+number goes to a tab.
                session.send(b'\x14')
                session.wait_for('> 2: ')
                session.send(b'\x1b1')
                session.wait_for('> 1: ')
                session.send(b'\x1b9')
                session.wait_for('> 2: ')
                session.send(b'\x1b7')
                session.wait_for('No tab with that number')

                # History goes, bookmarks stay.
                session.send(b'\x1b1s')
                session.wait_for('Clear browsing history')
                session.send(b'\x1b[B' * 9 + b'\r')
                session.wait_for('Clear the whole history?')
                session.send(b'\r')
                session.wait_for('History cleared')
                with sqlite3.connect(profile / 'browser.sqlite') as db:
                    count = lambda table: db.execute(f'SELECT COUNT(*) FROM {table}').fetchone()[0]
                    assert (count('history'), count('bookmarks')) == (0, 2)
                    assert 's3cret' not in '\n'.join(db.iterdump())
                session.send(b'\x03')
                assert session.wait_exit() == 0
            finally:
                session.close()

            # A private session leaves nothing, however it ends.
            for start, end in (([], 'key'), (['--private'], 'signal')):
                session = Session(data, extra_args=start)
                try:
                    if not start:
                        session.wait_for('p private')
                        session.send(b'p')
                    session.wait_for('Welcome to Metis')
                    session.wait_for('Private')
                    session.send((base + '/secret\r').encode())
                    session.wait_for('At /secret')
                    assert list(pathlib.Path(data, 'tmp').glob('metis-private-*'))
                    if end == 'key':
                        session.send(b'\x03')
                    else:
                        session.process.terminate()
                    session.process.wait(10)
                finally:
                    session.close()
                assert not list(pathlib.Path(data, 'tmp').iterdir()), end
            for file in pathlib.Path(data).rglob('*'):
                assert not file.is_file() or b'/secret' not in file.read_bytes(), file
            names = subprocess.run([str(BINARY), 'profile', 'list'], check=True, capture_output=True, text=True,
                                   env={**os.environ, 'XDG_DATA_HOME': data}).stdout.split()
            assert names == ['day'], names
        print('PASS: Basic sign-in per origin, form buttons and checks, bookmark files, keywords, tab numbers, history, private session')
    finally:
        server.shutdown()


if __name__ == '__main__':
    main()
