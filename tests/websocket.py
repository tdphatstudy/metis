"""WebSockets of page scripts: messages, cookies, closing, refusals, limits and tab switches."""
import base64
import hashlib
import os
import socket
import struct
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

handshakes, received, ended = [], [], []


def frame(opcode, data, final=True):
    size = len(data)
    head = bytes([(128 if final else 0) | opcode])
    if size < 126:
        head += bytes([size])
    elif size < 65536:
        head += b'\x7e' + struct.pack('>H', size)
    else:
        head += b'\x7f' + struct.pack('>Q', size)
    return head + data


class Handler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def page(self, body, headers=()):
        body = body.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html')
        for name, value in headers:
            self.send_header(name, value)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def message(self):
        head = self.rfile.read(2)
        if len(head) < 2:
            return None, b''
        assert head[1] & 128, 'client frames are masked'
        size = head[1] & 127
        if size == 126:
            size = struct.unpack('>H', self.rfile.read(2))[0]
        elif size == 127:
            size = struct.unpack('>Q', self.rfile.read(8))[0]
        mask, data = self.rfile.read(4), self.rfile.read(size)
        return head[0] & 15, bytes(byte ^ mask[i % 4] for i, byte in enumerate(data))

    def do_GET(self):
        path = self.path
        if self.headers.get('Upgrade', '').lower() != 'websocket':
            return self.page(pages[path], [('Set-Cookie', 'sid=7; HttpOnly; Path=/')] + extra.get(path, []))
        handshakes.append((path, self.headers.get('Origin'), self.headers.get('Cookie') or '', self.headers.get('Sec-WebSocket-Protocol')))
        if path == '/refused':
            self.send_response(403); self.send_header('Content-Length', '0'); self.end_headers()
            return
        accept = base64.b64encode(hashlib.sha1((self.headers['Sec-WebSocket-Key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
        self.send_response(101)
        for name, value in (('Upgrade', 'websocket'), ('Connection', 'Upgrade'), ('Sec-WebSocket-Accept', accept)):
            self.send_header(name, value)
        if self.headers.get('Sec-WebSocket-Protocol'):
            self.send_header('Sec-WebSocket-Protocol', 'chat.v2')
        self.end_headers()
        self.close_connection = True
        if path == '/drop':
            return
        if path == '/huge':
            self.wfile.write(frame(1, b'x' * 1_048_577))
        if path == '/flood':
            for number in range(3000):
                self.wfile.write(frame(1, str(number).encode()))
        self.wfile.write(frame(9, b'ping'))
        closing = False
        while True:
            try:
                opcode, data = self.message()
            except OSError:
                opcode, data = None, b''
            if opcode is None:
                ended.append(path)
                return
            received.append((path, opcode, data))
            if opcode == 8:
                if not closing:
                    self.wfile.write(frame(8, data))
                ended.append(path)
                return
            if opcode == 1 and data == b'bye':
                closing = True
                self.wfile.write(frame(8, struct.pack('>H', 4001) + b'finished'))
            elif opcode == 1:
                # In two fragments, which the page must see as one message.
                self.wfile.write(frame(1, b'echo ', False) + frame(0, data))
            elif opcode == 2:
                self.wfile.write(frame(2, data[::-1]))

    def log_message(self, *_):
        pass


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def handle_error(self, *_):
        pass


servers = [Server(('127.0.0.1', 0), Handler) for _ in range(2)]
for server in servers:
    threading.Thread(target=server.serve_forever, daemon=True).start()
port, other = (server.server_port for server in servers)
site = f'http://127.0.0.1:{port}'
SHOW = "<p id=o>waiting</p><script>const say=t=>{document.getElementById('o').textContent+=' | '+t;};"
pages = {
    '/chat': '<h1>Chat</h1><button id=b>Say bye</button>' + SHOW + """
      const s=new WebSocket('/echo',['chat.v1','chat.v2']);say(s.url.startsWith('ws://')+','+s.readyState);
      try{s.send('early')}catch(e){say(e.name)}
      s.onopen=()=>{say('open '+s.protocol);s.send('h\\u00e9llo');};
      s.onmessage=e=>{
        if(typeof e.data==='string'){say(e.data);if(e.data.startsWith('echo h')){s.binaryType='arraybuffer';s.send(new Uint8Array([1,2,250]));}}
        else say('bytes '+[...new Uint8Array(e.data)].join()+' '+(e.origin===location.origin.replace('http','ws')));};
      s.onclose=e=>say('closed '+[e.code,e.reason,e.wasClean,s.readyState].join());
      s.onerror=()=>say('unexpected error');
      document.getElementById('b').onclick=()=>s.send('bye');</script>""",
    '/close': '<h1>Close</h1>' + SHOW + """
      const s=new WebSocket('/echo');s.onopen=()=>{try{s.close(1001)}catch(e){say(e.name)}s.close(3005,'done');say('state '+s.readyState);};
      s.onclose=e=>say('closed '+[e.code,e.reason,e.wasClean].join());</script>""",
    '/bad': '<h1>Bad</h1>' + SHOW + f"""
      for(const url of ['ftp://x/','http://[bad'])try{{new WebSocket(url);say('made')}}catch(e){{say(e.name)}}
      for(const [name,url] of [['refused','/refused'],['drop','/drop'],['huge','/huge'],['closedport','ws://127.0.0.1:1/']]){{
        const s=new WebSocket(url);let errors=0;s.onerror=()=>errors++;s.onclose=e=>say(name+' '+[e.code,e.wasClean,errors].join());}}</script>""",
    '/csp': '<h1>Policy</h1>' + SHOW + f"""
      const own=new WebSocket('/echo');own.onopen=()=>say('own open');
      const s=new WebSocket('ws://127.0.0.1:{other}/echo');s.onclose=e=>say('other '+e.code);</script>""",
    '/cross': '<h1>Cross</h1>' + SHOW + f"""
      const s=new WebSocket('ws://127.0.0.1:{other}/echo');s.onopen=()=>say('cross open');</script>""",
    '/many': '<h1>Many</h1>' + SHOW + """
      let refused='';const all=[];for(let i=0;i<12;i++)try{all.push(new WebSocket('/echo'))}catch(e){refused+=e.name[0]}
      let n=0;for(const s of all)s.onopen=()=>{if(++n===all.length)say('opened '+n+' '+refused)};</script>""",
    '/flood-page': '<h1>Flood</h1>' + SHOW + """
      let next=0,wrong=0;const s=new WebSocket('/flood');s.onmessage=e=>{if(+e.data!==next++)wrong++;if(next===3000)say('all '+next+' wrong '+wrong);};</script>""",
    '/plain': '<h1>Plain page</h1><script>setInterval(()=>{},1000)</script>',
}
extra = {'/csp': [('Content-Security-Policy', "connect-src 'self'")]}


def until(check, label, timeout=10):
    limit = time.monotonic() + timeout
    while not check():
        assert time.monotonic() < limit, (label, handshakes[-4:], received[-4:], ended[-4:])
        time.sleep(.05)


try:
    with tempfile.TemporaryDirectory(prefix='metis-websocket-') as data:
        # A slow or dead socket must never hold up the terminal.
        for name in ('http_proxy', 'HTTP_PROXY', 'all_proxy', 'ALL_PROXY'):
            os.environ.pop(name, None)
        session = Session(data, extra_args=['--profile', 'sockets', site + '/chat'])

        def visit(path, *texts):
            session.send(f'\x0c{site}{path}\r'.encode()); session.wait_loaded(site + path)
            for text in texts:
                session.wait_for(text, timeout=20)

        def diagnostics(*texts):
            session.send(b'\x1b[19~'); session.wait_for('Page diagnostics')
            for text in texts:
                session.wait_for(text)
            session.send(b'\x1b')
            session.wait_until(lambda: 'Page diagnostics' not in session.screen_text(), label='diagnostics closed')

        try:
            session.wait_for('bytes 250,2,1 true', timeout=20)
            for text in ('true,0', 'InvalidStateError', 'open chat.v2', 'echo h\u00e9llo'):
                session.wait_for(text)
            assert handshakes[0] == ('/echo', site, 'sid=7', 'chat.v1, chat.v2'), handshakes
            assert ('/echo', 10, b'ping') in received, received
            session.send(b'\t\r'); session.wait_for('closed 4001,finished,true,3')
            assert 'unexpected' not in session.screen_text()

            visit('/close', 'InvalidAccessError', 'state 2', 'closed 3005,done,true')
            assert received[-1] == ('/echo', 8, struct.pack('>H', 3005) + b'done'), received[-1]
            visit('/bad', 'SyntaxError | SyntaxError', 'refused 1006,false,1', 'drop 1006,false,1', 'huge 1006,false,1', 'closedport 1006,false,1')
            diagnostics('WebSocket: the server answered 403')

            count = len(handshakes)
            visit('/csp', 'own open', 'other 1006')
            assert len(handshakes) == count + 1
            diagnostics("blocked by the page's security policy")
            # Leaving the page ends its connection.
            count = len(ended)
            visit('/cross', 'cross open')
            until(lambda: len(ended) > count, 'socket of the left page')
            # Cookies ignore ports, but Metis sends them to the page's own origin only.
            assert handshakes[-1] == ('/echo', site, '', None), handshakes[-1]
            visit('/many', 'opened 8 QQQQ')
            visit('/flood-page', 'all 3000 wrong 0')

            # Another tab takes over the worker. The page is told when it is shown again.
            visit('/chat', 'bytes 250,2,1 true')
            session.send(b'\x14'); session.send(f'\x0c{site}/plain\r'.encode()); session.wait_for('Plain page')
            session.send(b'\x1b[17;2~'); session.wait_for('closed 1006,,false,3', timeout=20)
            session.send(b'q'); session.wait_exit()
        finally:
            session.close()
finally:
    for server in servers:
        server.shutdown()
print('PASS: WebSocket messages, cookies, closing, refusals, limits and tab switches')
