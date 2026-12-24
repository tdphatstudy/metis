"""Native history filtering/deletion through the real TUI and per-profile SQLite."""
import os
import pathlib
import time
import sqlite3
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

TITLES = {'/alpha': 'Alpha archive', '/beta': 'TIẾNG VIỆT 日本語', '/archive': 'Ancient searchable'}
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        title = TITLES.get(self.path, 'Fixture')
        body = f'''<!doctype html><title>{title}</title><h1>{self.path} body</h1>
            <a id="count" href="/forbidden">Count 0</a><script>
            let count=0;document.getElementById('count').addEventListener('click',event=>{{event.preventDefault();document.getElementById('count').textContent='Count '+(++count);}});
            </script>'''.encode()
        self.send_response(200); self.send_header('Content-Type', 'text/html; charset=utf-8'); self.end_headers(); self.wfile.write(body)
    def log_message(self, *_):
        pass

server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'


def paste(session, value):
    session.send(b'\x1b[200~' + value.encode() + b'\x1b[201~')


def count(database, path):
    with sqlite3.connect(database) as db:
        return db.execute('SELECT COUNT(*) FROM history WHERE url=?', (base + path,)).fetchone()[0]


def selected(session):
    return next((line.strip() for line in session.screen_lines() if line.lstrip().startswith('> [')), '')


def open_history(session):
    session.send(b'\x1b[14~'); session.wait_for('History —')


def filter_history(session, text, expected):
    session.send(b'\x15')
    session.wait_until(lambda: any(line.strip() == 'Filter:' for line in session.screen_lines()), label='empty history filter')
    paste(session, text); session.wait_for('Filter: ' + text)
    session.wait_for(expected)


