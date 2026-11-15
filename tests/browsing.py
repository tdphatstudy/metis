"""Browser workflow test through a real PTY and a local HTTP fixture server."""
from urllib.parse import parse_qs
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import pathlib
import json
import tempfile
import threading
from startup import Session

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.identities.append((self.path,self.headers.get('User-Agent'),self.headers.get('Accept-Language')))
        page = (b'<title>First fixture</title><h1>Repository fixture</h1><a href="/next">Open file</a>'
                if self.path != '/next' else
                b'<title>Second fixture</title><pre>fn fixture() {\n    code_sample();\n}</pre>')
        if self.path == '/js':
            page = b"<p id='dynamic'>Before script</p><script>document.getElementById('dynamic').textContent='JavaScript fixture executed';</script>"
        elif self.path == '/loop':
            page = b"<p>Loop fixture survived</p><script>while(true){}</script>"
        mime='text/html; charset=utf-8'
        if self.path == '/external':
            page=b"<link rel='stylesheet' href='/style.css'><p class='hidden'>Hidden fixture secret</p><p id='external'>before</p><script src='/script.js'></script>"
        elif self.path == '/style.css':
            mime='text/css';page=b'.hidden { display: none; }'
        elif self.path == '/script.js':
            mime='application/javascript';page=b"document.getElementById('external').textContent='External script executed';"
        elif self.path == '/navigator':
            page=('''<p id="identity">Navigator pending</p><script>
                if(window.navigator!==navigator || clientInformation!==navigator || !(navigator instanceof Navigator))throw new Error('navigator object');
                if(navigator.userAgent!=='''+json.dumps(self.headers.get('User-Agent'))+''' || navigator.language!=='''+json.dumps(self.headers.get('Accept-Language'))+''')throw new Error('HTTP/JS identity mismatch');
                navigatorIdentitySeen=navigator.userAgent;
                </script><script src="/navigator.js"></script>''').encode()
        elif self.path == '/navigator.js':
            mime='application/javascript'
            page=('''if(navigatorIdentitySeen!=='''+json.dumps(self.headers.get('User-Agent'))+''' || navigator.languages.join(',')!=='''+json.dumps(self.headers.get('Accept-Language'))+''')throw new Error('subresource identity mismatch');
                document.getElementById('identity').textContent='Navigator HTTP identity verified '+navigator.userAgent+' '+navigator.language;''').encode()
        elif self.path == '/fragments':
            self.server.fragment_requests += 1
            page='''<!doctype html><style>
                #cards { display:grid;grid-template-columns:1fr 1fr;gap:2 }
                article { padding:1;background:#123456;color:#f0f8ff }
                </style><div id="cards"></div><p id="state">Fragment pending</p><script nonce="fragment-fixture">
                const cards=document.querySelector('body > #cards'),state=document.getElementById('state');
                const first=document.createElement('article'),second=document.createElement('article');
                first.setAttribute('data-kind','RESULT');second.setAttribute('data-kind','result');
                const action=document.createElement('a');action.setAttribute('href','/should-not-load');action.setAttribute('data-action','swap');action.textContent='Move fragment cards';
                first.append('Tiếng Việt 日本語 ',action);second.textContent='Second fragment card';
                const fragment=new DocumentFragment();fragment.append(first,second);cards.replaceChildren(fragment);
                if(fragment.hasChildNodes() || !action.isConnected || action.getRootNode()!==document)throw new Error('fragment transfer');
                try{cards.replaceChildren(cards);throw new Error('cycle accepted');}catch(error){if(!(error instanceof DOMException) || error.name!=='HierarchyRequestError')throw error;}
                if(cards.firstElementChild!==first)throw new Error('failed operation destroyed cards');
                if(cards.querySelectorAll(':scope > article[data-kind="result" i]:not([hidden])').length!==2 || document.querySelector('script[nonce]').getAttribute('nonce')!=='fragment-fixture')throw new Error('compound selector');
                try{cards.querySelector('article[');throw new Error('invalid selector accepted');}catch(error){if(!(error instanceof DOMException) || error.name!=='SyntaxError')throw error;}
                state.textContent='Fragment ready';let clicks=0;
                cards.querySelector('article > a[data-action=swap]').addEventListener('click',event=>{event.preventDefault();if(event.target.closest('article')!==first)throw new Error('closest article');const moved=document.createDocumentFragment();moved.append(second,first);cards.replaceChildren(moved);if(first.previousElementSibling!==second || moved.firstChild!==null || cards.querySelector('article:nth-child(2) a[data-action=swap]')!==action)throw new Error('move order/fresh selector');state.textContent='Fragment clicks '+(++clicks);});
                </script>'''.encode()
        elif self.path == '/csp':
            page=b"<p id='csp'>CSP intact</p><script>document.getElementById('csp').textContent='CSP broken'</script>"
        elif self.path == '/redirect':
            self.send_response(302);self.send_header('Location','/dir/index');self.end_headers();return
        elif self.path == '/dir/index':
            page=b"<p>Redirect landed</p><a href='file'>Relative file</a>"
        elif self.path == '/dir/file':
            page=b'<p>Relative redirect link resolved</p>'
        if self.path == '/setcookie':
            page=b'<p>Cookies initialized</p>'
        elif self.path == '/cookie':
            page=b'<p>Cookie verified</p>' if 'session_test=1' in self.headers.get('Cookie','') else b'<p>Cookie absent</p>'
        elif self.path == '/persist':
            page=b'<p>Persistent cookie verified</p>' if 'persistent_test=1' in self.headers.get('Cookie','') else b'<p>Persistent cookie absent</p>'
        if self.path == '/form':
            page=b"<h1>Login fixture</h1><form method='post' action='/submit'><input type='hidden' name='csrf' value='token'><input name='username' required><input type='password' name='password' required><button>Login</button></form>"
        if self.path == '/interactive':
            self.server.interactive_requests += 1
            page=b"""<p id='count'>Clicks 0</p><a id='advance' href='/should-not-load'>Advance</a><button id='increment'>Increment</button><p id='time'>Waiting</p><p id='interval'>Interval pending</p><script>
            let count=0;const increment=e=>{e.preventDefault();document.getElementById('count').textContent='Clicks '+(++count);};
            document.getElementById('advance').addEventListener('click',increment);document.getElementById('increment').addEventListener('click',increment);
            setTimeout(()=>document.getElementById('time').textContent='Delayed timer fired',200);
            let ticks=0;const interval=setInterval(()=>{if(++ticks===3){clearInterval(interval);document.getElementById('interval').textContent='Interval completed';}},60);
            </script>"""
        elif self.path == '/should-not-load':
            self.server.prevented_requests += 1
            page=b'<p>Default navigation was not prevented</p>'
        if self.path == '/script-form':
            page=b"""<p id='feedback'>No input yet</p><form id='live-form' action='/should-not-load' method='post'><input id='live-input' name='name'><button>Send</button></form><script>
            const field=document.getElementById('live-input');field.addEventListener('input',()=>document.getElementById('feedback').textContent='Input event '+field.value);
            document.getElementById('live-form').addEventListener('submit',event=>{event.preventDefault();document.getElementById('feedback').textContent='Submit prevented '+field.value;});
            </script>"""
        if self.path == '/strict-check':
            page=b'<p>Strict cookie present</p>' if 'strict_test=1' in self.headers.get('Cookie','') else b'<p>Strict cookie absent</p>'
        elif self.path == '/cross-link':
            page=f"<p>Cross-site link fixture</p><a href='http://127.0.0.1:{self.server.server_port}/strict-check'>Check strict cookie</a>".encode()
        elif self.path == '/setstrict':
            page=b'<p>Strict cookie initialized</p>'
        self.send_response(200)
        self.send_header('Content-Type',mime)
        if self.path == '/setstrict':self.send_header('Set-Cookie','strict_test=1; SameSite=Strict; Path=/')
        if self.path == '/setcookie':
            self.send_header('Set-Cookie','session_test=1; HttpOnly; SameSite=Lax; Path=/')
            self.send_header('Set-Cookie','persistent_test=1; Max-Age=3600; HttpOnly; SameSite=Lax; Path=/')
        if self.path == '/csp':
            self.send_header('Content-Security-Policy',"script-src 'none'")
        self.end_headers()
        self.wfile.write(page)
    def do_POST(self):
        length=int(self.headers.get('Content-Length',0))
        params=parse_qs(self.rfile.read(min(length,65536)).decode())
        valid=self.path=='/submit' and params=={'csrf':['token'],'username':['alice'],'password':['topsecret']} and self.headers.get('Origin')==f'http://127.0.0.1:{self.server.server_port}'
        self.send_response(200 if valid else 400)
        self.send_header('Content-Type','text/html')
        self.end_headers()
        self.wfile.write(b'<p>Form submission verified</p>' if valid else b'<p>Invalid form submission</p>')
    def log_message(self, *_):
        pass

