"""Pictures with real pixels: finding out what the terminal can show, drawing, covering and removing."""
import base64
import fcntl
import json
import os
import pathlib
import re
import select
import signal
import struct
import sys
import tempfile
import termios
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session, blocks

PNG = (pathlib.Path(__file__).resolve().parent / 'fixtures/media/fixture.png').read_bytes()
SIXEL = re.compile(rb'\x1b7\x1b\[(\d+);(\d+)H\x1bP0;1;0q"1;1;(\d+);(\d+)#.*?\x1b\\\x1b8', re.S)
KITTY = re.compile(rb'\x1b7\x1b\[(\d+);(\d+)H\x1b_Ga=T,f=100,i=(\d+),c=(\d+),r=(\d+),C=1,q=2,(m=.*?)\x1b8', re.S)
DELETE = re.compile(rb'\x1b_Ga=d,d=I,i=(\d+),q=2\x1b\\')
CLEAR = b'\x1b[2J'
FAKE = f'''#!{sys.executable}
import os, sys, json
if sys.argv[1:] == ['--vo=help']:
    print('  tct   true-color terminals\\n  sixel terminal graphics using sixels'); sys.exit()
with open(os.path.dirname(os.path.abspath(__file__)) + '/log', 'w') as log: json.dump(sys.argv[1:], log)
'''


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        image = self.path == '/fixture.png'
        self.send_response(200)
        self.send_header('Content-Type', 'image/png' if image else 'text/html')
        self.end_headers()
        self.wfile.write(PNG if image else b'<h1>Graphics fixture</h1><p>First words</p><img src="/fixture.png" alt="Small">')

    def log_message(self, *_):
        pass


