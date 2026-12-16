"""Script requests through the real broker: parallel, slow, stale, redirected, and a script-opened popup."""
import json
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

lock = threading.Lock()
running = peak = 0
lingering = [0, 0]
connections = set()
seen = []

XHR = '''function get(path,done){const x=new XMLHttpRequest();x.open('GET',path);
x.onload=()=>done(x.status+' '+x.responseText);x.onerror=()=>done('ERROR');x.ontimeout=()=>done('TIMEOUT');x.send();return x}
const out=document.getElementById('r');'''
PAGES = {
    '/parallel': '<p id=r>WAITING</p><script>' + XHR + '''let n=0;
        for(let i=0;i<8;i++)get('/hold/'+i,()=>{if(++n===8)out.textContent='ALL_DONE'})</script>''',
    # Longer than the former five-second limit for every script request.
    '/slow': '<p id=r>WAITING</p><script>' + XHR + "get('/sleep/7',text=>out.textContent='SLOW_'+text)</script>",
    '/stale': '<p id=r>WAITING</p><script>' + XHR + "get('/sleep/3',text=>out.textContent='OLD_'+text)</script>",
    '/fresh': '<p id=r>FRESH_WAITING</p><script>' + XHR + "get('/sleep/5',text=>out.textContent='NEW_'+text)</script>",
    '/redirects': '<p id=r>WAITING</p><script>' + XHR + '''get('/hop/3',a=>get('/hop/9',b=>get('/away',c=>
        out.textContent=['R',a,b,c].join('|'))))</script>''',
    '/scripts': '''<p id=r>WAITING</p><script>window.order=[];
        for(const [src,ordered] of [['/js/slow',false],['/js/fast',false],['/js/one',true],['/js/two',true]]){
          const s=document.createElement('script');s.src=src;if(ordered)s.async=false;
          s.onload=()=>{if(order.length===4)document.getElementById('r').textContent='ORDER_'+order.join('_')};
          document.head.append(s)}</script>''',
    '/popup': '<a id=open href="#">Open chat</a>' + '<p>filler</p>' * 60 + '''<chat-box id=box hidden></chat-box><script type=module>
        customElements.define('chat-box',class extends HTMLElement{
          connectedCallback(){this.addEventListener('show',async()=>{
            const {greeting}=await import('/js/greeting');
            this.innerHTML='<p>'+greeting+'</p><button id=close>Close chat</button>';
            this.hidden=false;document.getElementById('close').focus()})}});
        document.getElementById('open').addEventListener('click',event=>{event.preventDefault();
          document.getElementById('box').dispatchEvent(new Event('show'))});</script>''',
}


class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def reply(self, body, kind='text/plain', status=200, headers=()):
        body = body.encode()
        self.send_response(status)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass

    def do_GET(self):
        global running, peak
        path = self.path
        with lock:
            connections.add(self.client_address)
            seen.append((path, self.headers.get('Cookie') or ''))
        if path.startswith('/bounce/'):
            left = int(path[8:])
            then = f"setTimeout(()=>location.assign('/bounce/{left - 1}'),600)" if left else "get('/quick',text=>out.textContent='SETTLED_'+text)"
            self.reply('<p id=r>BOUNCING</p><script>' + XHR + (f"for(let i=0;i<8;i++)get('/linger/'+i,()=>{{}});" if left else '') + then + '</script>', 'text/html')
        elif path == '/quick':
            self.reply('quick')
        elif path.startswith('/linger/'):
            with lock:
                lingering[0] += 1
                lingering[1] = max(lingering)
            time.sleep(6)
            with lock:
                lingering[0] -= 1
            self.reply('late')
        elif path in PAGES:
            self.reply(PAGES[path], 'text/html', headers=[('Set-Cookie', 'visit=1; Path=/')])
        elif path.startswith('/hold/'):
            with lock:
                running += 1
                peak = max(peak, running)
            time.sleep(.4)
            with lock:
                running -= 1
            self.reply('held')
        elif path.startswith('/sleep/'):
            time.sleep(int(path[7:]))
            self.reply('answer' + path[7:])
        elif path.startswith('/hop/'):
            left = int(path[5:])
            if left:
                self.reply('', status=302, headers=[('Location', f'/hop/{left - 1}'), ('Set-Cookie', f'hop={left}; Path=/')])
            else:
                self.reply('landed')
        elif path == '/away':
            self.reply('', status=302, headers=[('Location', f'http://localhost:{server.server_port}/leak')])
        elif path == '/js/greeting':
            self.reply("export const greeting='HELLO_FROM_CHAT';", 'text/javascript')
        elif path.startswith('/js/'):
            name = path[4:]
            time.sleep({'slow': 2, 'one': .6}.get(name, 0))
            self.reply(f"order.push({json.dumps(name)})", 'text/javascript')
        else:
            self.reply('leaked' if path == '/leak' else 'missing', status=200 if path == '/leak' else 404)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'


def visit(session, path):
    session.send(('\x0c' + base + path + '\r').encode())
    session.wait_loaded(base + path)


with tempfile.TemporaryDirectory(prefix='metis-script-http-') as data:
    s = Session(data)
    try:
        s.wait_for('Create profile')
        s.send(b'http\r')
        s.wait_for('Welcome to Metis')
        visit(s, '/parallel')
        s.wait_for('ALL_DONE')
        assert 4 <= peak <= 8, f'{peak} transfers at once'
        # A slow answer is delivered, and the UI keeps responding until it comes.
        visit(s, '/slow')
        started = time.monotonic()
        s.send(b'\x1b[19~')
        s.wait_for('Page diagnostics', 2)
        assert time.monotonic() - started < 2, 'the UI waited for a script request'
        s.send(b'\x1b')
        s.wait_for('SLOW_200 answer7', 15)
        # An answer for a page that was left never reaches the next one.
        visit(s, '/stale')
        s.wait_for('WAITING')
        visit(s, '/fresh')
        s.wait_until(lambda: 'NEW_200 answer5' in s.screen_text(), 15, 'the new document gets its own answer')
        assert 'OLD_' not in s.screen_text(), s.screen_text()
        # Same-origin redirects carry cookies; loops and other origins fail.
        visit(s, '/redirects')
        s.wait_for('R|200 landed|ERROR|ERROR', 20)
        assert not [p for p, _ in seen if p == '/leak'], 'a cross-origin redirect was followed'
        assert any(p == '/hop/2' and 'hop=3' in cookie for p, cookie in seen), seen
        # Async scripts run as they arrive, async=false ones in document order.
        visit(s, '/scripts')
        s.wait_until(lambda: 'ORDER_' in s.screen_text(), 15, 'all dynamic scripts')
        order = s.screen_text().split('ORDER_')[1].split()[0].split('_')
        assert order.index('fast') < order.index('slow') and order.index('one') < order.index('two'), order
        assert len(connections) < len(seen) / 2, f'{len(connections)} connections for {len(seen)} requests'
        # A page that keeps navigating away cannot pile up abandoned transfers.
        s.send(('\x0c' + base + '/bounce/7\r').encode())
        s.wait_for('SETTLED_200 quick', 40)
        assert 8 < lingering[1] <= 32, lingering
        # A custom element opens after a lazy import(), and the view follows the focus to it.
        visit(s, '/popup')
        s.send(b'\t\r')
        s.wait_for('HELLO_FROM_CHAT')
        s.wait_for('Close chat')
    finally:
        s.close()
print('PASS: parallel, slow, stale, redirected and ordered script requests, connection reuse and a script-opened popup')