server = ThreadingHTTPServer(('127.0.0.1',0),Handler)
server.interactive_requests=0
server.fragment_requests=0
server.identities=[]
server.prevented_requests=0
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-browser-') as data:
        session=Session(data)
        try:
            session.wait_for('Create profile')
            session.send(b'test\r')
            session.wait_for('Welcome to Metis')
            session.send(f'http://127.0.0.1:{server.server_port}/\r'.encode())
            session.wait_for('Repository fixture')
            session.send(b'\r')
            session.wait_for('code_sample();')
            session.send(b'\x1b[1;3D')  # Alt+Left
            session.wait_for('Repository fixture')
            session.send(b'\x1b[1;3C')  # Alt+Right
            session.wait_for('code_sample();')
            session.send(b'b')
            session.wait_for('Bookmark saved.')
            session.send(b'B')
            session.wait_for('Bookmarks')
            session.send(b'\x14')  # Ctrl+T
            session.wait_for('Welcome to Metis')
            session.send(b'\x17')  # Ctrl+W
            session.wait_for('Bookmarks')
            session.send(b's')
            session.wait_for('Settings')
            session.send(b'\r')
            session.wait_for('Edit setting')
            session.send(f'http://127.0.0.1:{server.server_port}/\r'.encode())
            session.wait_for('Settings saved')
            config=pathlib.Path(data,'config/metis/profiles/test/config.toml')
            assert config.exists() and 'homepage' in config.read_text()
            session.send(b'\x1b')
            session.wait_for('Bookmarks')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/js\r'.encode())
            session.wait_for('JavaScript fixture executed')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/loop\r'.encode())
            session.wait_for('Loop fixture survived')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/external\r'.encode())
            session.wait_for('External script executed')
            assert 'Hidden fixture secret' not in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/navigator\r'.encode())
            session.wait_for('Navigator HTTP identity verified Metis/')
            assert 'en-US' in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/fragments\r'.encode())
            session.wait_for('Fragment ready')
            session.wait_for('Tiếng Việt 日本語')
            session.wait_for('Second fragment card')
            session.send(b'\r');session.wait_for('Fragment clicks 1')
            session.send(b'\r');session.wait_for('Fragment clicks 2')
            assert server.fragment_requests==1 and server.prevented_requests==0
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/csp\r'.encode())
            session.wait_for('CSP intact')
            assert 'CSP broken' not in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/redirect\r'.encode())
            session.wait_for('Redirect landed')
            session.send(b'\r')
            session.wait_for('Relative redirect link resolved')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/interactive\r'.encode())
            session.wait_for('Clicks 0')
            session.send(b'\r')
            session.wait_for('Clicks 1')
            session.send(b'\r')
            session.wait_for('Clicks 2')
            session.wait_for('Delayed timer fired')
            session.wait_for('Interval completed')
            assert server.prevented_requests==0
            import fcntl, termios, struct, signal
            fcntl.ioctl(session.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,80,0,0))
            session.process.send_signal(signal.SIGWINCH)
            session.send(b'\t\rg')
            session.wait_for('Clicks 3')
            assert server.interactive_requests==1
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/script-form\r'.encode())
            session.wait_for('No input yet')
            session.send(b'\r')
            session.wait_for('Form 1/1')
            session.send(b'\ralice\r\x1b')
            session.wait_for('Input event alice')
            session.send(b'\r')
            session.wait_for('Form 1/1')
            session.send(b'\x1b[B\r')
            session.wait_for('Submit prevented alice')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/form\r'.encode())
            session.wait_for('Login fixture')
            session.send(b'\r')
            session.wait_for('Form 1/1')
            session.send(b'\ralice\r\x1b[B\r')
            session.wait_for('password')
            session.send(b'topsecret')
            # The form must not echo the password as plaintext.
            session.wait_for('*********')
            assert 'topsecret' not in session.screen_text()
            session.send(b'\r\x1b[B\r')
            session.wait_for('Form submission verified')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/setstrict\r'.encode())
            session.wait_for('Strict cookie initialized')
            session.send(f'\x0chttp://localhost:{server.server_port}/cross-link\r'.encode())
            session.wait_for('Cross-site link fixture')
            session.send(b'\r')
            session.wait_for('Strict cookie absent')
            session.send(f'\x0chttp://localhost:{server.server_port}/cross-link\r'.encode())
            session.wait_for('Cross-site link fixture')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/strict-check\r'.encode())
            session.wait_for('Strict cookie present')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/setcookie\r'.encode())
            session.wait_for('Cookies initialized')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/cookie\r'.encode())
            session.wait_for('Cookie verified')
            isolated=Session(data)
            try:
                isolated.wait_for('Profiles')
                isolated.send(b'n')
                isolated.wait_for('Create profile')
                isolated.send(b'isolated\r')
                isolated.wait_for('Welcome to Metis')
                isolated.send(f'http://127.0.0.1:{server.server_port}/cookie\r'.encode())
                isolated.wait_for('Cookie absent')
                isolated.send(b'q')
                assert isolated.process.wait(timeout=5)==0
            finally:
                isolated.close()
            session.send(b'q')
            assert session.process.wait(timeout=5)==0
            assert pathlib.Path(data,'metis/test/browser.sqlite').exists()
            identities={(ua,language)for _,ua,language in server.identities}
            assert len(identities)==1 and next(iter(identities))[0].startswith('Metis/') and next(iter(identities))[1]=='en-US',identities
            reopened=Session(data)
            try:
                reopened.wait_for('Profiles')
                reopened.send(b'\x1b[B\r')
                reopened.wait_for('Repository fixture')
                reopened.send(f'\x0chttp://127.0.0.1:{server.server_port}/persist\r'.encode())
                reopened.wait_for('Persistent cookie verified')
                reopened.send(f'\x0chttp://127.0.0.1:{server.server_port}/cookie\r'.encode())
                reopened.wait_for('Cookie absent')
                reopened.send(b'q')
                assert reopened.process.wait(timeout=5)==0
            finally:
                reopened.close()
        finally:
            session.close()
finally:
    server.shutdown()
    server.server_close()
print('PASS: domain navigation, link, code, back/forward, bookmarks, tabs, settings, sandboxed JavaScript, hostile script fallback, external resources, HTTP/Navigator identity, fragment-built multilingual cards/moves/listeners/invalid cycles, CSP, redirects, cookie persistence/isolation, POST form, live click/input/submit/preventDefault/timers/resize, close')
