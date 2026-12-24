"""Sign-in across two sites: script-sent forms, cross-site POST and redirects, and their limits."""
import tempfile
import threading
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

seen = []
credentials = {}


class Handler(BaseHTTPRequestHandler):
    def reply(self, body, status=200, headers=()):
        body = body.encode()
        self.send_response(status)
        self.send_header('Content-Type', 'text/html')
        for name, value in headers:
            self.send_header(name, value)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_OPTIONS(self):
        seen.append(('OPTIONS', self.path, self.headers.get('Access-Control-Request-Method'), self.headers.get('Origin'), self.headers.get('Cookie') or ''))
        self.send_response(204)
        self.send_header('Access-Control-Allow-Origin', self.headers.get('Origin'))
        if self.path == '/write-allowed':
            self.send_header('Access-Control-Allow-Methods', 'DELETE')
            self.send_header('Access-Control-Allow-Headers', 'authorization')
        elif self.path == '/write-denied-method':
            self.send_header('Access-Control-Allow-Methods', 'GET')
        elif self.path == '/write-denied-header':
            self.send_header('Access-Control-Allow-Methods', 'DELETE')
            self.send_header('Access-Control-Allow-Headers', '*')
        elif self.path != '/api-unprepared':
            self.send_header('Access-Control-Allow-Headers', 'content-type')
        self.end_headers()

    def answer(self):
        data = self.rfile.read(int(self.headers.get('Content-Length') or 0)).decode()
        form = dict(urllib.parse.parse_qsl(data))
        path = urllib.parse.urlsplit(self.path).path
        seen.append((self.command, path, form, self.headers.get('Origin'), self.headers.get('Cookie') or ''))
        auto = "<form method=post action='%s'><input type=hidden name=%s value=%s></form><script>document.forms[0].submit()</script>"
        if path == '/app':
            self.reply('<h1>App</h1>' + auto % (idp + '/sso', 'request', 'r1'), headers=[('Set-Cookie', 'lax=1; Path=/; SameSite=Lax')])
        elif path == '/sso':
            self.reply("<h1>Identity</h1><form method=post action='/check'><input name=user><button>Sign in</button></form>", headers=[('Set-Cookie', 'idp=1; Path=/')])
        elif path == '/check':
            # The answer leaves this site although the form was sent to it.
            self.reply('', 302, [('Location', f"{app}/return?user={form['user']}")])
        elif path == '/return':
            self.reply('<h1>Returning</h1>' + auto % (idp + '/token', 'code', 'c1'))
        elif path == '/token':
            self.reply('<h1>Token</h1>' + auto % (app + '/acs', 'assertion', 'ann'))
        elif path == '/acs':
            self.reply('', 303, [('Location', '/home'), ('Set-Cookie', 'sid=ann; HttpOnly; Path=/')])
        elif path == '/home':
            self.reply('<h1>Home</h1><p>Signed in: ' + ('yes' if 'sid=ann' in (self.headers.get('Cookie') or '') else 'no') + '</p>')
        elif path == '/kept':
            self.reply('', 307, [('Location', idp + '/collect')])
        elif path == '/collect':
            self.reply(f"<h1>Collected {form.get('request')} from {self.headers.get('Origin')}</h1>")
        elif path == '/keep':
            self.reply('<h1>Keep</h1>' + auto % ('/kept', 'request', 'r2'))
        elif path == '/strict':
            self.reply('<h1>Strict stays</h1>' + auto % (idp + '/forbidden', 'request', 'r3'), headers=[('Content-Security-Policy', "form-action 'self'")])
        elif path == '/strict-redirect':
            self.reply('<h1>Strict stays too</h1>' + auto % ('/kept', 'request', 'r4'), headers=[('Content-Security-Policy', "form-action 'self'")])
        elif path == '/spa':
            self.reply("""<h1>Single page</h1><p id=o>waiting</p><script>(async()=>{
                const out=[],post=async(path,options)=>{try{return (await fetch('%s'+path,{method:'POST',...options})).json()}catch(e){return e.name}};
                out.push((await post('/api-token',{body:new URLSearchParams({code:'c9'})})).got);
                const json={headers:{'Content-Type':'application/json'},body:'{"q":1}'};
                out.push((await post('/api-json',json)).got);
                out.push(await post('/api-unprepared',json));
                out.push(await post('/api-silent',{body:'plain'}));
                const x=new XMLHttpRequest();x.open('POST','%s/api-xhr');x.onload=()=>{out.push(JSON.parse(x.responseText).got);document.getElementById('o').textContent=out.join(' / ')};x.send('x=1');
                })()</script>""" % (idp, idp))
        elif path == '/writes':
            self.reply(
                "<p id=o>waiting</p><script>(async()=>{"
                "const auth={Authorization:'Bearer fixture'};"
                "const put=await fetch('/write-put',{method:'PUT',headers:auth,body:'one'});"
                "const patch=await new Promise(done=>{const x=new XMLHttpRequest();"
                "x.open('PATCH','/write-patch');x.onload=()=>done(x.responseText);"
                "x.onerror=()=>done('error');x.send('two')});"
                "const del=async (path,headers)=>{try{return await (await fetch("
                f"'{idp}'+path,{{method:'DELETE',headers}})).text()"
                "}catch(e){return e.name}};"
                "const result=[await put.text(),patch,await del('/write-allowed',auth),"
                "await del('/write-denied-method'),await del('/write-denied-header',auth)];"
                "document.getElementById('o').textContent=result.join(' / ')})()</script>"
            )
        elif path.startswith('/write-'):
            credentials[path] = (self.headers.get('Authorization'), data)
            self.reply(self.command, headers=[('Access-Control-Allow-Origin', '*')])
        elif path.startswith('/api-'):
            self.send_response(200)
            if path != '/api-silent':
                self.send_header('Access-Control-Allow-Origin', '*')
            body = ('{"got":"%s"}' % data.replace('"', "'")).encode()
            self.send_header('Content-Type', 'application/json'); self.send_header('Content-Length', str(len(body))); self.end_headers()
            self.wfile.write(body)
        elif path == '/loop':
            self.reply('<h1>Looping</h1>' + auto % ('/loop', 'again', '1'))
        else:
            self.reply('<h1>other</h1>')

    do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = answer

    def log_message(self, *_):
        pass


