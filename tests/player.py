"""Opening a video in mpv: what is started, with which arguments, and what the user sees when it fails."""
import json
import os
import pathlib
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

FAKE = f'''#!{sys.executable}
import json, os, sys, time
home = os.path.dirname(os.path.abspath(__file__))
with open(home + '/log', 'a') as log:
    log.write(json.dumps([os.getpid(), os.getpgrp(), sys.argv[1:]]) + '\\n')
print('NOISE_ON_THE_TERMINAL', flush=True)
sys.stderr.write('NOISE_ON_THE_TERMINAL')
if 'fail' in sys.argv[-1]: sys.exit(2)
if '--no-terminal' not in sys.argv:
    import signal, tty, termios
    signal.signal(signal.SIGINT, lambda *_: sys.exit(9))
    print('PICTURE ' + str(os.get_terminal_size().columns) + ' ' + os.environ['TERM'], flush=True)
    keys = b''
    while not keys.endswith((b'q', b'\x03')):
        keys += os.read(0, 1)
    open(home + '/keys', 'wb').write(keys)
    sys.exit(4 if keys.endswith(b'\x03') else 0)
time.sleep(60)
'''


requests = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        requests.append(self.path)
        body = (b'<title>t</title><h1>Player fixture</h1><video src="/clip.webm" title="Direct"></video>'
                b'<video src="blob:http://x/1" title="Scripted"></video>'
                b'<a href="/watch?v=1&amp;x=$(id)">watch</a> <a href="mailto:a@b.test">mail</a>'
                b'<script>try{open("/auto")}catch(e){}</script>')
        self.send_response(200)
        self.send_header('Content-Type', 'video/webm' if self.path == '/direct.webm' else 'text/html')
        self.send_header('Set-Cookie', 'secret=1; Path=/')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
system_path = os.environ['PATH']
# An empty runtime: this machine has no FFmpeg, whatever is installed.
empty = tempfile.TemporaryDirectory(prefix='metis-no-ffmpeg-')
os.environ['METIS_VIDEO_RUNTIME'] = empty.name


def alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


