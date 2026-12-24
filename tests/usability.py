"""Real PTY: keys typed during a load, keys on the home screen, form names, the Vietnamese
interface, bookmarks on the home screen and the administrator policy. Run after cargo build."""
import os, pathlib, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

FORM = (b'<title>Order</title><form action="/order"><label for="n">Customer name:</label>'
        b'<input id="n" name="custname"><fieldset><legend>Pizza Size</legend>'
        b'<label><input type="radio" name="size" value="s"> Small</label>'
        b'<label><input type="radio" name="size" value="l"> Large</label></fieldset></form>')

release = threading.Event()
requests = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        requests.append(self.path)
        if self.path == '/slow':
            release.wait(20)
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        body = FORM if self.path == '/form' else f'<title>Page</title><p>At {self.path}</p>'.encode()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def main():
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    try:
        with tempfile.TemporaryDirectory(prefix='metis-usability-') as data:
            config = pathlib.Path(data, 'config/metis/profiles/use/config.toml')
            config.parent.mkdir(parents=True)
            config.write_text(f'search_url = "{base}/search?q={{query}}"\n')
            policy = pathlib.Path(data, 'policy.toml')
            policy.write_text('blocked_hosts = ["blocked.example"]\n')
            os.environ['METIS_POLICY'] = str(policy)
            session = Session(data)
            try:
                session.wait_for('Create profile')
                session.send(b'use\r')
                session.wait_for('Welcome to Metis')

                # The empty address box still answers the keys the home screen names.
                session.send(b'?')
                session.wait_for('Metis keys')
                session.send(b'\x1b')
                session.wait_until(lambda: 'Metis keys' not in session.screen_text(), 10, 'help closed')
                session.send(b'\x0c')
                session.wait_for('Enter opens')
                session.send(b':')
                session.wait_for('Command:')
                session.send(b'\x1b')
                session.wait_until(lambda: 'Command:' not in session.screen_text(), 10, 'list closed')

                # A word typed while a page loads is dropped whole, not run as commands.
                session.send(('\x0c' + base + '/slow\r').encode())
                session.wait_for('Opening 127.0.0.1')
                for letter in '/comments':
                    session.send(letter.encode())
                    time.sleep(0.05)
                session.wait_for('keys were ignored')
                release.set()
                session.wait_for('At /slow')
                time.sleep(1)
                assert not any(path.startswith('/search') for path in requests), requests

                # Fields carry the words the page puts next to them.
                session.send(('\x0c' + base + '/form\r').encode())
                session.wait_for('Customer name')
                session.send(b'f')
                for name in ('Customer name:', 'Pizza Size › Small', 'Pizza Size › Large'):
                    session.wait_for(name)
                assert 'custname' not in session.screen_text()
                session.send(b'\x1b')
                session.wait_until(lambda: 'Pizza Size › Large' not in session.screen_text() or '[ Submit ]' not in session.screen_text(), 10, 'form closed')

                # The policy refuses the host before anything is sent.
                session.send(b'\x0chttp://blocked.example/\r')
                session.wait_for('Blocked by administrator policy')

                # Saved pages show on the home screen.
                session.send(('\x0c' + base + '/kept\r').encode())
                session.wait_for('At /kept')
                session.send(b'b')
                session.wait_for('Bookmark saved')
                session.send(b'H')
                session.wait_for('Bookmarks')
                session.wait_for('[1] Page')

                # Vietnamese applies at once and is remembered.
                session.send(b's')
                session.wait_for('JavaScript: on')
                session.send(b'\x1b[B' * 11 + b'\r')
                session.wait_for('Cài đặt')
                session.wait_for('Ngôn ngữ: Tiếng Việt')
                session.send(b'\x1b')
                session.wait_until(lambda: 'Ngôn ngữ' not in session.screen_text(), 10, 'settings closed')
                assert 'language = "vi"' in config.read_text()
                session.send(b'?')
                session.wait_for('Phím Metis')
                session.send(b'\x1b')
                session.wait_until(lambda: 'Phím Metis' not in session.screen_text(), 10, 'help closed')

                # One key moves a site to the larger budget and back.
                session.send(('\x0c' + base + '/kept\r').encode())
                session.wait_for('At /kept')
                before = requests.count('/kept')
                session.send(b'X')
                session.wait_until(lambda: 'expanded_sites' in config.read_text(), 10, 'site saved')
                # Wait for the reload itself: the old page stays on screen until it lands.
                session.wait_until(lambda: requests.count('/kept') > before, 10, 'reloaded')
                session.wait_for('At /kept')
                session.wait_for('Đã tải')
                session.send(b'X')
                session.wait_until(lambda: 'expanded_sites' not in config.read_text(), 10, 'site removed')
                session.send(b'q')
                session.process.wait(10)
            finally:
                if session.process.poll() is None:
                    session.process.kill()
                    session.process.wait()
                os.close(session.master)

            # A policy that cannot be read stops the browser instead of being skipped.
            policy.write_text('blocked_host = []\n')
            import subprocess
            from startup import BINARY
            failed = subprocess.run([str(BINARY), 'profile', 'list'], capture_output=True, text=True,
                                    env={**os.environ, 'XDG_DATA_HOME': data})
            assert failed.returncode != 0 and 'Invalid policy' in failed.stderr, failed
    finally:
        release.set()
        server.shutdown()
    print('PASS: typing during load, home keys, form names, policy, home bookmarks, Vietnamese, per-site budget')


if __name__ == '__main__':
    main()
