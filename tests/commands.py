"""Real PTY: command list, main content, saving, bookmarks, closed tabs, errors and idling.
Run after cargo build."""
import fcntl, pathlib, select, signal, struct, subprocess, tempfile, termios, threading, os, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import BINARY, Session

MENU = ''.join(f'<li><a href="/m{i}">Menu {i}</a></li>' for i in range(40))
PAGE = (f'<title>Fixture page</title><nav><ul>{MENU}</ul></nav>'
        '<main><h1>Main heading</h1><a href="/next">Onward</a>'
        + ''.join(f'<p>Body row {i}</p>' for i in range(60)) + '</main>').encode()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        kind = 'css' if self.path.endswith('.css') else 'html'
        self.send_header('Content-Type', f'text/{kind}; charset=utf-8')
        self.end_headers()
        if self.path in ('/heavy', '/light'):
            links = ''.join(f'<a href="/{n}">Menu item {n}</a><br>' for n in range(30))
            sheet = '/big.css' if self.path == '/heavy' else '/small.css'
            self.wfile.write(f'<title>Styled</title><link rel="stylesheet" href="{sheet}">'
                             f'<nav>{links}</nav><main><h1>Story starts</h1>'
                             f'{"<p>Body line</p>" * 40}</main>'.encode())
            return
        if self.path.endswith('.css'):
            size = 2_100_000 if self.path == '/big.css' else 10
            try:
                self.wfile.write(b' ' * size)
            except (BrokenPipeError, ConnectionResetError):
                pass  # The browser stops reading at its limit.
            return
        if self.path == '/empty':
            self.wfile.write(b'<title>Empty</title><div id=app></div>')
            return
        self.wfile.write(PAGE if self.path == '/' else
                         f'<title>Page {self.path[1:]}</title><p>At {self.path}</p>'.encode())

    def log_message(self, *_):
        pass


def quiet(session, seconds):
    """Bytes the browser writes over a stretch in which nothing happens."""
    end, seen = time.monotonic() + seconds, b''
    while time.monotonic() < end:
        if select.select([session.master], [], [], 0.1)[0]:
            seen += os.read(session.master, 65536)
    session.output += seen
    session.screen_bytes += seen
    return seen


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    try:
        with tempfile.TemporaryDirectory(prefix='metis-commands-') as data:
            config = pathlib.Path(data, 'config/metis/profiles/cmd/config.toml')
            config.parent.mkdir(parents=True)
            config.write_text('[keys]\nJ = "G"\n')
            session = Session(data)
            try:
                session.wait_for('Create profile')
                session.send(b'cmd\r')
                session.wait_for('Welcome to Metis')
                session.send((base + '/\r').encode())
                session.wait_for('Menu 0')
                session.wait_for('Loaded')

                # An idle browser draws nothing, so it costs no CPU.
                quiet(session, 0.5)
                assert quiet(session, 1.0) == b''

                session.send(b'm')
                session.wait_for('Main content')
                assert session.screen_lines()[2].strip() == 'Main heading'

                # The profile's own key: J acts as G.
                session.send(b'J')
                session.wait_for('Bot ·')

                session.send(b':')
                session.wait_for('Command:')
                session.send(b'save markdown')
                session.wait_for('> Save page as Markdown')
                session.send(b'\r')
                session.wait_for('Saved ')
                saved = list(pathlib.Path(data).rglob('Fixture-page.md'))
                assert len(saved) == 1, saved
                text = saved[0].read_text()
                assert text.startswith('# Fixture page\n') and 'Body row 59' in text
                assert f'<{base}/next>' in text

                # A closed tab comes back, and a status line does not follow to another tab.
                session.send(b'\x14')
                session.wait_for('Welcome to Metis')
                session.wait_until(lambda: 'Saved ' not in session.screen_text(), label='status left behind')
                session.send((base + '/second\r').encode())
                session.wait_for('At /second')
                session.send(b'\x17')
                session.wait_until(lambda: '2:' not in session.screen_lines()[0], label='closed')
                session.send(b'u')
                session.wait_for('At /second')
                assert '> 2:' in session.screen_lines()[0]
                session.send(b'\x17')
                session.wait_until(lambda: '2:' not in session.screen_lines()[0], label='closed again')

                # Bookmarks can be removed.
                session.send(b'b')
                session.wait_for('Bookmark saved')
                session.send(b'B')
                session.wait_for('Bookmarks — 1 site')
                session.send(b'eMy site\r')
                session.wait_for('Bookmark renamed')
                session.wait_for('[1] My site')
                session.send(b'x')
                session.wait_for('Bookmarks — 0 sites')
                session.wait_for('Bookmark removed')

                # Ctrl+U empties the address box.
                session.send(b'\x0cabc\x15xyz')
                session.wait_until(
                    lambda: '› xyz ' in session.screen_lines()[1], label='cleared and retyped')
                session.send(b'\x1b')
                session.wait_until(
                    lambda: 'Address — Enter opens' not in session.screen_text(), label='closed')

                # When the stylesheets do not fit, reading starts at the main content.
                session.send(f'\x0c{base}/heavy\r'.encode())
                session.wait_for('showing main content')
                assert session.screen_lines()[2].strip() == 'Story starts'
                assert 'Menu item 0' not in session.screen_text()
                session.send(b'g')
                session.wait_for('Menu item 0')
                session.send(f'\x0c{base}/light\r'.encode())
                session.wait_loaded(base + '/light')
                session.wait_for('Menu item 0')

                # An error wraps to a narrow terminal and is not bookmarked.
                session.send(b'\x0chttp://127.0.0.1:1/\r')
                session.wait_for('Press r to try again')
                session.send(b'b')
                session.wait_for('was not bookmarked')
                fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, 40, 0, 0))
                session.process.send_signal(signal.SIGWINCH)
                session.wait_until(
                    lambda: 'change the address.' in ' '.join(
                        ' '.join(line.strip() for line in session.screen_lines()).split()),
                    label='wrapped error')
                session.send(b'q')
                assert session.wait_exit() == 0
            finally:
                session.close()

            env = {**os.environ, 'XDG_DATA_HOME': data}
            dumped = subprocess.run([str(BINARY), '--dump', base + '/', '--width', '60'],
                                    capture_output=True, text=True, env=env, timeout=60)
            assert dumped.returncode == 0, dumped.stderr
            assert 'Main heading' in dumped.stdout and f'{base}/next' in dumped.stdout
            assert '\x1b' not in dumped.stdout
            empty = subprocess.run([str(BINARY), '--dump', base + '/empty'],
                                   capture_output=True, text=True, env=env, timeout=60)
            assert empty.returncode != 0 and not empty.stdout, empty.stdout
            assert 'no readable content' in empty.stderr, empty.stderr
            refused = subprocess.run([str(BINARY), '--dump', 'file:///etc/passwd'],
                                     capture_output=True, text=True, env=env, timeout=60)
            assert refused.returncode != 0 and 'root:' not in refused.stdout
            closed = subprocess.run([str(BINARY), '--dump', 'http://127.0.0.1:1/'],
                                    capture_output=True, text=True, env=env, timeout=60)
            assert closed.returncode != 0 and not closed.stdout
        print('PASS: command list, main content, own keys, Markdown, closed tabs, bookmarks, '
              'wrapped errors, idle silence and --dump')
    finally:
        server.shutdown()
        server.server_close()


if __name__ == '__main__':
    main()
