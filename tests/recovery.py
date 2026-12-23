"""A clicked link is reopened once when its pushState transition runs out of JS heap."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import tempfile
import threading
import time

from startup import Session

# Retain allocations of shrinking size until nothing more fits.
FILL = """const held=[];
function fill(){for(let size=1<<20;size>=16;size>>=1){
  try{for(;;)held.push(new ArrayBuffer(size));}catch(e){}}
  for(;;)held.push({});}"""


def source(extra):
    return (f"<!doctype html><title>Results</title><a id='go' href='/watch?v=1{extra}'>Open video</a>"
            f"<script>{FILL}"
            "document.getElementById('go').addEventListener('click',event=>{"
            "event.preventDefault();history.pushState(null,'','/watch?v=1');"
            "setTimeout(fill,50);});</script>")


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        if self.path == '/results':
            page = source('')
        elif self.path == '/trimmed':
            page = source('&from=list')
        else:
            page = "<!doctype html><title>Watch</title><p>Reopened document</p>"
        body = page.encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    with tempfile.TemporaryDirectory(prefix='metis-recovery-') as data:
        session = Session(data)
        try:
            session.wait_for('Create profile')
            session.send(b'recovery\r')
            session.wait_for('Welcome to Metis')
            for start, target in (('/results', '/watch?v=1'), ('/trimmed', '/watch?v=1&from=list')):
                before = len(server.requests)
                session.send(('\x0c' + base + start + '\r').encode())
                session.wait_loaded(base + start)
                session.wait_for('Open video')
                session.send(b'\t\r')
                session.wait_for('Reopened document')
                time.sleep(.5)
                assert server.requests[before:] == [start, target], server.requests[before:]
            session.send(b'q')
            assert session.process.wait(timeout=5) == 0
        finally:
            session.close()
    print('PASS: a link is reopened once after its pushState transition exhausts the script heap')
finally:
    server.shutdown()
    server.server_close()
