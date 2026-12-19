"""Visible TUI acceptance: brand, actual loading frames, multilingual CSS and history suggestions."""
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import tempfile,threading,re,fcntl,termios,struct,signal,os
from startup import Session
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path=='/slow':
            self.server.allow_document.wait(8)
        if self.path=='/slow.css':
            self.server.allow_stylesheet.wait(8)
            self.send_response(200)
            self.send_header('Content-Type','text/css')
            self.end_headers()
            self.wfile.write(b'body{color:rgb(32,33,36)}')
            return
        if self.path=='/wide.css':
            self.server.stylesheet_requests+=1;self.send_response(200);self.send_header('Content-Type','text/css');self.end_headers();self.wfile.write(b':root{--Tone:blue}.wide{color:var(--Tone,var(--missing,rebeccapurple))}.always{font-weight:bold}');return
        if self.path=='/latin':body='<title>Legacy café</title><h1>Café français</h1>'.encode('windows-1252');charset='windows-1252'
        elif self.path=='/japanese':body='<title>日本語</title><h1>日本語</h1>'.encode('shift_jis');charset='shift_jis'
        elif self.path=='/cards':
            body=b"<h1>Block backgrounds</h1><main style='display:grid;grid-template-columns:20ch 1fr;gap:2ch'><section style='--surface:rgb(32,48,64);background:var(--surface);padding:1ch 2ch'><p>Dark card</p></section><section style='background:rgb(220,230,240);padding:1ch 2ch'><p>Light card</p></section></main>";charset='utf-8'
        elif self.path=='/responsive':
            body=b"<title>Responsive fixture</title><style>:root{--spacing:1ch 2ch}.wide{display:none;padding:var(--spacing)}@media screen and (min-width:640px){.wide{display:block flow}.compact{display:none;display:invalid}}@media print{p{display:none}}@supports (unavailable:yes){p{display:none}}</style><link rel=stylesheet href='/wide.css' media='(min-width:640px)'><h1>Responsive fixture</h1><p class=wide id=wide>Wide layout</p><p class=compact>Compact layout</p><p class=always id=count>Counter 0</p><p id=media>JS media pending</p><button id=increment>Increment</button><script>const media=matchMedia('(min-width:640px)');const mediaText=()=>document.getElementById('media').textContent=media.matches?'JS wide viewport':'JS compact viewport';mediaText();media.addEventListener('change',event=>{if(!event.isTrusted || event.matches!==media.matches || !(event instanceof MediaQueryListEvent))throw new Error('Media change identity');mediaText()});let n=0;document.getElementById('increment').addEventListener('click',()=>document.getElementById('count').textContent='Counter '+(++n));document.getElementById('increment').addEventListener('click',()=>{if(n===2)document.getElementById('wide').style.setProperty('--Tone','lime')})</script>";charset='utf-8'
        else:
            body="""<title>Design fixture</title><link rel="stylesheet" href="/slow.css"><style>body{background:#fff;color:rgb(32,33,36)}main{display:grid;grid-template-columns:24ch 1fr;gap:2ch}.sidebar{color:rebeccapurple}.card{color:hsl(210 100% 35%)}</style><main><aside class=sidebar><h2>Navigation</h2><a href='/latin'>Café français</a></aside><article class=card><h1>Tiếng Việt</h1><p id=dynamic>Before JS</p><script>document.getElementById('dynamic').textContent='Live JavaScript works';</script></article></main>""".encode();charset='utf-8'
        self.send_response(200);self.send_header('Content-Type','text/html; charset='+charset);self.end_headers();self.wfile.write(body)
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler)
server.stylesheet_requests=0
server.allow_document=threading.Event()
server.allow_stylesheet=threading.Event()
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-experience-')as data:
        session=Session(data,term='xterm-direct')
        try:
            session.wait_for('Create profile');assert '██'.encode()in session.screen_bytes
            session.send(b'design\r');session.wait_for('Welcome to Metis')
            address=f'http://127.0.0.1:{server.server_port}/slow'
            session.send((address+'\r').encode());session.wait_for('Loading…')
            session.wait_until(lambda: re.search(r'Fetching page · [1-9]\d*s', session.screen_lines()[-1]), label='elapsed fetch')
            server.allow_document.set()
            session.wait_for('Rendering page')
            server.allow_stylesheet.set()
            session.wait_loaded(address);session.wait_for('Live JavaScript works')
            assert 'Rendering page' not in session.screen_lines()[-1]
            frames=set(re.findall('[⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏]',session.screen_bytes.decode(errors='replace')));assert len(frames)>=2,frames
            assert b'48;2;255;255;255'in session.screen_bytes,'white page canvas missing'
            assert any('Navigation'in line and 'Tiếng Việt'in line for line in session.screen_lines()),session.screen_text()
            session.send(b'\x0cDesign');session.wait_for('Suggestions');session.wait_for('History · Design fixture')
            session.send(b'\x1b[B\r');session.wait_loaded(address)
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/latin\r'.encode());session.wait_for('Legacy café');session.wait_for('Café français')
            assert 'Caf�'not in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/japanese\r'.encode());session.wait_for('日本語')
            def resize(width):
                fcntl.ioctl(session.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,width,0,0));os.kill(session.process.pid,signal.SIGWINCH)
            resize(60)
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/responsive\r'.encode());session.wait_for('Compact layout');session.wait_for('JS compact viewport');assert 'Wide layout'not in session.screen_text()
            session.send(b'\r');session.wait_for('Counter 1');resize(110);session.wait_for('Wide layout');session.wait_for('JS wide viewport');assert 'Compact layout'not in session.screen_text()
            assert b'38;2;0;0;255'in session.screen_bytes,'wide-only cached stylesheet was not applied'
            session.send(b'\r');session.wait_for('Counter 2');session.wait_until(lambda:b'38;2;0;255;0'in session.screen_bytes,label='JS custom property changes visible color');resize(60);session.wait_for('Compact layout');session.wait_for('JS compact viewport');resize(110);session.wait_for('Wide layout');session.wait_for('JS wide viewport')
            assert server.stylesheet_requests==1,'resize fetched stylesheet again'
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/cards\r'.encode());session.wait_for('Block backgrounds');session.wait_for('Dark card');session.wait_for('Light card')
            assert b'48;2;32;48;64'in session.screen_bytes and b'48;2;220;230;240'in session.screen_bytes,'card background colors missing'
            assert any('Dark card'in line and 'Light card'in line for line in session.screen_lines())
            session.send(b'\x1b[14~');session.wait_for('History —');session.wait_for('Legacy café')
            session.send(b'\x1b');session.wait_for('Dark card');session.wait_for('Light card')
            session.send(b'q');assert session.process.wait(timeout=5)==0
        finally:session.close()
finally:server.shutdown();server.server_close()
print('PASS: brand, loading stages and elapsed time, CSS canvas/grid/media resize, live JS, legacy charset, CJK, title suggestions and history')
