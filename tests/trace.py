"""`--dump --trace` and F8 say what a page did: downloads, requests, errors, console."""
import os
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import BINARY, Session

APP = """<title>App</title><link rel=stylesheet href=/site.css><script src=/gone.js></script>
<main id=root></main><script>
console.log('booting', 3);
console.error({toString() { throw new Error('no'); }});
console.warn('escape \\u001b]0;owned\\u0007 sequence');
setTimeout(() => fetch('/data').then(r => r.text()).then(text => { root.textContent = text; }), 300);
undefinedCall();
</script>"""
BLANK = """<title>Blank</title><div id=app></div><script>
for (let i = 0; i < 10000; i++) console.error('mount failed', i);
</script>"""
FOREVER = """<title>Clock</title><p id=t>ticking</p><script>setInterval(() => {}, 50);</script>"""
PAGES = {'/app': ('text/html', APP), '/blank': ('text/html', BLANK), '/clock': ('text/html', FOREVER),
         '/site.css': ('text/css', '@import "/more.css";main{color:#333}'),
         '/more.css': ('text/css', 'p{margin:0}'), '/data': ('text/plain', 'Loaded from the server')}


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        kind, body = PAGES.get(self.path, ('text/plain', 'not found'))
        body = body.encode()
        self.send_response(200 if self.path in PAGES else 404)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


with tempfile.TemporaryDirectory() as folder, ThreadingHTTPServer(('127.0.0.1', 0), Handler) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    base = f'http://127.0.0.1:{server.server_port}'
    env = {**os.environ, 'XDG_DATA_HOME': folder}

    def dump(path, *flags):
        return subprocess.run([str(BINARY), '--dump', base + path, *flags],
                              capture_output=True, text=True, env=env, timeout=60)

    # Content that a timer and a request add is printed, with or without --trace.
    plain = dump('/app')
    assert plain.returncode == 0 and 'Loaded from the server' in plain.stdout, plain
    assert 'trace' not in plain.stderr and 'booting' not in plain.stdout + plain.stderr, plain.stderr
    traced = dump('/app', '--trace')
    assert traced.returncode == 0 and traced.stdout == plain.stdout, traced
    log = traced.stderr
    for part in ('document 200', 'discovered', 'style 36 bytes', '@import 11 bytes', f'{base}/site.css',
                 'script failed', '/gone.js', 'running scripts and layout', 'page ready',
                 'request 200 22 bytes', 'GET ', 'background ticks; quiet', 'console log: booting 3',
                 'console error: [object]', 'undefinedCall'):
        assert part in log, (part, log)
    assert '\x1b' not in log and '\x07' not in log, repr(log)

    # A blank page still says why before it fails.
    blank = dump('/blank', '--trace')
    assert blank.returncode != 0 and 'no readable content' in blank.stderr, blank.stderr
    assert 'console error: mount failed 0' in blank.stderr, blank.stderr
    assert 'Further console output omitted' in blank.stderr
    assert blank.stderr.count('console error:') == 199, blank.stderr.count('console error:')

    # A page that never settles is printed after the wait, not held forever.
    started = time.monotonic()
    clock = dump('/clock', '--trace')
    assert clock.returncode == 0 and 'ticking' in clock.stdout, clock
    assert 'work still pending' in clock.stderr and 4 < time.monotonic() - started < 30, clock.stderr
    refused = subprocess.run([str(BINARY), '--trace', base], capture_output=True, text=True, env=env, timeout=30)
    assert refused.returncode != 0 and '--dump' in refused.stderr, refused.stderr

    session = Session(folder, extra_args=['--profile', 'work', base + '/app'])
    try:
        session.wait_for('Loaded from the server')
        session.send(b'\x1b[19~')
        session.wait_for('Page diagnostics')
        session.wait_for('Console')
        session.wait_for('log: booting 3')
        session.send(b'\x1b')
        session.wait_until(lambda: 'Page diagnostics' not in session.screen_text(), label='closed')
        session.send(b'q')
        assert session.wait_exit() == 0
    finally:
        session.close()
        server.shutdown()
print('PASS: trace of downloads, requests, errors and console; settled and endless pages; F8 console')
