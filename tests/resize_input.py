"""Regression for terminal input stalled by simultaneous resize readiness."""
import fcntl
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
import pathlib
import signal
import struct
import tempfile
import termios
import threading

from startup import Session


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        marker = self.path.removeprefix('/interactive?epoch=')
        body = (f'<title>Resize epoch {marker}</title><p>Epoch {marker} ready</p>'
                '<p id="count">Clicks 0</p>'
                '<a id="advance" href="/unexpected-navigation">Advance</a>'
                '<button id="increment">Increment</button>'
                '<p id="timer">Timer pending</p>'
                '<p id="interval">Interval pending</p>'
                '<script>'
                'let count=0;const increment=event=>{event.preventDefault();'
                'document.getElementById("count").textContent="Clicks "+(++count)};'
                'document.getElementById("advance").addEventListener("click",increment);'
                'document.getElementById("increment").addEventListener("click",increment);'
                'setTimeout(()=>document.getElementById("timer").textContent="Timer fired",50);'
                'let ticks=0;const token=setInterval(()=>{if(++ticks===3){clearInterval(token);'
                'document.getElementById("interval").textContent="Interval completed"}},15);'
                '</script>').encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


def resize(session, width):
    fcntl.ioctl(session.master, termios.TIOCSWINSZ,
                struct.pack('HHHH', 30, width, 0, 0))
    session.process.send_signal(signal.SIGWINCH)


if __name__ == '__main__':
    server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
    server.requests = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    artifacts = pathlib.Path(__file__).resolve().parents[1] / '.validation-cache/resize-input'
    artifacts.mkdir(parents=True, exist_ok=True)
    expected = []
    with tempfile.TemporaryDirectory(prefix='metis-resize-input-') as data:
        session = Session(data)
        try:
            session.wait_for('Create profile')
            session.send(b'resize\r')
            session.wait_for('Welcome to Metis')
            for epoch in range(100):
                marker = f'{epoch:04d}-end'
                path = f'/interactive?epoch={marker}'
                expected.append(path)
                resize(session, 110)
                session.send(f'\x0chttp://127.0.0.1:{server.server_port}{path}\r'.encode())
                session.wait_for(f'Epoch {marker} ready')
                session.wait_for('Clicks 0')
                session.send(b'\r')
                session.wait_for('Clicks 1')
                session.send(b'\r')
                session.wait_for('Clicks 2')
                session.wait_for('Timer fired')
                session.wait_for('Interval completed')

                # Stage both readiness sources together, without timing sleeps.
                # The old edge-triggered event source could return the resize
                # and forget unread terminal bytes until another key arrived.
                session.process.send_signal(signal.SIGSTOP)
                try:
                    _, stopped = os.waitpid(session.process.pid, os.WUNTRACED)
                    assert os.WIFSTOPPED(stopped)
                    resize(session, 80)
                    session.send(b'\t\rg')
                finally:
                    session.process.send_signal(signal.SIGCONT)
                session.wait_for('Clicks 3')
                assert 'Clicks 4' not in session.screen_text()
                assert server.requests == expected, server.requests
            session.send(b'\x03')
            assert session.wait_exit() == 0
        except BaseException:
            (artifacts / 'failure.txt').write_text('\n'.join(session.screen_lines()))
            (artifacts / 'failure.ansi').write_bytes(session.screen_bytes)
            raise
        finally:
            session.close()
            server.shutdown()
            server.server_close()
    print('PASS: 100 simultaneous resize/input batches, fresh navigation, VM state and request counts')
