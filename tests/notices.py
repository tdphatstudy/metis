"""Native failure messages stay readable over hostile/blank page color schemes."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import STRICT, Session, configure


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        status = 200
        if self.path == '/limited':
            status = 429
            body = b'<h1>Please wait before retrying</h1><script>setTimeout(()=>document.title="Limit", 20)</script>'
        elif self.path == '/broken':
            status = 503
            body = b'<h1>Service unavailable</h1>'
        elif self.path == '/ok':
            body = b'<h1>Page available</h1><script src="/broken"></script>'
        elif self.path == '/large.js':
            body = b'/*' + b'x' * 2_000_000 + b'*/document.body.appendChild(document.createTextNode("Large resource rendered"));'
        elif self.path == '/large':
            body = b'<!doctype html><title>Capacity notice</title><body><script src="/large.js"></script>'
        else:
            body = b'''<!doctype html><title>Blank color fixture</title>
            <style>body{color:white;background:white}div{background:#808080;height:12ch}</style>
            <div></div><script>MissingBrowserFeature()</script>'''
        self.send_response(status)
        self.send_header('Content-Type', 'text/javascript' if self.path == '/large.js' else 'text/html; charset=utf-8')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
try:
    for terminal, no_color in [('xterm-direct', False), ('vt100', False), ('xterm-direct', True)]:
        with tempfile.TemporaryDirectory(prefix='metis-notices-') as data:
            session = Session(data, term=terminal, no_color=no_color)
            try:
                session.wait_for('Create profile'); session.send(b'notices\r'); session.wait_for('Welcome to Metis')
                session.send(f'\x0chttp://127.0.0.1:{server.server_port}/\r'.encode())
                session.wait_for('No visible page content.')
                session.wait_for('MissingBrowserFeature')
                session.wait_for('F8 shows page/script diagnostics')
                # The final native notice surface replaces both the white canvas
                # and gray document rectangle; it cannot inherit their colors.
                assert b'48;2;255;255;255' not in session.output
                assert b'48;2;128;128;128' not in session.output
                session.send(b'\x1b[19~'); session.wait_for('Page diagnostics'); session.wait_for('MissingBrowserFeature')
                assert b'48;2;255;255;255' not in session.output
                session.send(b'\x1b'); session.wait_for('No visible page content.')
                for path, expected, content in (
                    ('limited', 'HTTP 429 Too Many Requests', 'Please wait before retrying'),
                    ('broken', 'HTTP 503 Service Unavailable', 'Service unavailable'),
                    ('ok', 'Loaded', 'Page available'),
                ):
                    address = f'http://127.0.0.1:{server.server_port}/{path}'
                    session.send(f'\x0c{address}\r'.encode())
                    session.wait_loaded(address)
                    session.wait_for(content)
                    assert expected in session.screen_lines()[-1], session.screen_text()
                    if path == 'ok':
                        assert 'HTTP 503' not in session.screen_lines()[-1]
                        session.send(b'\x1b[19~')
                        session.wait_for('HTTP 503')
                        session.send(b'\x1b')
                        session.wait_for(content)
                session.send(b'q'); assert session.wait_exit() == 0
            finally:
                session.close()
    for mode in ['standard', 'strict-profile', 'expanded', 'automatic', 'custom', 'data-saver']:
        with tempfile.TemporaryDirectory(prefix='metis-capacity-notice-') as data:
            # The larger budget is for a page that needs it, unless the reader said otherwise:
            # by switching it off or by choosing limits.
            if mode == 'strict-profile': configure(data, 'capacity', STRICT)
            if mode == 'custom': configure(data, 'capacity', 'expanded_sites = ["127.0.0.1"]\n[limits]\nresource_bytes = 1900000\n')
            args = ['--resource-mode', mode] if mode in ('standard', 'expanded') else []
            if mode == 'data-saver': args = ['--data-saver']
            session = Session(data, extra_args=args)
            try:
                session.wait_for('Create profile'); session.send(b'capacity\r'); session.wait_for('Welcome to Metis')
                session.send(f'\x0chttp://127.0.0.1:{server.server_port}/large\r'.encode())
                if mode == 'custom':
                    session.wait_for('No visible page content.')
                    session.wait_for('shared limit: 1900000 bytes; mode: standard')
                elif mode in ('standard', 'strict-profile', 'data-saver'):
                    session.wait_for('No visible page content.')
                    session.wait_for('remaining: 2000000 bytes; shared limit: 2000000 bytes; mode: standard')
                    session.wait_for('metis --resource-mode expanded')
                    assert 'Large resource rendered' not in session.screen_text()
                else:
                    session.wait_for('Large resource rendered')
                    assert 'No visible page content.' not in session.screen_text()
                    if mode == 'automatic':
                        session.wait_for('· Expanded ›')
                        session.send(b'\x1b[19~')
                        session.wait_for('Resource mode: expanded · script/style budget 24000000 bytes')
                        session.send(b'\x1b')
                        session.wait_for('Large resource rendered')
                session.send(b'q'); assert session.wait_exit() == 0
            finally:
                session.close()
    print('PASS: native notices, document vs resource HTTP errors, budget diagnostics, standard rejection with restart guidance, the larger budget when needed and expanded script execution')
finally:
    server.shutdown(); server.server_close()
