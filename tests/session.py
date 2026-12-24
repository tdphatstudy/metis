"""Leaving Metis: signals give the terminal back, running downloads ask first, tabs can be restored."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import errno
import os
import pathlib
import signal
import sqlite3
import tempfile
import termios
import threading
import time

from startup import Session

F7, F9 = b'\x1b[18~', b'\x1b[20~'


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        self.send_response(200)
        if self.path == '/slow':
            self.send_header('Content-Type', 'application/octet-stream')
            self.send_header('Content-Disposition', 'attachment; filename=slow.bin')
            self.send_header('Content-Length', str(1 << 24))
            self.end_headers()
            try:
                while not self.server.finish.wait(.05):
                    self.wfile.write(b'x' * 1024)
            except OSError:
                pass
            return
        name = self.path.strip('/')
        body = f'<!doctype html><title>{name}</title><p>Body of {name}</p>'.encode()
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def drain(session, timeout=5):
    """Everything written until exit, and the exit status."""
    end = time.monotonic() + timeout
    while session.process.poll() is None and time.monotonic() < end:
        try:
            session.output += os.read(session.master, 65536)
        except BlockingIOError:
            time.sleep(.01)
        except OSError as error:
            if error.errno != errno.EIO:
                raise
            break
    status = session.process.wait(timeout=max(.1, end - time.monotonic()))
    try:
        while chunk := os.read(session.master, 65536):
            session.output += chunk
    except OSError:
        pass
    return status


def ended_by(session, number):
    """Signal Metis and check that the terminal is as a shell expects it."""
    session.output = b''
    os.set_blocking(session.master, False)
    # On Linux the master side reports the settings that the program changed.
    assert not termios.tcgetattr(session.master)[3] & termios.ECHO, 'raw mode was never on'
    session.process.send_signal(number)
    assert drain(session) == 128 + number, session.process.returncode
    for sequence in (b'\x1b[?1049l', b'\x1b[?2004l', b'\x1b[?1000l', b'\x1b[?25h'):
        assert sequence in session.output, (number, sequence, session.output[-300:])
    assert session.output.count(b'\x1b[?1049l') == 1
    mode = termios.tcgetattr(session.master)[3]
    assert mode & termios.ECHO and mode & termios.ICANON, number


def visit(session, base, name):
    session.send(('\x0c' + base + name + '\r').encode())
    session.wait_loaded(base + name)
    session.wait_for('Body of ' + name.strip('/'))


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
server.finish = threading.Event()
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    with tempfile.TemporaryDirectory(prefix='metis-session-') as data:
        database = pathlib.Path(data, 'metis/work/browser.sqlite')

        def opened(text='Welcome to Metis'):
            session = Session(data, extra_args=['--profile', 'work'])
            session.wait_for(text)
            return session

        # In the picker, then in the browser.
        session = Session(data)
        try:
            session.wait_for('Create profile')
            ended_by(session, signal.SIGTERM)
        finally:
            session.close()
        for number in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
            session = opened()
            try:
                assert 'F9 restores' not in session.screen_text()
                ended_by(session, number)
            finally:
                session.close()

        # Three tabs, the second in front, lost without any chance to clean up.
        session = opened()
        try:
            session.send(F9); session.wait_for('No earlier tabs to restore')
            visit(session, base, '/one')
            for name in ('/two', '/three'):
                session.send(b'\x14'); session.wait_for('Metis home')
                visit(session, base, name)
            session.send(b'\x1b[17;2~'); session.wait_loaded(base + '/two')
            def stored():
                with sqlite3.connect(database) as db:
                    return db.execute('SELECT url,active FROM session_tabs ORDER BY position').fetchall()
            tabs = [(base + '/one', 0), (base + '/two', 1), (base + '/three', 0)]
            session.wait_until(lambda: stored() == tabs, label='stored tabs')
            session.process.kill(); session.process.wait(timeout=5)
        finally:
            session.close()

        # Leaving again without opening anything keeps the offer.
        session = opened('F9 restores the 3 tabs of the last session')
        try:
            session.send(b'\x03'); assert session.wait_exit() == 0
        finally:
            session.close()

        session = opened('F9 restores the 3 tabs of the last session')
        try:
            server.requests.clear()
            session.send(F9)
            session.wait_loaded(base + '/two'); session.wait_for('Body of two')
            time.sleep(.5)
            assert server.requests == ['/two'], server.requests  # the others wait
            session.send(b'\x1b[17~'); session.wait_loaded(base + '/three'); session.wait_for('Body of three')
            session.send(b'\x1b[17~'); session.wait_loaded(base + '/one'); session.wait_for('Body of one')
            assert server.requests == ['/two', '/three', '/one'], server.requests
            session.send(F9); session.wait_for('No earlier tabs to restore')

            # A running download asks once; any other key withdraws the request.
            session.send(('\x0c' + base + '/slow\r').encode()); session.wait_for('Downloading')
            session.send(b'\x1b'); session.wait_until(lambda: 'Downloads ·' not in session.screen_text(), label='downloads closed')
            session.send(b'q'); session.wait_for('Unfinished downloads: 1')
            session.send(b'j'); session.wait_until(lambda: 'Unfinished' not in session.screen_text(), label='request withdrawn')
            session.send(b'\x03'); session.wait_for('Unfinished downloads: 1')
            assert session.process.poll() is None
            session.send(b'\x03'); assert session.wait_exit() == 0
        finally:
            session.close()
        # Tabs that did not fit beside the open ones are kept, through another loss.
        earlier = [(base + f'/{name}', int(name == 'x')) for name in ('x', 'y', 'z')]
        with sqlite3.connect(database) as db:
            db.execute('DELETE FROM session_tabs')
            db.executemany('INSERT INTO session_tabs(position,url,active) VALUES(?,?,?)',
                           [(position, *tab) for position, tab in enumerate(earlier)])
        session = opened('F9 restores the 3 tabs of the last session')
        try:
            visit(session, base, '/a')
            for name in ('/b', '/c'):
                session.send(b'\x14'); session.wait_for('Metis home')
                visit(session, base, name)
            session.send(F9); session.wait_for('Body of x')
            tabs = [(base + f'/{name}', int(name == 'x')) for name in ('a', 'b', 'c', 'x', 'y', 'z')]
            session.wait_until(lambda: stored() == tabs, label='waiting tab stored')
            session.process.kill(); session.process.wait(timeout=5)
        finally:
            session.close()

        session = opened('F9 restores the 6 tabs of the last session')
        try:
            session.send(F9); session.wait_for('Body of x')
            session.send(F9); session.wait_for('Close a tab first')
            session.send(b'\x17'); session.wait_until(lambda: len(stored()) == 5, label='tab closed')
            session.send(F9)
            session.wait_until(lambda: base + '/z' in [url for url, _ in stored()][:5], label='last tab restored')
            session.wait_loaded(base + '/z'); session.wait_for('Body of z')
            # With the last session back, F9 offers the one a short visit had replaced.
            session.send(F9); session.wait_for('Close a tab first')
            session.send(b'\x03'); assert session.wait_exit() == 0
        finally:
            session.close()
    print('PASS: signals restore the terminal in the picker and browser, tabs survive a kill and load only when shown, unfinished downloads ask before quitting')
finally:
    server.finish.set()
    server.shutdown()
    server.server_close()