try:
    with tempfile.TemporaryDirectory(prefix='metis-history-') as data:
        database = pathlib.Path(data, 'metis/history/browser.sqlite')
        session = Session(data)
        try:
            session.wait_for('Create profile'); session.send(b'history\r'); session.wait_for('Welcome to Metis')
            for path in ['/alpha', '/beta', '/alpha', '/beta']:
                session.send(('\x0c' + base + path + '\r').encode())
                session.wait_loaded(base + path); session.wait_for(path + ' body')
                if path == '/alpha':
                    session.send(b'b'); session.wait_for('Bookmark saved.')
            session.send(b'\r'); session.wait_for('Count 1')
            assert count(database, '/alpha') == 2 and count(database, '/beta') == 2
            # Populate enough older sites to prove filtering precedes the 200-result cap.
            with sqlite3.connect(database) as db:
                for index in range(int(os.getenv("METIS_HISTORY_ROWS", "210"))):
                    url = base + f'/seed/{index:03d}'
                    db.execute('INSERT INTO history VALUES(?,?)', (url, 1_700_000_000 + index))
                    db.execute('INSERT INTO page_metadata VALUES(?,?)', (url, f'Seeded site {index:03d}'))
                db.execute('INSERT INTO history VALUES(?,?)', (base + '/archive', 1_000_000_000))
                db.execute('INSERT INTO page_metadata VALUES(?,?)', (base + '/archive', TITLES['/archive']))
            started = time.monotonic()
            open_history(session); session.wait_for('History — 200 sites')
            print(f'History first screen in {time.monotonic()-started:.3f} s', flush=True)
            session.send(b'\x1b[F'); session.wait_until(lambda: '> [200]' in selected(session), label='last capped history result')
            session.send(b'\x1b[H'); session.wait_until(lambda: '> [1]' in selected(session), label='first history result')
            session.send(b'\t'); session.wait_until(lambda: '> [2]' in selected(session), label='Tab selects second')
            session.send(b'\x1b[Z'); session.wait_until(lambda: '> [1]' in selected(session), label='BackTab selects first')
            session.send(b'\x1b[6~'); session.wait_until(lambda: '> [1]' not in selected(session), label='page down selection')
            started = time.monotonic()
            filter_history(session, 'tiếng việt 日本語', 'History — 1 site')
            print(f'Unicode filter in {time.monotonic()-started:.3f} s', flush=True)
            session.wait_for('TIẾNG VIỆT 日本語'); session.wait_for('· 2 visits')
            filter_history(session, '/alpha', 'Alpha archive'); session.wait_for('History — 1 site')
            session.send(b'\x1b[3~'); session.wait_for('Removed 2 history visits')
            session.wait_for('No history matches this filter.')
            assert count(database, '/alpha') == 0
            with sqlite3.connect(database) as db:
                assert db.execute('SELECT COUNT(*) FROM bookmarks WHERE url=?', (base + '/alpha',)).fetchone()[0] == 1
                assert db.execute('SELECT title FROM page_metadata WHERE url=?', (base + '/alpha',)).fetchone()[0] == TITLES['/alpha']
            session.send(b'\x1b[14~'); session.wait_for('/beta body'); session.wait_for('Count 1')
            session.send(b'\r'); session.wait_for('Count 2')
            assert server.requests.count('/beta') == 2, 'history overlay recreated the active document'
            open_history(session); filter_history(session, '/beta', 'TIẾNG VIỆT 日本語')
            session.send(b'\x1b[3;5~\x7f'); session.wait_until(lambda: any(line.strip() == 'Filter: /bet' for line in session.screen_lines()), label='modified Delete ignored before backspace')
            assert count(database, '/beta') == 2
            paste(session, 'a'); session.wait_for('Filter: /beta')
            session.send(b'\x1b[3~'); session.wait_for('Removed 2 history visits')
            assert count(database, '/beta') == 0
            with sqlite3.connect(database) as db:
                assert db.execute('SELECT COUNT(*) FROM page_metadata WHERE url=?', (base + '/beta',)).fetchone()[0] == 0
            session.send(b'\x1b[14~'); session.wait_for('/beta body'); session.wait_for('Count 2')
            # Deleting saved history does not erase this tab's back/forward stack.
            session.send(b'\x1b[1;3D'); session.wait_loaded(base + '/alpha'); session.wait_for('/alpha body')
            session.send(b'\x1b[1;3C'); session.wait_loaded(base + '/beta'); session.wait_for('/beta body')
            assert count(database, '/alpha') == 1 and count(database, '/beta') == 1
            open_history(session); filter_history(session, '/alpha', 'Alpha archive')
            session.send(b'\x1b[3~'); session.wait_for('Removed 1 history visit')
            filter_history(session, 'Ancient', 'Ancient searchable'); session.wait_for('History — 1 site')
            session.send(b'\r'); session.wait_loaded(base + '/archive'); session.wait_for('/archive body')
            assert server.requests[-1] == '/archive' and count(database, '/archive') == 2
            open_history(session); filter_history(session, 'Ancient', 'Ancient searchable')
            session.send(b'\x1b[3~'); session.wait_for('Removed 2 history visits')
            assert count(database, '/archive') == 0
            with sqlite3.connect(database) as db:
                db.execute('INSERT INTO history VALUES(?,?)', (base + '/refresh', 1_793_000_000))
                db.execute('INSERT INTO page_metadata VALUES(?,?)', (base + '/refresh', 'Ancient refresh'))
            session.send(b'\x1b[15~'); session.wait_for('Ancient refresh'); session.wait_for('History — 1 site')
            session.send(b'\x1b[3~'); session.wait_for('Removed 1 history visit')
            assert count(database, '/refresh') == 0
            # Empty-result input, SQL-looking strings and grapheme deletion stay in the overlay.
            filter_history(session, "' OR 1=1 --", 'No history matches this filter.')
            with sqlite3.connect(database) as db:
                total = db.execute('SELECT COUNT(*) FROM history').fetchone()[0]
            session.send(b'\x1b[3~')
            session.send(b'\x15'); session.wait_until(lambda: any(line.strip() == 'Filter:' for line in session.screen_lines()), label='filter cleared')
            with sqlite3.connect(database) as db:
                assert db.execute('SELECT COUNT(*) FROM history').fetchone()[0] == total
            paste(session, 'missing👨‍👩‍👧‍👦'); session.wait_for('Filter: missing👨‍👩‍👧‍👦')
            session.send(b'\x7f'); session.wait_until(lambda: any(line.strip() == 'Filter: missing' for line in session.screen_lines()), label='whole grapheme removed')
            session.send(b'\x1b'); session.wait_for('Filter cleared · Esc closes history')
            session.wait_for('History — 200 sites')
            session.send(b'\x1b'); session.wait_for('/archive body')
            session.send(b'\r'); session.wait_for('Count 1')
            assert count(database, '/archive') == 0 and '/forbidden' not in server.requests
            # A second profile can delete its matching URL without touching this profile.
            isolated = Session(data)
            try:
                isolated.wait_for('Profiles'); isolated.send(b'n'); isolated.wait_for('Create profile'); isolated.send(b'other\r'); isolated.wait_for('Welcome to Metis')
                isolated.send((base + '/beta\r').encode()); isolated.wait_loaded(base + '/beta'); isolated.wait_for('/beta body')
                other_database = pathlib.Path(data, 'metis/other/browser.sqlite')
                open_history(isolated); filter_history(isolated, '/beta', 'TIẾNG VIỆT 日本語')
                isolated.send(b'\x1b[3~'); isolated.wait_for('Removed 1 history visit')
                assert count(other_database, '/beta') == 0 and count(database, '/beta') == 1
                isolated.send(b'\x03'); assert isolated.process.wait(timeout=5) == 0
            finally:
                isolated.close()
            session.send(b'q'); assert session.process.wait(timeout=5) == 0
        finally:
            session.close()
        reopened = Session(data)
        try:
            reopened.wait_for('Profiles'); reopened.send(b'\r'); reopened.wait_for('Welcome to Metis')
            open_history(reopened); filter_history(reopened, 'Alpha', 'No history matches this filter.')
            assert count(database, '/alpha') == 0 and count(database, '/archive') == 0
            filter_history(reopened, '/beta', 'TIẾNG VIỆT 日本語')
            reopened.send(b'\x1b[14~'); reopened.wait_for('Address — Enter opens'); reopened.send(b'\x1b'); reopened.wait_for('Ctrl+L address')
            reopened.send(b'B'); reopened.wait_for('Bookmarks —'); reopened.wait_for('Alpha archive')
            reopened.send(b'\r'); reopened.wait_loaded(base + '/alpha'); reopened.wait_for('/alpha body')
            assert count(database, '/alpha') == 1
            reopened.send(b'q'); assert reopened.process.wait(timeout=5) == 0
        finally:
            reopened.close()
    print('PASS: native history filter/selection, Unicode/grapheme input, grouping/counts/dates, matches older than 200, normal navigation, persistent URL deletion, VM/back-forward/bookmark retention and profile isolation')
finally:
    server.shutdown(); server.server_close()
