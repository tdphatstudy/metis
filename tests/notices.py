"""Native failure messages stay readable over hostile/blank page color schemes."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = b'''<!doctype html><title>Blank color fixture</title>
        <style>body{color:white;background:white}div{background:#808080;height:12ch}</style>
        <div></div><script>MissingBrowserFeature()</script>'''
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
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
                session.send(b'q'); assert session.wait_exit() == 0
            finally:
                session.close()
    print('PASS: native blank-page/error notices and F8 keep terminal colors, cover page rectangles and expose failures in truecolor/VT100/NO_COLOR')
finally:
    server.shutdown(); server.server_close()
