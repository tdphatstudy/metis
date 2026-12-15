"""CSS border geometry/colors through the real sandbox, protocol and terminal."""
import fcntl
import re
import signal
import struct
import tempfile
import termios
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

PAGE = '''<!doctype html><title>Border fixture</title><style>
    :root { --edge:red }
    #cards { display:grid;grid-template-columns:1fr 1fr;gap:2ch }
    article { display:block;padding:1ch;border:1ch solid var(--edge);background:#112233;color:white }
    #second { border-style:double }
    #cards > article[data-card="a&b"] { border-color:blue }
    @media (max-width:80ch) { #cards { grid-template-columns:1fr } }
    </style><div id="cards"><article><a id="change" href="/forbidden">Paint frame</a><br>Tiếng Việt 日本語</article><article id="second" data-card="a&amp;b">Second card</article></div>
    <p id="count">Frame clicks 0</p><script>
    let count=0;document.getElementById('change').addEventListener('click',event=>{
        event.preventDefault();
        const style=document.documentElement.style;
        if(style!==document.documentElement.style || !(style instanceof CSSStyleDeclaration))throw new Error('live style identity');
        style.cssText='--edge:red !important;--keep:7';
        style.setProperty('--edge','lime','important');
        if(style.getPropertyValue('--edge')!=='lime' || style.getPropertyPriority('--edge')!=='important')throw new Error('style priority');
        style.removeProperty('--keep');
        if(style.length!==1 || style.item(0)!=='--edge')throw new Error('style enumeration/removal');
        document.getElementById('count').textContent='Frame clicks '+(++count);
    });</script>'''.encode()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        body = PAGE
        if self.path == '/denied':
            body = b'<style>div{border:solid red}</style><div>Style policy kept border absent</div>'
        elif self.path == '/transparent':
            body = b'<div style="border:1ch solid transparent;background:#123456;padding:1ch">Transparent frame content</div>'
        elif self.path == '/overflow':
            body = '<pre style="width:14ch;border:solid red">code_0123_世界_0123456789_tail</pre>'.encode()
        elif self.path == '/visibility':
            body = b'''<div style="visibility:hidden;border:solid red;background:blue;padding:1ch">Hidden parent text<a href="/forbidden">Hidden link</a><div style="visibility:visible;border:solid green">Visible child</div></div><a href="/public">Public link</a>'''
        elif self.path == '/too-many':
            body = b'<div style="border:solid"></div>' * 10_001
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        if self.path == '/denied':
            self.send_header('Content-Security-Policy', "style-src 'none'")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def body(session, width=110):
    return [line[:width] for line in session.screen_lines()[4:28]]


def resize(session, width):
    fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', 30, width, 0, 0))
    session.process.send_signal(signal.SIGWINCH)


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    for terminal, no_color in [('xterm-direct', False), ('vt100', False), ('xterm-direct', True), ('linux', False)]:
        with tempfile.TemporaryDirectory(prefix='metis-borders-') as data:
            session = Session(data, term=terminal, no_color=no_color)
            try:
                session.wait_for('Create profile'); session.send(b'border\r'); session.wait_for('Welcome to Metis')
                start = server.requests.count('/')
                session.send(('\x0c' + base + '/\r').encode())
                session.wait_for('Frame clicks 0')
                session.wait_until(lambda: any('Paint frame' in line and 'Second card' in line for line in body(session)), label='bordered cards in two columns')
                ascii_mode = no_color or terminal in ('vt100', 'linux')
                if ascii_mode:
                    assert '+' in '\n'.join(body(session))
                    assert not any(char in '\n'.join(body(session)) for char in '┌┐└┘╔╗╚╝═║')
                else:
                    session.wait_until(lambda: '┌' in '\n'.join(body(session)) and '╔' in '\n'.join(body(session)), label='solid and double border glyphs')
                    assert b'38;2;255;0;0' in session.screen_bytes
                    assert b'38;2;0;0;255' in session.screen_bytes
                session.send(b'\r'); session.wait_for('Frame clicks 1')
                if not ascii_mode:
                    session.wait_until(lambda: b'38;2;0;255;0' in session.output, label='live border variable recolored')
                resize(session, 70)
                session.wait_until(lambda: next((i for i, line in enumerate(body(session, 70)) if 'Tiếng Việt 日本語' in line), 100) < next((i for i, line in enumerate(body(session, 70)) if 'Second card' in line), -1), label='bordered cards reflowed into one column')
                session.send(b'\r'); session.wait_for('Frame clicks 2')
                resize(session, 110)
                session.wait_until(lambda: any('Paint frame' in line and 'Second card' in line for line in body(session)), label='bordered columns restored')
                assert server.requests.count('/') == start + 1
                assert '/forbidden' not in server.requests
                for path, expected in [('/denied', 'Style policy kept border absent'), ('/transparent', 'Transparent frame content'), ('/overflow', 'code_0123_世界_0123456789_tail')]:
                    session.send(('\x0c' + base + path + '\r').encode())
                    session.wait_loaded(base + path); session.wait_for(expected)
                    if path != '/overflow':
                        session.wait_until(lambda:not any(char in '\n'.join(body(session)) for char in '┌┐└┘╔╗╚╝═║+|'),label='no stale or denied border glyphs')
                session.send(('\x0c' + base + '/visibility\r').encode())
                session.wait_loaded(base + '/visibility'); session.wait_for('Visible child')
                assert 'Hidden parent text' not in session.screen_text() and 'Hidden link' not in session.screen_text()
                assert '[1]Public link' in session.screen_text() or '[1] Public link' in session.screen_text()
                session.send(('\x0c' + base + '/too-many\r').encode()); session.wait_for('Unable to load page', timeout=30)
                session.send(('\x0c' + base + '/\r').encode()); session.wait_loaded(base + '/'); session.wait_for('Frame clicks 0')
                if no_color or terminal == 'vt100':
                    color_codes = set(range(30, 38)) | set(range(40, 48)) | set(range(90, 98)) | set(range(100, 108)) | {38, 48}
                    for fields in re.findall(rb'\x1b\[([0-9;]*)m', session.screen_bytes):
                        assert not color_codes.intersection(int(part or 0) for part in fields.split(b';'))
                session.send(b'q'); assert session.process.wait(timeout=5) == 0
                print(f'PASS: {terminal} NO_COLOR={no_color}: border colors/glyphs, padding/columns, live JS/resize, CSP/transparency/Unicode overflow, limits and recovery')
            finally:
                session.close()
finally:
    server.shutdown(); server.server_close()