with tempfile.TemporaryDirectory(prefix='metis-player-') as data:
    tools = pathlib.Path(data, 'tools')
    tools.mkdir()
    # The rest of PATH stays, except directories that hold a real player.
    plain = [d for d in system_path.split(':') if not os.path.exists(d + '/mpv')]
    os.environ['PATH'] = ':'.join([str(tools), *plain])
    log = tools / 'log'
    launches = lambda: [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []
    os.environ['DISPLAY'] = ':fake'
    s = Session(data)
    try:
        s.wait_for('Create profile'); s.send(b'play\r'); s.wait_for('Welcome to Metis')
        s.send(('\x0c' + base + '/page\r').encode()); s.wait_loaded(base + '/page'); s.wait_for('Player fixture')
        s.send(b'p'); s.wait_for('mpv is not installed')
        # Without FFmpeg, Enter in the video list plays instead of previewing.
        s.send(b'v'); s.wait_for('Videos in this page'); s.send(b'\r'); s.wait_for('Cannot play: mpv is not installed')
        s.send(b'\x1b'); s.wait_until(lambda: 'Videos in this page' not in s.screen_text(), label='list closed')
        (tools / 'mpv').write_text(FAKE); (tools / 'mpv').chmod(0o755)
        assert not launches(), 'a page started the player'
        s.send(b'p'); s.wait_for('Opening in mpv')
        s.wait_until(lambda: len(launches()) == 1, label='first launch')
        first, group, arguments = launches()[0]
        assert arguments[-2:] == ['--', base + '/page'], arguments
        assert 'secret' not in ' '.join(arguments), arguments
        assert group == first, 'the player shares the terminal process group'
        # Key repeat does not start the same video again.
        s.send(b'p'); s.wait_for('already playing')
        # The selected video and the selected link; a scripted video falls back to its page.
        s.send(b'v'); s.wait_for('Videos in this page'); s.send(b'p')
        s.wait_until(lambda: len(launches()) == 2, label='direct video')
        assert launches()[1][2][-1] == base + '/clip.webm', launches()
        assert not alive(first), 'the previous player kept running'
        s.send(b'\x1b[Bp'); s.wait_until(lambda: len(launches()) == 3, label='scripted video')
        assert launches()[2][2][-1] == base + '/page', launches()
        # The status bar stays visible behind the list. Wait for the actual
        # transition so Esc and P cannot be read together as Alt+P.
        s.send(b'\x1b')
        s.wait_until(lambda: 'Videos in this page' not in s.screen_text()
                     and 'Player fixture' in s.screen_text(), label='video list closed')
        s.send(b'v'); s.wait_for('Videos in this page'); s.send(b'\r')
        s.wait_until(lambda: len(launches()) == 4, label='Enter without FFmpeg')
        assert launches()[3][2][-1] == base + '/clip.webm', launches()
        assert '/clip.webm' not in requests, 'the video was fetched for a preview that cannot work'
        s.send(b'\x1b'); s.wait_until(lambda: 'Videos in this page' not in s.screen_text(), label='list closed')
        # The first two are the page's own players.
        s.send(b'\t\t'); s.wait_for('[3] '); s.send(b'P'); s.wait_until(lambda: len(launches()) == 5, label='link')
        assert launches()[4][2][-1] == base + '/watch?v=1&x=$(id)', launches()
        s.send(b'\tP'); s.wait_for('Cannot play')
        assert len(launches()) == 5
        # A video's own address never starts the player by itself, but says which key does.
        s.send(('\x0c' + base + '/direct.webm\r').encode()); s.wait_for('Video preview needs FFmpeg'); s.wait_for('Press p to play it in mpv')
        assert len(launches()) == 5
        # A player that gives up is reported, and its output never reaches the screen.
        s.send(('\x0c' + base + '/fail\r').encode()); s.wait_loaded(base + '/fail')
        s.send(b'p'); s.wait_for('mpv could not play this address')
        assert 'NOISE' not in s.output.decode(errors='replace')
        last = launches()[4][0]
        assert not alive(last)
        # Closing Metis leaves the video the user is watching.
        s.send(('\x0c' + base + '/keep\r').encode()); s.wait_loaded(base + '/keep')
        s.send(b'bB'); s.wait_for('Bookmarks — 1 site')
        s.send(b'p'); s.wait_for('This page has no address to play')
        assert len(launches()) == 6
        s.send(b'P'); s.wait_until(lambda: len(launches()) == 7, label='play selected bookmark')
        assert launches()[6][2][-1] == base + '/keep'
        kept = launches()[6][0]
    finally:
        s.close()
    time.sleep(.3)
    assert alive(kept), 'closing Metis stopped the player'
    os.kill(kept, 9)

    # Without a desktop the picture is drawn in this terminal, which comes back intact.
    for name in ('DISPLAY', 'WAYLAND_DISPLAY', 'SSH_CONNECTION', 'SSH_TTY'):
        os.environ.pop(name, None)
    for term, no_color, output, seen in [('xterm-256color', False, '--vo=tct', 'PICTURE 110 xterm-256color'),
                                         ('vt100', False, '--vo=caca', 'PICTURE 110 vt100'),
                                         ('xterm-256color', True, '--vo=caca', 'PICTURE 110 vt100')]:
        s = Session(data, term=term, no_color=no_color, extra_args=['--profile', 'play', base + '/here'])
        try:
            s.wait_loaded(base + '/here'); s.wait_for('Player fixture')
            count = len(launches())
            s.send(b'p'); s.wait_until(lambda: seen.encode() in s.output, label=seen)
            pid, group, arguments = launches()[count]
            assert output in arguments and '--title=Metis' in arguments, arguments
            assert arguments[-2:] == ['--', base + '/here'], arguments
            # Keys go to the player; extra ones must not reach the page, where q quits Metis.
            s.screen_bytes = b''
            s.send(b' \x1b[Cqqq')
            s.wait_for('Back from mpv'); s.wait_for('Player fixture')
            assert (tools / 'keys').read_bytes() == b' \x1b[Cq'
            # Ctrl+C ends the player, not Metis.
            s.output = b''; s.send(b'p'); s.wait_until(lambda: seen.encode() in s.output, label='again')
            s.screen_bytes = b''; s.send(b'\x03'); s.wait_for('Back from mpv'); s.wait_for('Player fixture')
            s.send(('\x0c' + base + '/fail\r').encode()); s.wait_loaded(base + '/fail')
            s.send(b'p'); s.wait_for('mpv could not play this address'); s.wait_for('Player fixture')
        finally:
            s.close()
    # A request to end Metis takes the player that holds the terminal along.
    s = Session(data, extra_args=['--profile', 'play', base + '/here'])
    try:
        s.wait_loaded(base + '/here'); s.wait_for('Player fixture')
        count = len(launches())
        s.send(b'p'); s.wait_until(lambda: b'PICTURE' in s.output, label='player running')
        player = launches()[count][0]
        s.process.terminate(); assert s.wait_exit() == 143
        assert not pathlib.Path(f'/proc/{player}').exists()
    finally:
        s.close()
    # `t` draws here even with a desktop.
    os.environ['DISPLAY'] = ':fake'
    s = Session(data, extra_args=['--profile', 'play', base + '/here'])
    try:
        s.wait_loaded(base + '/here'); s.wait_for('Player fixture')
        s.send(b't'); s.wait_until(lambda: b'PICTURE' in s.output, label='picture'); s.screen_bytes = b''
        s.send(b'q'); s.wait_for('Back from mpv')
    finally:
        s.close()
print('PASS: mpv gets only web addresses on a key press, without cookies, output or a shared process group; without a desktop it plays in this terminal')