def read(s, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if select.select([s.master], [], [], .02)[0]:
            chunk = os.read(s.master, 65536)
            s.output += chunk
            s.screen_bytes += chunk


def start(data, answer, hinted=False, late=False):
    """A session whose terminal answers the questions Metis asks on startup."""
    if hinted:
        os.environ['KITTY_WINDOW_ID'] = '1'
    try:
        s = Session(data, term='xterm-direct')
    finally:
        os.environ.pop('KITTY_WINDOW_ID', None)
    s.wait_until(lambda: b'\x1b[16t\x1b[c' in s.output, label='question to the terminal')
    assert (b'\x1b_Gi=31' in s.output) == hinted, 'only terminals that look able are asked about Kitty graphics'
    if late:
        s.wait_for('Create profile')
    s.send(answer)
    s.wait_for('Create profile')
    return s


def profile(s):
    s.send(b'pixels\r')
    s.wait_for('Welcome to Metis')


def resize(s, rows, columns):
    fcntl.ioctl(s.master, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    os.kill(s.process.pid, signal.SIGWINCH)


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
os.environ.pop('METIS_GRAPHICS', None)
os.environ.pop('TMUX', None)
try:
    # Sixel, with the cell size the terminal reports: 110 columns of 8 pixels.
    with tempfile.TemporaryDirectory(prefix='metis-sixel-') as data:
        s = start(data, b'\x1b[6;16;8t\x1b[?62;4;22c')
        try:
            profile(s)
            s.send((base + '/page\r').encode()); s.wait_for('First words'); s.send(b'i'); s.wait_for('Images in this page')
            s.send(b'\r'); s.wait_for('Image preview · 16 × 8'); s.wait_until(lambda: SIXEL.search(s.screen_bytes), label='sixel picture')
            row, column, width, height = map(int, SIXEL.findall(s.screen_bytes)[-1])
            # 25 rows below the caption: 400 pixels high, twice as wide, centered.
            assert (row, column, width, height) == (4, 6, 800, 400), (row, column, width, height)
            assert not blocks(s.screen_text()) and 'Images in this page' not in s.screen_text()
            count = len(SIXEL.findall(s.screen_bytes)); read(s, .4)
            assert len(SIXEL.findall(s.screen_bytes)) == count, 'an unchanged picture was sent again'
            # Leaving wipes the pixels and writes the text again.
            s.send(b'\x1b'); s.wait_for('Images in this page'); read(s, .2)
            assert CLEAR in s.output and 'Small' in s.screen_text() and 'pixels' in s.screen_text(), s.screen_text()
            s.send(b'\r'); s.wait_until(lambda: SIXEL.search(s.output), label='second picture')
            # A panel over the picture hides it; closing the panel brings it back.
            s.send(('\x1b\x0c').encode()); s.wait_until(lambda: CLEAR in s.output, label='picture removed')
            s.send((base + '/fixture.png\r').encode()); s.wait_until(lambda: SIXEL.search(s.output), label='direct picture')
            s.send(b'\x1b[14~'); s.wait_for('History —'); read(s, .2); assert CLEAR in s.output and not SIXEL.search(s.output)
            s.send(b'\x1b[14~'); s.wait_until(lambda: SIXEL.search(s.output), label='picture after the panel')
            s.output = b''; resize(s, 20, 60)
            s.wait_until(lambda: any(int(w) <= 480 and int(h) <= 240 for _, _, w, h in SIXEL.findall(s.output)), label='resized picture')
            s.send(b'q'); assert s.wait_exit() == 0
        finally:
            s.close()
    print('PASS: Sixel picture size and place, no repeats, removal, panels and resize', flush=True)

    # Kitty: PNG made by Metis, deleted by number when it goes away and on exit.
    with tempfile.TemporaryDirectory(prefix='metis-kitty-') as data:
        s = start(data, b'\x1b_Gi=31;OK\x1b\\\x1b[6;20;10t\x1b[?62;c', hinted=True)
        try:
            profile(s)
            s.send((base + '/fixture.png\r').encode()); s.wait_until(lambda: KITTY.search(s.screen_bytes), label='kitty picture')
            _, _, first, columns, rows, encoded = KITTY.findall(s.screen_bytes)[-1]
            png = base64.b64decode(b''.join(re.findall(rb'm=[01](?:,q=2)?;([^\x1b]*)\x1b', encoded)), validate=True)
            assert png[:8] == b'\x89PNG\r\n\x1a\n' and png != PNG, 'bytes of the site reached the terminal'
            assert (int(columns), int(rows)) == (100, 25), (columns, rows)
            assert not blocks(s.screen_text())
            s.send(b'\x1b[14~'); s.wait_for('History —'); read(s, .2); assert DELETE.findall(s.output) == [first]
            assert CLEAR not in s.output
            s.send(b'\x1b[14~'); s.wait_until(lambda: KITTY.search(s.output), label='picture after the panel')
            s.send(b'q'); assert s.wait_exit() == 0
            assert DELETE.findall(s.output) == [first], 'a picture was left behind in the terminal'
        finally:
            s.close()
    print('PASS: Kitty picture, own PNG, deletion under panels and on exit', flush=True)

    # Terminals without either protocol, and one that answers too late to be waited for.
    for name, answer, late in [('no graphics', b'\x1b[?1;2c', False), ('refusal', b'\x1b_Gi=31;ENOTSUP\x1b\\\x1b[?62c', False), ('late', b'\x1b[6;16;8t\x1b[?62;4c', True)]:
        with tempfile.TemporaryDirectory(prefix='metis-plain-') as data:
            s = start(data, answer, hinted=name == 'refusal', late=late)
            try:
                read(s, .2); profile(s)
                assert not [p.name for p in pathlib.Path(data, 'metis').iterdir() if p.is_dir() and p.name != 'pixels'], 'an answer was read as typed text'
                s.send((base + '/fixture.png\r').encode()); s.wait_for('Image preview · 16 × 8'); s.wait_until(lambda: blocks(s.screen_text()), label='half blocks')
                assert b'\x1bP' not in s.screen_bytes and b'\x1b_Ga=T' not in s.screen_bytes
                s.send(b'q'); assert s.wait_exit() == 0
            finally:
                s.close()
        print(f'PASS: {name}: half blocks', flush=True)

    # mpv draws with the same protocol, if this mpv has it.
    with tempfile.TemporaryDirectory(prefix='metis-pixels-mpv-') as data:
        tools = pathlib.Path(data, 'tools'); tools.mkdir()
        (tools / 'mpv').write_text(FAKE); (tools / 'mpv').chmod(0o755)
        path = os.environ['PATH']; os.environ['PATH'] = f'{tools}:{path}'
        try:
            for kind, output, size in [('sixel', '--vo=sixel,tct', '--vo-sixel-width=1100'), ('kitty', '--vo=tct', None)]:
                os.environ['METIS_GRAPHICS'] = kind
                s = Session(data + '/' + kind, term='xterm-direct')
                try:
                    s.wait_for('Create profile'); profile(s)
                    s.send((base + '/page\r').encode()); s.wait_for('First words')
                    s.send(b't'); s.wait_for('Back from mpv'); s.wait_for('First words')
                    arguments = json.loads((tools / 'log').read_text())
                    assert output in arguments and (size is None or size in arguments), arguments
                    s.send(b'q'); assert s.wait_exit() == 0
                finally:
                    s.close()
        finally:
            os.environ['PATH'] = path; os.environ.pop('METIS_GRAPHICS', None)
    print('PASS: mpv uses the picture protocol it offers, and characters otherwise')
finally:
    server.shutdown()
    server.server_close()
