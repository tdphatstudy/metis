"""Real PTY: a renderer that dies, a blocked host in the cache, a per-site budget behind a
redirect, the selected link after skipping menus, and an interrupted dump. Run after cargo build."""
import os, pathlib, signal, subprocess, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import BINARY, Session

MENU = ''.join(f'<li><a href="/m{i}">Menu {i}</a></li>' for i in range(60))
stall = threading.Event()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        port = self.server.server_port
        kind, body, status, extra = 'text/html', '', 200, {}
        if self.path == '/loop':
            body = '<title>Loop</title><p>Plain text stays</p><script>while(true){}</script>'
        elif self.path == '/app.js':
            kind, body = 'text/javascript', "document.querySelector('p').textContent='SCRIPT RAN'"
            extra = {'Cache-Control': 'max-age=600', 'Access-Control-Allow-Origin': '*'}
        elif self.path == '/cached':
            body = (f'<title>Cached</title><p>Script did not run</p>'
                    f'<script crossorigin src="http://localhost:{port}/app.js"></script>')
        elif self.path == '/big' and self.headers['Host'].startswith('localhost'):
            status, extra = 302, {'Location': f'http://127.0.0.1:{port}/big'}
        elif self.path == '/big':
            body = f'<title>Big</title><p>Big page arrived</p><!--{"x" * 3_000_000}-->'
        elif self.path == '/menus':
            body = f'<title>Menus</title><nav><ul>{MENU}</ul></nav><main><h1>Story</h1><a href="/in">Inside</a></main>'
        elif self.path == '/stall':
            stall.wait(20)
        self.send_response(status)
        self.send_header('Content-Type', kind + '; charset=utf-8')
        for name, value in extra.items():
            self.send_header(name, value)
        self.end_headers()
        try:
            self.wfile.write(body.encode())
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, *_):
        pass


def busy_renderers(root):
    """Renderer processes below `root` that have used CPU time."""
    parents, found = {}, []
    for entry in pathlib.Path('/proc').iterdir():
        if entry.name.isdigit():
            try:
                stat = (entry / 'stat').read_text().rpartition(') ')[2].split()
                parents[int(entry.name)] = (int(stat[1]), int(stat[11]))
            except (OSError, IndexError):
                pass
    for pid, (parent, ticks) in parents.items():
        while parent in parents and parent != root:
            parent = parents[parent][0]
        if parent == root and ticks >= 20:
            found.append(pid)
    return found


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    try:
        with tempfile.TemporaryDirectory(prefix='metis-faults-') as data:
            config = pathlib.Path(data, 'config/metis/profiles/faults/config.toml')
            config.parent.mkdir(parents=True)
            config.write_text('expanded_sites = ["127.0.0.1"]\n')
            policy = pathlib.Path(data, 'policy.toml')
            policy.write_text('')
            os.environ['METIS_POLICY'] = str(policy)
            subprocess.run([str(BINARY), 'profile', 'create', 'faults'], check=True, capture_output=True,
                           env={**os.environ, 'XDG_DATA_HOME': data})

            def visit(path, text, during=None):
                session = Session(data, extra_args=['--profile', 'faults', path])
                try:
                    if during:
                        during(session)
                    session.wait_for(text, 30)
                    return session.screen_text()
                finally:
                    session.process.kill()
                    session.process.wait()
                    os.close(session.master)

            # The text of a page survives the death of the renderer that ran its scripts.
            def kill_renderer(session):
                def killed():
                    victims = busy_renderers(session.process.pid)
                    for pid in victims:
                        os.kill(pid, signal.SIGKILL)
                    return bool(victims)
                session.wait_until(killed, 15, 'a renderer running the script')
            visit(base + '/loop', 'Plain text stays', kill_renderer)

            # A stored script stops working once its host is forbidden.
            visit(base + '/cached', 'SCRIPT RAN')
            policy.write_text('blocked_hosts = ["localhost"]\n')
            visit(base + '/cached', 'Script did not run')
            policy.write_text('')

            # The budget belongs to the address that answers, not to the one typed.
            visit(f'http://localhost:{server.server_port}/big', 'Big page arrived')

            # Past the menus, the selected link is one the reader can see.
            shown = visit(base + '/menus', 'Skipped to the main content')
            assert '/in ' in shown and 'Story' in shown, shown

            # An interrupted dump leaves nothing behind.
            scratch = pathlib.Path(data, 'tmp')
            scratch.mkdir()
            dump = subprocess.Popen([str(BINARY), '--dump', base + '/stall'], stdout=subprocess.DEVNULL,
                                    env={**os.environ, 'TMPDIR': str(scratch)})
            end = time.monotonic() + 10
            while not list(scratch.glob('*/browser.sqlite')) and time.monotonic() < end:
                time.sleep(0.02)
            dump.send_signal(signal.SIGINT)
            assert dump.wait(10) == 128 + signal.SIGINT
            assert not list(scratch.iterdir()), list(scratch.iterdir())
    finally:
        stall.set()
        server.shutdown()
    print('PASS: renderer death, blocked host in cache, budget after redirect, selection after skip, interrupted dump')


if __name__ == '__main__':
    main()
