"""What a page's requests say about themselves, and what it learns: headers, redirects, no-cors."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

lock = threading.Lock()
seen = []

SCRIPT = '''<p id=r>WAITING</p><script>(async()=>{
const out=[],cross='http://localhost:'+location.port;
const step=async(name,run)=>{let text;try{text=await run()}catch(error){text=error.name}out.push(name+'='+text)};
const told=r=>[r.status,r.type,r.ok,r.url===''].join('/');
await step('own',async()=>(await fetch('/own',{headers:{RSC:'1','Next-Url':'/a','If-None-Match':'"v1"',Cookie:'forged=1',Host:'evil.invalid',Origin:'http://evil.invalid',Referer:'http://evil.invalid/','User-Agent':'Forged','Sec-Fetch-Site':'none','Proxy-Authorization':'x','X-HTTP-Method-Override':'DELETE'}})).text());
await step('denied',()=>fetch(cross+'/denied',{headers:{RSC:'1'}}).then(r=>r.text()));
await step('granted',()=>fetch(cross+'/granted',{headers:{RSC:'1'}}).then(r=>r.text()));
await step('follow',()=>fetch('/moved').then(r=>r.redirected+'/'+r.status));
await step('error',()=>fetch('/moved?error',{redirect:'error'}).then(told));
await step('manual',()=>fetch('/moved?manual',{redirect:'manual'}).then(told));
await step('still',()=>fetch('/own?still',{redirect:'error'}).then(told));
await step('opaque',()=>fetch(cross+'/opaque',{mode:'no-cors',headers:{RSC:'1',Accept:'text/x'}}).then(async r=>told(r)+'/'+(await r.text()).length+'/'+[...r.headers].length));
await step('beacon',()=>fetch(cross+'/beacon',{mode:'no-cors',method:'POST',body:'hello',keepalive:true}).then(told));
await step('head',()=>fetch('/packed',{method:'HEAD'}).then(async r=>[r.status,r.headers.get('content-type'),(await r.text()).length].join('/')));
await step('put',()=>fetch(cross+'/put',{mode:'no-cors',method:'PUT'}).then(told));
await step('cors',()=>fetch(cross+'/opaque?read').then(r=>r.text()));
const q=new Request('/own',{cache:'no-store',keepalive:true,mode:'same-origin'});
out.push('request='+[q.cache,q.keepalive,q.mode,q.redirect,q.destination===''].join('/'));
document.getElementById('r').textContent=out.join(' ')+' END';})()</script>'''


class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def reply(self, body='', kind='text/plain', status=200, headers=()):
        body = body.encode()
        self.send_response(status)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        if self.command != 'HEAD':
            self.wfile.write(body)

    def note(self):
        length = int(self.headers.get('Content-Length') or 0)
        body = self.rfile.read(length)
        with lock:
            seen.append((self.command, self.path, {k.lower(): v for k, v in self.headers.items()}, body))

    def do_GET(self):
        self.note()
        path = self.path.split('?')[0]
        if path == '/':
            self.reply(SCRIPT, 'text/html', headers=[('Set-Cookie', 'visit=1; Path=/')])
        elif path == '/moved':
            self.reply(status=302, headers=[('Location', '/landed')])
        elif path == '/granted':
            self.reply('yes', headers=[('Access-Control-Allow-Origin', '*')])
        else:
            self.reply(path[1:])

    do_POST = do_PUT = do_GET

    def do_HEAD(self):
        self.note()
        self.send_response(200)
        self.send_header('Content-Type', 'text/javascript')
        self.send_header('Content-Encoding', 'gzip')
        self.send_header('Content-Length', '512')
        self.end_headers()

    def do_OPTIONS(self):
        self.note()
        grant = [('Access-Control-Allow-Origin', '*'), ('Access-Control-Allow-Headers', 'rsc')]
        self.reply(headers=grant if self.path == '/granted' else ())

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}/'


def asked(path, method='GET'):
    return [entry for entry in seen if entry[0] == method and entry[1] == path]


with tempfile.TemporaryDirectory(prefix='metis-fetch-modes-') as data:
    s = Session(data)
    try:
        s.wait_for('Create profile')
        s.send(b'fetch\r')
        s.wait_for('Welcome to Metis')
        s.send(('\x0c' + base + '\r').encode())
        s.wait_for('END', 30)
        text = ' '.join(s.screen_text().split())
        for expected in (
            'own=own ', 'denied=TypeError', 'granted=yes', 'follow=true/200', 'error=TypeError',
            'manual=0/opaqueredirect/false/true', 'still=200/basic/true/false',
            'opaque=0/opaque/false/true/0/0', 'beacon=0/opaque/false/true', 'put=TypeError',
            'head=200/text/javascript/0',
            'cors=TypeError', 'request=no-store/true/same-origin/follow/true',
        ):
            assert expected.replace(' ', '') in text.replace(' ', ''), (expected, text)
    finally:
        s.close()

# The page's own headers arrive; those that belong to the browser are Metis's.
[(_, _, headers, _)] = asked('/own')
assert headers['rsc'] == '1' and headers['next-url'] == '/a' and headers['if-none-match'] == '"v1"', headers
assert headers['cookie'] == 'visit=1' and headers['host'] == f'127.0.0.1:{server.server_port}', headers
assert 'Metis' in headers['user-agent'] and 'evil' not in str(headers) and 'Forged' not in str(headers), headers
assert not {'proxy-authorization', 'x-http-method-override', 'sec-fetch-site'} & set(headers), headers
# Another origin is asked first, and its refusal stops the request.
assert asked('/denied', 'OPTIONS') and not asked('/denied'), seen
assert asked('/granted', 'OPTIONS') and asked('/granted')[0][2]['rsc'] == '1', seen
# Only the request that asked to follow the redirect reached its end.
assert len(asked('/landed')) == 1, seen
# Without asking, no more is sent than a form could send, and never cookies.
[(_, _, headers, _)] = asked('/opaque')
assert 'rsc' not in headers and 'cookie' not in headers and not asked('/opaque', 'OPTIONS'), headers
[(_, _, headers, body)] = asked('/beacon', 'POST')
assert body == b'hello' and 'cookie' not in headers and headers['origin'] == base[:-1], headers
assert not asked('/put', 'PUT') and not asked('/put', 'OPTIONS'), seen
print('fetch modes OK')