servers = [ThreadingHTTPServer(('127.0.0.1', 0), Handler) for _ in range(2)]
for server in servers:
    threading.Thread(target=server.serve_forever, daemon=True).start()
app = f'http://127.0.0.1:{servers[0].server_port}'
idp = f'http://localhost:{servers[1].server_port}'


def requests(path):
    return [entry for entry in seen if entry[1] == path]


try:
    with tempfile.TemporaryDirectory(prefix='metis-sso-') as data:
        session = Session(data, extra_args=['--profile', 'sso', app + '/app'])
        try:
            session.wait_for('Identity', timeout=20)
            method, _, form, origin, cookie = requests('/sso')[0]
            assert (method, form, origin, cookie) == ('POST', {'request': 'r1'}, app, ''), requests('/sso')
            session.send(b'\t'); session.wait_for('Sign in')
            session.send(b'1\r'); session.wait_for('Form 1/1')
            session.send(b'\rann\r\x1b[B\r')
            session.wait_for('Signed in: yes', timeout=20)
            assert requests('/check')[0][2] == {'user': 'ann'} and 'idp=1' in requests('/check')[0][4]
            # A Lax cookie does not travel with the cross-site POST back.
            assert requests('/acs')[0][2:] == ({'assertion': 'ann'}, idp, ''), requests('/acs')

            # Requests from scripts: simple ones go out, others only after permission, never with cookies.
            session.send(f'\x0c{app}/spa\r'.encode()); session.wait_for("code=c9 / {'q':1} / TypeError / TypeError / x=1", timeout=20)
            api = [entry for entry in seen if entry[1].startswith('/api-')]
            assert [entry[:2] for entry in api] == [('POST', '/api-token'), ('OPTIONS', '/api-json'), ('POST', '/api-json'),
                                                    ('OPTIONS', '/api-unprepared'), ('POST', '/api-silent'), ('POST', '/api-xhr')], api
            assert all(entry[3] == app and not entry[4] for entry in api), api

            session.send(f'\x0c{app}/writes\r'.encode())
            session.wait_for('PUT / PATCH / DELETE / TypeError / TypeError', timeout=20)
            assert credentials == {
                '/write-put': ('Bearer fixture', 'one'),
                '/write-patch': (None, 'two'),
                '/write-allowed': ('Bearer fixture', ''),
            }, credentials
            assert [entry[0] for entry in requests('/write-allowed')] == ['OPTIONS', 'DELETE']
            assert [entry[0] for entry in requests('/write-denied-method')] == ['OPTIONS']
            assert [entry[0] for entry in requests('/write-denied-header')] == ['OPTIONS']
            assert all(not entry[4] for entry in requests('/write-allowed'))

            # A body kept across sites no longer claims its first origin.
            session.send(f'\x0c{app}/keep\r'.encode()); session.wait_for('Collected r2 from null', timeout=20)
            for path, text in (('/strict', 'Strict stays'), ('/strict-redirect', 'Strict stays too')):
                before = len(requests('/collect'))
                session.send(f'\x0c{app}{path}\r'.encode()); session.wait_loaded(app + path); session.wait_for(text)
                session.wait_for('Navigation blocked'); session.send(b'\x1b[19~'); session.wait_for('Page diagnostics'); session.send(b'\x1b')
                session.wait_until(lambda: 'Page diagnostics' not in session.screen_text(), label='diagnostics closed')
                assert len(requests('/collect')) == before
            assert not requests('/forbidden')
            session.send(f'\x0c{app}/loop\r'.encode()); session.wait_loaded(app + '/loop')
            session.wait_for('Automatic navigation limit exceeded', timeout=20)
            session.send(b'\x1b[19~'); session.wait_for('Page diagnostics')
            assert len(requests('/loop')) <= 11, len(requests('/loop'))
            session.send(b'\x1b')
            session.wait_until(lambda: 'Page diagnostics' not in session.screen_text(), label='diagnostics closed')
            session.send(b'q'); session.wait_exit()
        finally:
            session.close()
finally:
    for server in servers:
        server.shutdown()
print('PASS: cross-site sign-in forms, redirects, cookies, form-action and loops')
