"""Opt-in online suggestions: debounce, stale results, provider failures and native settings."""
import json,pathlib,tempfile,threading,time,urllib.parse
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        query=urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query).get('q',[''])[0]
        self.server.requests.append((self.path,query,{name.lower():value for name,value in self.headers.items()}))
        if self.path.startswith('/must-not-request'):
            self.server.forbidden+=1;self.send_response(500);self.end_headers();return
        if self.path.startswith('/search'):
            body=('<h1>Search received: '+query+'</h1>').encode();mime='text/html'
        else:
            if query=='slow':time.sleep(.7)
            if query=='timeout':time.sleep(2)
            if query=='redirect':
                self.send_response(302);self.send_header('Location',f'http://localhost:{self.server.server_port}/must-not-request');self.end_headers();return
            if query=='huge':
                self.send_response(200);self.send_header('Content-Type','application/json');self.send_header('Content-Length','65537');self.end_headers();return
            phrases=[query+' guide',query+' reference',query+' guide','unsafe\x1b]52;c;secret\x07']
            body=json.dumps(['mismatch'if query=='mismatch'else query,phrases]).encode();mime='text/html'if query=='mime'else'application/x-suggestions+json'
        self.send_response(200);self.send_header('Content-Type',mime);self.send_header('Set-Cookie','provider_private=secret; Path=/');self.end_headers()
        try:self.wfile.write(body)
        except (BrokenPipeError,ConnectionResetError):pass
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.requests=[];server.forbidden=0
threading.Thread(target=server.serve_forever,daemon=True).start()
base=f'http://127.0.0.1:{server.server_port}'
try:
    with tempfile.TemporaryDirectory(prefix='metis-suggestions-')as data:
        config=pathlib.Path(data,'config/metis/profiles/suggest/config.toml');config.parent.mkdir(parents=True)
        config.write_text('suggestion_url = '+json.dumps(base+'/ac?q={query}')+'\nsearch_url = '+json.dumps(base+'/search?q={query}')+'\n')
        s=Session(data)
        try:
            s.wait_for('Create profile');s.send(b'suggest\r');s.wait_for('Welcome to Metis')
            s.send(b'rust');s.wait_for('Open / search');time.sleep(.5);assert not server.requests,'default sends keystrokes'
            s.send(b'\x1b');s.wait_until(lambda:'Suggestions'not in s.screen_text(),label='address closed');s.send(b's');s.wait_for('Settings');s.send(b'\x1b[B'*5+b'\r');s.wait_for('Online search suggestions: true');s.send(b'\x1b\x0c')
            s.send(b'r');time.sleep(.08);s.send(b'u');time.sleep(.08);s.send(b'st');s.wait_for('Search suggestion · rust guide')
            assert [q for _,q,_ in server.requests]==['rust'],server.requests
            assert all('cookie'not in headers for _,_,headers in server.requests),'profile cookies sent to provider'
            assert 'unsafe'not in s.screen_text()
            # The first row is local open/search; choose the next remote phrase.
            s.send(b'\x1b[B\x1b[B\t');s.wait_for('rust guide');s.send(b'\r');s.wait_for('Search received: rust guide')
            # The prefilled address is not something the reader typed: it is not looked up or sent.
            before=len(server.requests);s.send(b'\x0c');s.wait_for('Address');time.sleep(.7);assert len(server.requests)==before,'prefilled address was sent to the provider'
            assert '/search?q=rust' in s.screen_lines()[2],s.screen_lines()[2]
            s.send(b'\x0cslow');s.wait_until(lambda:any(q=='slow'for _,q,_ in server.requests),label='slow request started')
            s.send(b'\x0cfast');s.wait_for('Search suggestion · fast guide');assert 'slow guide'not in s.screen_text()
            s.send(b'\x0cTi\xe1\xba\xbfng Vi\xe1\xbb\x87t');s.wait_for('Search suggestion · Tiếng Việt guide')
            for query in ['mismatch','mime','huge','redirect','timeout']:
                s.send(('\x0c'+query).encode());s.wait_until(lambda:any(q==query for _,q,_ in server.requests),label=query+' request')
                # A normal query behind a failed response must recover without blocking input.
                s.send(b'\x0crecovery');s.wait_for('Search suggestion · recovery guide',timeout=6)
                assert query+' guide'not in s.screen_text()
            assert not server.forbidden
            assert all('cookie'not in headers for path,_,headers in server.requests if path.startswith('/ac'))
            assert all(headers.get('user-agent','').startswith('Metis/') and headers.get('accept-language')=='en-US' for _,_,headers in server.requests)
            # Disable via the TUI, persist that choice and stop all future requests.
            s.send(b'\x1b');s.wait_until(lambda:'Suggestions'not in s.screen_text(),label='address closed');s.send(b's');s.wait_for('Settings');s.send(b'\x1b[B'*5+b'\r');s.wait_for('Online search suggestions: false');s.send(b'\x1b\x0cdisabled')
            s.wait_for('Open / search · disabled');before=len(server.requests);time.sleep(.6);assert len(server.requests)==before
            assert 'search_suggestions = false'in config.read_text()
            s.send(b'\x1b');s.wait_until(lambda:'Suggestions'not in s.screen_text(),label='address closed');s.send(b'q');assert s.process.wait(timeout=5)==0
        finally:s.close()
    print('PASS: default opt-out, settings/persistence, debounce, Unicode/selection/search, stale isolation, no cookies, MIME/query/byte/redirect/deadline failures and recovery')
finally:server.shutdown();server.server_close()
