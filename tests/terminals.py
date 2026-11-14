"""Run the browser UI with console, VT, tmux and modern terminal capabilities."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200);self.send_header('Content-Type','text/html');self.end_headers()
        self.wfile.write(b"<p style='color:#12ab34'>Terminal fixture rendered</p>")
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    for term,no_color,depth in [('linux',False,16),('vt100',False,0),('xterm-256color',False,256),('tmux-256color',False,256),('xterm-direct',False,24),('xterm-direct',True,0)]:
        with tempfile.TemporaryDirectory(prefix='metis-terminal-') as data:
            session=Session(data,term=term,no_color=no_color)
            try:
                session.wait_for('Create profile');session.send(b'terminal\r');session.wait_for('Welcome to Metis')
                session.send(f'http://127.0.0.1:{server.server_port}/\r'.encode());session.wait_for('Terminal fixture rendered')
                if depth!=24:assert b'38;2;' not in session.screen_bytes
                if depth==0:assert b'38;' not in session.screen_bytes
                if depth==256:assert b'38;5;' in session.screen_bytes
                if depth==24:assert b'38;2;' in session.screen_bytes
                if term in ('linux','vt100'):assert '┌'.encode() not in session.screen_bytes
                session.send(b'q');assert session.process.wait(timeout=5)==0
            finally:session.close()
        print(f'PASS: TERM={term} NO_COLOR={no_color}, depth={depth}')
finally:server.shutdown();server.server_close()
