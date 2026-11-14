"""Visible TUI acceptance: brand, actual loading frames, multilingual CSS and history suggestions."""
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import tempfile,threading,time,re
from startup import Session
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path=='/slow':time.sleep(.6)
        if self.path=='/latin':body='<title>Legacy café</title><h1>Café français</h1>'.encode('windows-1252');charset='windows-1252'
        elif self.path=='/japanese':body='<title>日本語</title><h1>日本語</h1>'.encode('shift_jis');charset='shift_jis'
        else:
            body="""<title>Design fixture</title><style>body{background:#fff;color:rgb(32,33,36)}main{display:grid;grid-template-columns:24ch 1fr;gap:2ch}.sidebar{color:rebeccapurple}.card{color:hsl(210 100% 35%)}</style><main><aside class=sidebar><h2>Navigation</h2><a href='/latin'>Café français</a></aside><article class=card><h1>Tiếng Việt</h1><p id=dynamic>Before JS</p><script>document.getElementById('dynamic').textContent='Live JavaScript works';</script></article></main>""".encode();charset='utf-8'
        self.send_response(200);self.send_header('Content-Type','text/html; charset='+charset);self.end_headers();self.wfile.write(body)
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-experience-')as data:
        session=Session(data,term='xterm-direct')
        try:
            session.wait_for('Create profile');assert '██'.encode()in session.screen_bytes
            session.send(b'design\r');session.wait_for('Welcome to Metis')
            address=f'http://127.0.0.1:{server.server_port}/slow'
            session.send((address+'\r').encode());session.wait_for('Loading…')
            session.wait_loaded(address);session.wait_for('Live JavaScript works')
            frames=set(re.findall('[⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏]',session.screen_bytes.decode(errors='replace')));assert len(frames)>=2,frames
            assert b'48;2;255;255;255'in session.screen_bytes,'white page canvas missing'
            assert any('Navigation'in line and 'Tiếng Việt'in line for line in session.screen_lines()),session.screen_text()
            session.send(b'\x0cDesign');session.wait_for('Suggestions');session.wait_for('History · Design fixture')
            session.send(b'\x1b[B\r');session.wait_loaded(address)
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/latin\r'.encode());session.wait_for('Legacy café');session.wait_for('Café français')
            assert 'Caf�'not in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/japanese\r'.encode());session.wait_for('日本語')
            session.send(b'\x1b[14~');session.wait_for('History —');session.wait_for('Legacy café')
            session.send(b'q');assert session.process.wait(timeout=5)==0
        finally:session.close()
finally:server.shutdown();server.server_close()
print('PASS: brand, multi-frame loading, CSS canvas/grid, live JS, legacy charset, CJK, title suggestions and history')
