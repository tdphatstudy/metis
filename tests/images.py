"""Decode and display real web images in the sandboxed browser, including policy/error cases."""
import base64,pathlib,tempfile,threading,fcntl,termios,struct,os,signal
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session, blocks
ROOT=pathlib.Path(__file__).resolve().parent/'fixtures/media'
FORMATS=['png','jpg','gif','webp','bmp','ico']
PNG=(ROOT/'fixture.png').read_bytes()
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        assert self.headers.get('User-Agent','').startswith('Metis/') and self.headers.get('Accept-Language')=='en-US',dict(self.headers)
        self.server.requests.append(self.path)
        if self.path.startswith('/fixture.'):
            extension=self.path.rsplit('.',1)[1];body=(ROOT/('fixture.'+extension)).read_bytes()
            self.send_response(200);self.send_header('Content-Type','image/'+('jpeg'if extension=='jpg'else extension));self.end_headers();self.wfile.write(body);return
        if self.path=='/redirect-image':
            self.send_response(302);self.send_header('Location',f'http://localhost:{self.server.server_port}/fixture.png');self.end_headers();return
        if self.path=='/corrupt':
            self.send_response(200);self.send_header('Content-Type','image/png');self.end_headers();self.wfile.write(b'not an image');return
        if self.path=='/huge':
            self.send_response(200);self.send_header('Content-Type','image/png');self.send_header('Content-Length',str(4*1024*1024+1));self.end_headers();return
        body="<title>Image fixture</title><h1>Image fixture</h1><button id='count'>Increment</button><p id='value'>Count 0</p>"+''.join(f"<img src='/fixture.{kind}' alt='Codec {kind}'>"for kind in FORMATS)+"<img src='data:image/png;base64,"+base64.b64encode(PNG).decode()+"' alt='Inline PNG'><img src='/corrupt' alt='Corrupt image'><script>let count=0;document.getElementById('count').addEventListener('click',()=>document.getElementById('value').textContent='Count '+(++count));</script>"
        if self.path=='/redirect-policy':body="<h1>Image policy fixture</h1><img src='/redirect-image' alt='Redirect'><img src='data:image/png;base64,"+base64.b64encode(PNG).decode()+"' alt='Inline'>"
        if self.path=='/dynamic-policy':body="<h1>Image policy fixture</h1><img src='/fixture.png' alt='Blocked dynamically'><script>let m=document.createElement('meta');m.setAttribute('http-equiv','Content-Security-Policy');m.setAttribute('content',\"img-src 'none'\");document.head.appendChild(m);</script>"
        self.send_response(200);self.send_header('Content-Type','text/html')
        if self.path=='/redirect-policy':self.send_header('Content-Security-Policy',"img-src 'self'")
        if self.path=='/blocked':self.send_header('Content-Security-Policy',"img-src 'none'")
        self.end_headers();self.wfile.write(body.encode())
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.requests=[]
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    for term,no_color in [('xterm-direct',False),('vt100',False),('xterm-direct',True),('linux',False)]:
        with tempfile.TemporaryDirectory(prefix='metis-images-')as data:
            session=Session(data,term=term,no_color=no_color);base=f'http://127.0.0.1:{server.server_port}'
            try:
                session.wait_for('Create profile');session.send(b'images\r');session.wait_for('Welcome to Metis')
                session.send((base+'/fixture.png\r').encode());session.wait_for('Image preview · 16 × 8')
                if term in ('vt100',)or no_color:
                    assert not blocks(session.screen_text());assert '38;2;'not in session.screen_bytes.decode(errors='replace')
                elif term=='xterm-direct':
                    assert blocks(session.screen_text());assert b'38;2;'in session.screen_bytes and b'48;2;'in session.screen_bytes
                else:assert b'38;2;'not in session.screen_bytes
                assert not list(pathlib.Path(data,'metis/images/downloads').iterdir()),'images were downloaded instead of previewed'
                session.send(('\x0c'+base+'/\r').encode());session.wait_for('Count 0');session.send(b'\r');session.wait_for('Count 1')
                session.send(b'i');session.wait_for('Images in this page')
                kinds=FORMATS if term=='xterm-direct'and not no_color else ['png']
                for index,kind in enumerate(kinds):
                    if index:session.send(b'\x1b[B')
                    session.send(b'\r');session.wait_for('Image preview · 16 × 8')
                    session.send(b'\x1b');session.wait_for('Images in this page')
                if len(kinds)>1:
                    session.send(b'\x1b[B\r');session.wait_for('Image preview · 16 × 8')
                    session.send(b'\x1b');session.wait_for('Images in this page')
                    session.send(b'\x1b[B\r');session.wait_for('Image preview failed: Renderer:')
                session.send(b'\x1b');session.wait_for('Count 1');session.send(b'\r');session.wait_for('Count 2')
                session.send(('\x0c'+base+'/blocked\r').encode());session.wait_loaded(base+'/blocked');session.wait_for('Image fixture')
                before=len(server.requests);session.send(b'i');session.wait_for('Images in this page');session.send(b'\r')
                session.wait_for('Image preview failed: Image blocked by document policy')
                assert len(server.requests)==before
                session.send(b'\x1b');session.wait_for('Count 0')
                if len(kinds)>1:
                    for path in ['/redirect-policy','/dynamic-policy']:
                        visited=len(server.requests)
                        session.send(('\x0c'+base+path+'\r').encode());session.wait_loaded(base+path);session.wait_for('Image policy fixture');session.wait_until(lambda:path in server.requests,30,path)
                        # The page draws its pictures by itself, so its own request comes first.
                        if path=='/redirect-policy':session.wait_until(lambda:'/redirect-image'in server.requests[visited:],30,'the picture of the page')
                        before=list(server.requests);session.send(b'i');session.wait_for('Images in this page');session.send(b'\r');session.wait_for('Image preview failed:')
                        assert server.requests[len(before):]==(['/redirect-image']if path=='/redirect-policy'else []),server.requests[len(before):]
                        if path=='/redirect-policy':
                            session.send(b'\x1b[B\r');session.wait_for('Image preview failed: Image blocked by document policy')
                        session.send(b'\x1b');session.wait_for('Image policy fixture')
                session.send(('\x0c'+base+'/corrupt\r').encode());session.wait_for('Unable to load page')
                session.send(('\x0c'+base+'/huge\r').encode());session.wait_for('Image exceeds 4 MiB encoded limit')
                session.send(('\x0c'+base+'/fixture.png\r').encode());session.wait_for('Image preview · 16 × 8')
                fcntl.ioctl(session.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,90,0,0));os.kill(session.process.pid,signal.SIGWINCH)
                if term=='xterm-direct'and not no_color:
                    session.wait_until(lambda:max(blocks(line)for line in session.screen_lines())==90,label='image resized to 90 columns')
                else:session.wait_until(lambda:'Loading'not in session.screen_text(),label='resized image')
                session.send(b'\x1b[14~');session.wait_for('History —');assert 'Image preview ·'not in session.screen_text()
                session.send(b'\x1b[14~');session.wait_until(lambda:'History —'not in session.screen_text(),label='history overlay closed')
                session.send(b'q');assert session.wait_exit()==0
            finally:session.close()
        print(f'PASS: {term} NO_COLOR={no_color}: sandbox image codecs, character raster, inline gallery, VM preservation, CSP, limits and recovery',flush=True)
finally:server.shutdown();server.server_close()
