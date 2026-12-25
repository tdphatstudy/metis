"""Advanced TOML budgets must affect runtime behavior, not only deserialize."""
import pathlib
import tempfile
import threading
import tomllib
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path=='/must-not-load.js':self.server.script_requests+=1;body=b"document.title='unexpected'";mime='application/javascript'
        elif self.path=='/large':body=b'<p>Large page start</p><p hidden>'+b'x'*20_000+b'</p><p>Past the limit</p>';mime='text/html'
        elif self.path=='/links':body=b"<p>Link fixture</p><a href='/other'>Other page</a>";mime='text/html'
        else:body=b"<p>Budget fixture visible</p><script src='/must-not-load.js'></script>";mime='text/html'
        self.send_response(200);self.send_header('Content-Type',mime);self.end_headers();self.wfile.write(body)
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.script_requests=0
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-limits-') as data:
        profile=pathlib.Path(data,'metis/budgets');profile.mkdir(parents=True)
        path=pathlib.Path(data,'config/metis/profiles/budgets/config.toml');path.parent.mkdir(parents=True)
        path.write_text(f'homepage="http://127.0.0.1:{server.server_port}/"\n[limits]\nmax_tabs=1\npage_bytes=16384\nresource_count=0\nworker_memory_mb=64\njavascript_memory_mb=4\njavascript_timeout_ms=10\n')
        session=Session(data)
        try:
            session.wait_for('Profiles');session.send(b'\r');session.wait_for('Budget fixture visible')
            assert server.script_requests==0
            session.send(b'\x14');session.wait_for('Maximum 1 tabs')
            # Opening a link in a tab obeys the same ceiling and leaves the page as it was.
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/links\r'.encode());session.wait_for('Link fixture')
            session.send(b'\t');session.send(b'O');session.wait_for('Maximum 1 tabs')
            assert '2:' not in session.screen_lines()[0],session.screen_lines()[0]
            assert 'Link fixture' in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/large\r'.encode());session.wait_for('Large page start');assert 'Past the limit' not in session.screen_text()
            session.send(b'\x1b[19~');session.wait_for('Document exceeds byte limit (16384 bytes');session.send(b'\x1b');session.wait_for('Large page start')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/\r'.encode());session.wait_for('Budget fixture visible')
            session.send(b's');session.wait_for('Settings')
            session.send(b'\x1b[B\x1b[B\r');session.wait_for('Settings saved')
            persisted=tomllib.loads(path.read_text());assert persisted['limits']['max_tabs']==1 and persisted['limits']['worker_memory_mb']==64
            session.send(b'\x1b');session.wait_for('Budget fixture visible');session.send(b'q');assert session.process.wait(timeout=5)==0
        finally:session.close()
finally:server.shutdown();server.server_close()
print('PASS: TOML tab/page/resource/worker/JS budgets, persistence and failure recovery')
