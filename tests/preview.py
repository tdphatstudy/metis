"""A page is readable while its scripts are still downloading."""
import pathlib
import sqlite3
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

FILLER = ''.join(f'<p>Paragraph {i} of the article has several plain words in it.</p>' for i in range(1, 81))
ARTICLE = ('<title>Article</title><h1>Slow article</h1><p><a href="/next">Next page</a></p>'
           '<form action="/found"><input name="q"><button>Find it</button></form>'
           + FILLER + '<script src="/slow.js"></script>')
# Lines added above the reader, so staying put means following the text.
SCRIPT = b'''for (let i = 0; i < 6; i++) {
  const note = document.createElement('p'); note.textContent = 'Added by the late script ' + i;
  document.body.prepend(note);
}
// Kept by the browser as soon as the script runs.
document.cookie = 'ran_' + (location.search.slice(1) || 'first') + '=1; path=/';
fetch('/ran');'''
SHORT = '<title>Short</title><p>Too little to show early.</p><script src="/slow.js"></script>'
# Long to lay out: a second layout ahead of the scripts would cost more than it gives.
HEAVY = ('<title>Heavy</title><style>'
         + ''.join(f'.w{i} .x{i} span {{ color: red }} div > p.y{i} {{ margin: 1px }}' for i in range(1200))
         + '</style>'
         + ''.join(f'<div class="w{i % 50}"><p class="x{i % 70} y{i % 90}"><span>Heavy row {i}</span> '
                   '<b>with several plain words in it</b></p></div>' for i in range(800))
         + '<script src="/slow.js?heavy"></script>')
release = threading.Event()
requests = []
cookies = {}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        requests.append(self.path)
        cookies[self.path] = self.headers.get('Cookie') or ''
        path = self.path.split('?')[0]
        kind = 'text/html'
        if path == '/slow.js':
            release.wait(30)
            kind, body = 'text/javascript', SCRIPT
        else:
            body = {'/article': ARTICLE, '/short': SHORT, '/heavy': HEAVY,
                    '/next': '<title>Next</title><p>Second page reached</p>'}.get(path, 'ok').encode()
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def status(session):
    return session.screen_lines()[29]


def loaded(session):
    session.wait_until(lambda: 'Loading…' not in status(session), label='load finished', timeout=30)


def watch(session, seconds, unwanted):
    """Keep reading the screen for a while, during which `unwanted` must not appear."""
    end = time.monotonic() + seconds

    def over():
        assert unwanted not in session.screen_text(), f'{unwanted!r} appeared'
        return time.monotonic() > end

    session.wait_until(over, seconds + 5)


def open_address(session, address):
    session.send(b'\x0c' + address.encode() + b'\r')


def top(session):
    """The first rows of the page, without link numbers."""
    return session.screen_lines()[2:6]


with tempfile.TemporaryDirectory(prefix='metis-preview-') as data, \
        ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    started = time.monotonic()
    session = Session(data, extra_args=['--profile', 'work', f'{base}/article'])
    try:
        # Read while the script is still held back.
        session.wait_for('Paragraph 1 of the article')
        shown = time.monotonic() - started
        assert not release.is_set() and '/ran' not in requests
        session.wait_for('Running page scripts')
        assert 'Added by the late script' not in session.screen_text()

        # The preview cannot be acted on.
        session.send(b'2\r')
        session.wait_for('Page still loading')
        assert not any(path.startswith('/found') for path in requests), requests

        session.send(b'\x1b[6~')
        session.wait_until(lambda: 'Paragraph 1 of' not in session.screen_text(), label='scrolled')
        first = top(session)
        session.send(b'\x1b[6~')
        session.wait_until(lambda: top(session)[0] != first[0], label='scrolled again')
        before = top(session)
        assert 'Paragraph' in before[0], before

        release.set()
        loaded(session)
        session.wait_until(lambda: '/ran' in requests, label='script ran')
        assert top(session) == before, (before, top(session))
        session.send(b'g')
        session.wait_for('Added by the late script 5')

        # Following a link does not wait for the scripts of the page being left.
        release.clear()
        open_address(session, f'{base}/article?again')
        session.wait_for('Paragraph 1 of the article')
        session.wait_for('Running page scripts')
        session.send(b'1\r')
        session.wait_until(lambda: f'{base}/next' in session.screen_lines()[1], label='address of next')
        release.set()
        session.wait_for('Second page reached')
        loaded(session)
        assert 'ran_first=1' in cookies['/next'], cookies['/next']
        assert 'ran_again' not in cookies['/next'], 'the page that was left still ran its script'

        # A page with little to read keeps the plain loading screen.
        release.clear()
        open_address(session, f'{base}/short')
        session.wait_until(lambda: '/short' in requests, label='requested')
        watch(session, 1.5, 'Too little to show')
        release.set()
        session.wait_for('Too little to show')
        loaded(session)

        # A page that is slow to lay out gets no preview: the attempt is given up.
        release.clear()
        open_address(session, f'{base}/heavy')
        session.wait_until(lambda: '/slow.js?heavy' in requests, label='requested')
        watch(session, 8, 'Heavy row')
        release.set()
        session.wait_for('Added by the late script 5')
        loaded(session)
        session.send(b'q')
        assert session.wait_exit() == 0

        databases = [path for path in pathlib.Path(data).rglob('*') if path.is_file()
                     and path.read_bytes()[:15] == b'SQLite format 3']
        visits = []
        for path in databases:
            with sqlite3.connect(path) as db:
                if db.execute("SELECT 1 FROM sqlite_master WHERE name='history'").fetchone():
                    visits += [row[0].removeprefix(base) for row in db.execute('SELECT url FROM history')]
        assert sorted(visits) == ['/article', '/article?again', '/heavy', '/next', '/short'], visits
    finally:
        release.set()
        session.close()
        server.shutdown()
print(f'PASS: readable in {shown:.2f} s with the script held, actions wait, place kept, '
      'a followed link skips the old scripts, slow previews are given up, one history entry each')
