"""Pictures, players, windows and floats inside a page, in a real terminal."""
import fcntl
import os
import re
import select
import shutil
import signal
import struct
import tempfile
import termios
import threading
import time
import zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session, configure, blocks as blocks_in



def picture(width, height):
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    rows = b''.join(b'\0' + bytes(v for x in range(width) for v in (x * 255 // width, y * 255 // height, 90)) for y in range(height))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b'')


PNG = picture(160, 160)
LARGE_PNG = PNG + b'\0' * (3 * 1024 * 1024 - len(PNG))
PLACE = re.compile(rb'\x1b_Ga=p,i=(\d+)(?:,x=(\d+),y=(\d+),w=(\d+),h=(\d+))?,c=(\d+),r=(\d+),C=1,q=2\x1b\\')
SENT = re.compile(rb'\x1b_Ga=([Tt]),f=100,i=(\d+)')
FILLER = ''.join(f'<p>Row {n}</p>' for n in range(60))
PAGES = {
    '/': '<title>Pictures</title><h1>Jobs</h1><div style="display:flex;gap:10px"><img src=/logo.png alt="Company name" width=80 height=80>'
         '<div><p>Sales lead</p><p>Hanoi</p></div></div><p><img src=/gone.png alt="Missing picture" width=80 height=80></p>'
         '<p><img src=/unsized.png alt="No size given"></p><img src=/pixel.png width=1 height=1 alt="">' + FILLER + '<img src=/far.png width=80 height=80><p>End</p>',
    '/budget': '<title>Photo budget</title><h1>Photo gallery</h1>'
               + ''.join(f'<img src=/large-{n}.png width=80 height=80>' for n in range(16)),
    '/again': '<title>Again</title><h1>Same twice</h1>' + '<p><a href=/><img src=/logo.png width=80 height=80></a></p>' * 2 + FILLER,
    '/blocked': '<title>Blocked</title><h1>Policy</h1><img src=/secret.png width=80 height=80 alt="Blocked picture"><img src=/moved.png width=80 height=80 alt="Moved picture">',
    '/window': '<title>Window</title><h1>Article</h1><p><a href=/>Behind</a></p>' + FILLER
               + '<div id=w style="position:fixed;inset:0"><div role=dialog aria-modal=true style="width:300px"><h2>Subscribe</h2><p>Letters every day</p>'
               '<button id=no>No thanks</button></div></div><script>document.getElementById("no").onclick=()=>document.getElementById("w").remove()</script>',
    # Faded in by a script when the file is here, as many sites and libraries do.
    '/fade': '<title>Fade</title><style>.f{opacity:0}.f.in{opacity:1}</style><h1>Gallery</h1><p id=o>waiting</p><p id=q></p>'
             '<img id=a class=f src=/late.png alt="Late one" width=80 height=80><img id=b class=f src=/gone.png alt="Lost one" width=80 height=80><p>Below them</p>'
             '<script>const say=t=>{o.textContent+=" "+t};q.textContent="before "+a.complete+a.naturalWidth;'
             'a.addEventListener("load",e=>{a.className="f in";say("loaded "+a.naturalWidth+"x"+a.naturalHeight+a.complete+e.isTrusted)});'
             'a.onerror=()=>say("wrong");b.onload=()=>say("wrong");b.onerror=()=>say("failed "+b.naturalWidth)</script>',
    '/player': '<title>Player</title><h1>Films</h1><video src=/film.webm poster=/logo.png title="First film" width=320 height=180></video><p>Below</p>',
}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        body, mime, status = PAGES.get(self.path, '').encode(), 'text/html', 200
        if self.path == '/moved.png':
            self.send_response(302); self.send_header('Location', f'http://localhost:{self.server.server_port}/elsewhere.png'); self.end_headers(); return
        if self.path.endswith('.png'):
            body, mime = PNG, 'image/png'
        if self.path.startswith('/large-'):
            body = LARGE_PNG
        if self.path == '/gone.png':
            body, status = b'no', 404
        if self.path == '/film.webm':
            body, mime = b'not a film', 'video/webm'
        self.send_response(status)
        self.send_header('Content-Type', mime)
        if self.path == '/blocked':
            self.send_header('Content-Security-Policy', "img-src 'self'")
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            return
        if self.path.startswith('/large-'):
            self.server.complete.append(self.path)

    def log_message(self, *_):
        pass


def read(s, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if select.select([s.master], [], [], .02)[0]:
            chunk = os.read(s.master, 65536)
            s.output += chunk
            s.screen_bytes += chunk


def resize(s, rows, columns):
    fcntl.ioctl(s.master, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    os.kill(s.process.pid, signal.SIGWINCH)


def row(s, text):
    lines = s.screen_lines()
    return next((n for n, line in enumerate(lines) if text in line), None)


def open_page(s, base, path, text):
    s.send(f'\x0c{base}{path}\r'.encode()); s.wait_loaded(base + path); s.wait_for(text)


def blocks(s, line):
    return blocks_in(s.screen_lines()[line])


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
server.complete = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
asked = server.requests


def start(data, term='xterm-direct', config=None, **options):
    if config: configure(data, 'pics', config)
    s = Session(data, term=term, **options); s.wait_for('Create profile'); s.send(b'pics\r'); s.wait_for('Welcome to Metis')
    return s


try:
    # Half blocks: any terminal with colours.
    with tempfile.TemporaryDirectory(prefix='metis-pictures-') as data:
        s = start(data)
        try:
            open_page(s, base, '/', 'Sales lead')
            s.wait_until(lambda: blocks(s, row(s, 'Sales lead')) >= 4, label='logo beside its card')
            assert 'Company' not in s.screen_text(), s.screen_text()
            # A failed picture keeps its description, one of unknown size gets room when it is here.
            s.wait_until(lambda: 'Missing picture' in s.screen_text() and 'No size given' not in s.screen_text(), label='description of the failed one')
            read(s, .4)
            assert '/far.png' not in asked, 'a picture far from view was fetched'
            assert '/pixel.png' not in asked, 'a tracking pixel was fetched'
            assert asked.count('/logo.png') == asked.count('/gone.png') == 1, asked
            # Half of a picture at the edge of the screen, and a narrow screen.
            first = row(s, 'Sales lead')
            s.send(b'\x1b[B' * (first - 1)); s.wait_until(lambda: row(s, 'Sales lead') is None, label='card half out of view')
            assert blocks(s, 2) >= 4, s.screen_text()
            s.send(b'G'); s.wait_for('End'); s.wait_until(lambda: '/far.png' in asked, label='picture near view')
            s.send(b'g'); resize(s, 30, 60); s.wait_until(lambda: blocks(s, row(s, 'Sales lead') or 0) >= 4, label='logo after resize')
            resize(s, 30, 110)
            # The policy of the page holds for them too, also across a redirect.
            open_page(s, base, '/blocked', 'Moved picture'); read(s, .6)
            assert 'Moved picture' in s.screen_text() and '/elsewhere.png' not in asked
            # A page that waits for its pictures is told how they fared, once each.
            open_page(s, base, '/fade', 'before false0')
            s.wait_until(lambda: 'loaded 160x160truetrue' in s.screen_text() and 'failed 0' in s.screen_text(), label='page told about its pictures')
            s.wait_until(lambda: blocks(s, row(s, 'Below them') - 2) >= 4, label='picture faded in')
            read(s, .5)
            assert s.screen_text().count('loaded') == 1 and 'wrong' not in s.screen_text(), s.screen_text()
            # The window takes the keys until it is closed, by its own button or by Esc.
            open_page(s, base, '/window', 'Letters every day')
            assert row(s, 'Letters') > 5 and row(s, 'Row 3') is not None, s.screen_text()
            top = row(s, 'Article'); s.send(b' '); read(s, .3); assert row(s, 'Article') == top, 'the page moved under the window'
            s.send(b'\t'); read(s, .2); assert 'Behind' not in s.screen_lines()[28] and '[1]' not in s.screen_lines()[28], s.screen_text()
            s.send(b'\r'); s.wait_until(lambda: 'Letters' not in s.screen_text(), label='closed by the page')
            s.send(b' '); s.wait_until(lambda: row(s, 'Article') is None, label='page scrolls again')
            open_page(s, base, '/window', 'Letters every day')
            s.send(b'\x1b'); s.wait_until(lambda: 'Letters' not in s.screen_text(), label='closed here')
            s.wait_for('Window closed'); s.send(b'G'); s.wait_for('Letters every day')
            # A film that cannot be decoded leaves the page as it was.
            open_page(s, base, '/player', '▶ [1] First film')
            runtime = os.environ.get('METIS_VIDEO_RUNTIME')
            if runtime or shutil.which('ffmpeg'):
                s.send(b'\r'); s.wait_for('Video preview failed'); s.wait_for('Below'); s.wait_for('▶ [1] First film')
            s.send(b'q'); assert s.wait_exit() == 0
        finally:
            s.close()
    # Without colours, in ASCII, or when switched off, the words stay and nothing is fetched.
    for options in ({'term': 'vt100'}, {'no_color': True}, {'config': 'pictures = false\n'}, {'config': 'ascii_borders = true\n'},
                    {'config': 'data_saver = true\n'}, {'extra_args': ['--no-images']},
                    {'extra_args': ['--data-saver']}):
        with tempfile.TemporaryDirectory(prefix='metis-pictures-off-') as data:
            asked.clear(); s = start(data, **options)
            try:
                open_page(s, base, '/', 'Company'); read(s, .5)
                assert not [path for path in asked if path.endswith('.png')], asked
                assert not blocks_in(s.screen_text())
            finally:
                s.close()
    # Four concurrent transfers must share the document budget.
    with tempfile.TemporaryDirectory(prefix='metis-pictures-budget-') as data:
        s = start(data)
        try:
            open_page(s, base, '/budget', 'Photo gallery')
            s.wait_until(lambda: len(server.complete) >= 8, timeout=15, label='photos transferred')
            read(s, .8)
            assert len(server.complete) <= 10, server.complete
        finally:
            s.close()
    # Real pixels. Kitty keeps a picture and only gets told where it goes.
    os.environ['METIS_GRAPHICS'] = 'kitty'
    with tempfile.TemporaryDirectory(prefix='metis-pictures-kitty-') as data:
        s = start(data)
        try:
            s.screen_bytes = b''; open_page(s, base, '/again', 'Same twice')
            s.wait_until(lambda: len(PLACE.findall(s.screen_bytes)) == 2, label='one picture in two places')
            assert len(SENT.findall(s.screen_bytes)) == 1, 'the same picture was sent twice'
            resize(s, 14, 110); read(s, .8); s.output = s.screen_bytes = b''
            s.send(b'j' * 3); read(s, .6)
            cropped = [p for p in PLACE.findall(s.output) if p[1]]
            assert cropped and not SENT.findall(s.output), 'scrolling sent the picture again'
            s.output = b''; s.send(b'?'); read(s, .5)
            assert b'\x1b_Ga=d,d=i' in s.output, 'the picture stayed over the help'
            s.output = b''; s.send(b'\x1bq'); read(s, .2); s.send(b'q'); s.wait_exit()
        finally:
            s.close()
    os.environ['METIS_GRAPHICS'] = 'sixel'
    with tempfile.TemporaryDirectory(prefix='metis-pictures-sixel-') as data:
        s = start(data)
        try:
            open_page(s, base, '/', 'Sales lead'); s.wait_until(lambda: b'\x1bP0;1;0q' in s.screen_bytes, label='sixel logo')
            read(s, .5); s.output = b''; s.send(b'j'); read(s, .15)
            s.wait_until(lambda: b'\x1bP0;1;0q' in s.output, label='sharp again at rest')
            assert s.output.index(b'\x1b[2J') < s.output.index(b'\x1bP0;1;0q')
            s.wait_for('Sales lead'); s.send(b'q'); assert s.wait_exit() == 0
        finally:
            s.close()
    print('PASS: pictures in pages in half blocks, Kitty and Sixel, their policy, limits and descriptions; windows over a page; players in it')
finally:
    os.environ.pop('METIS_GRAPHICS', None); server.shutdown(); server.server_close()
