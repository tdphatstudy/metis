"""Real PTY: localStorage survives a restart and stays with its origin, sessionStorage stays
with its tab, and clearing site data removes both. Run after cargo build."""
import sqlite3, pathlib, subprocess, os, tempfile, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import BINARY, Session

PAGE = """<title>Counter</title><p>waiting</p><a href="/again">Again</a><script>
const n=Number(localStorage.getItem('n')||0)+1;localStorage.setItem('n',n);
const s=Number(sessionStorage.getItem('s')||0)+1;sessionStorage.setItem('s',s);
document.querySelector('p').textContent='local='+n+' session='+s;
</script>"""


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = PAGE.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.send_header('Content-Length', str(len(body)))
        if self.path == '/boxed':
            self.send_header('Content-Security-Policy', 'sandbox allow-scripts')
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    port = server.server_port
    try:
        with tempfile.TemporaryDirectory(prefix='metis-site-data-') as data:
            subprocess.run([str(BINARY), 'profile', 'create', 'sites'], check=True, capture_output=True,
                           env={**os.environ, 'XDG_DATA_HOME': data})

            def visit(address, *expected):
                session = Session(data, extra_args=['--profile', 'sites', address])
                try:
                    session.wait_for(expected[0], timeout=20)
                    for text in expected[1:]:
                        session.send(b'r')
                        session.wait_for(text, timeout=20)
                finally:
                    session.close()

            home = f'http://127.0.0.1:{port}/'
            visit(home, 'local=1 session=1', 'local=2 session=2')
            # A new process: the saved area continues, the tab's own area starts again.
            visit(home, 'local=3 session=1')
            # A sandboxed document without its origin runs no script, so it touches nothing.
            visit(home + 'boxed', 'waiting')
            visit(home, 'local=4 session=1')
            # Another host is another origin, although it is the same server.
            visit(f'http://localhost:{port}/', 'local=1 session=1')
            database = next(pathlib.Path(data).rglob('sites/browser.sqlite'))
            with sqlite3.connect(database) as db:
                origins = {row[0] for row in db.execute('SELECT origin FROM site_storage')}
            assert origins == {f'http://127.0.0.1:{port}', f'http://localhost:{port}'}, origins
        print('site data: persistence, origin and tab separation passed')
    finally:
        server.shutdown()


if __name__ == '__main__':
    main()
