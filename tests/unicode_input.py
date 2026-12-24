"""Real PTY: grapheme deletion and bracketed paste never become browser commands."""
import html,json,pathlib,tempfile,threading,urllib.parse
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        query=urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query).get('q',[''])[0]
        if self.path.startswith('/search'):body='<h1>Received: '+html.escape(query)+'</h1>'
        else:body="<h1>Unicode form</h1><form action='/search'><label for=query>Query</label><input id=query name=q aria-label=Query><button>Submit</button></form>"
        self.send_response(200);self.send_header('Content-Type','text/html; charset=utf-8');self.end_headers();self.wfile.write(body.encode())
    def log_message(self,*_):pass
def paste(s,text):s.send(b'\x1b[200~'+text.encode()+b'\x1b[201~')
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.requests=[]
threading.Thread(target=server.serve_forever,daemon=True).start();base=f'http://127.0.0.1:{server.server_port}'
try:
    with tempfile.TemporaryDirectory(prefix='metis-unicode-input-')as data:
        config=pathlib.Path(data,'config/metis/profiles/unicode/config.toml');config.parent.mkdir(parents=True);config.write_text('search_url = '+json.dumps(base+'/search?q={query}')+'\n')
        s=Session(data)
        try:
            s.wait_for('Create profile');assert b'\x1b[?2004h'in s.screen_bytes
            paste(s,'unicode');s.wait_for('Name: unicode');s.send(b'\r');s.wait_for('Welcome to Metis')
            paste(s,'Café e\u0301👨‍👩‍👧‍👦🇻🇳');s.wait_for('Café');s.send(b'\x7f'*3);s.wait_until(lambda:'Open / search · Café'in s.screen_text()and'👨'not in s.screen_text(),label='cluster deletion')
            paste(s,'Việt\nNam');s.wait_for('Open / search · Café Việt Nam');assert not server.requests,'paste submitted navigation'
            s.send(b'\r');s.wait_for('Received: Café Việt Nam')
            paste(s,'q\n');assert s.process.poll()is None,'paste executed quit'
            s.send(('\x0c'+base+'/\r').encode());s.wait_for('Unicode form');s.send(b'f');s.wait_for('Query:');s.send(b'\r');s.wait_for('Type value')
            paste(s,'日本語 e\u0301👨‍👩‍👧‍👦');s.wait_for('日本語');s.send(b'\x7f'*2);s.send('Tiếng Việt'.encode());s.send(b'\r');s.wait_for('Up/Down selects');s.send(b'\x1b[B\r');s.wait_for('Received: 日本語 Tiếng Việt')
            # PTYs deliver committed text. Preserve logical order across mixed scripts.
            mixed='Việt 123 שלום العربية 日本語'
            s.send(b'\x0c')
            paste(s,mixed)
            s.send(b'\r')
            s.wait_for('Received: '+mixed)
            assert urllib.parse.parse_qs(urllib.parse.urlsplit(server.requests[-1]).query)['q']==[mixed]
            # Keep the edit tail and cursor visible, without splitting wide graphemes.
            s.send(b'\x0c');paste(s,'x'*150+'日本語');s.wait_until(lambda:s.screen_lines()[1].split('Address — Enter opens')[0].rstrip().endswith('日本語'),label='long address edit tail')
            s.send(b'\x1b');s.wait_until(lambda:'Address — Enter opens'not in s.screen_text(),label='address closed');s.send(b'q');assert s.process.wait(timeout=5)==0
        finally:s.close()
    print('PASS: profile paste, Unicode grapheme backspace, multiline paste normalization, no pasted command execution, form submission and wide edit tail')
finally:server.shutdown();server.server_close()
