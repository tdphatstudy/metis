"""ES modules: a preloaded graph runs; imports outside it fail closed without any request."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

PAGES = {
    '/ok': '<link rel=modulepreload href="/lib/dep.js"><link rel=modulepreload href="/lib/leaf.js"><p id=r>WAITING_ONE</p>'
           '<script type=module>import {dep} from "/lib/dep.js";'
           'document.getElementById("r").textContent="GRAPH_"+dep;</script>',
    '/closed': '<p id=r>WAITING_TWO</p>'
               '<script type=module>import "/lib/secret.js";'
               'document.getElementById("r").textContent="LEAKED_TWO";</script>'
               '<script>document.addEventListener("DOMContentLoaded",()=>{'
               'document.title="after";});</script><p>VISIBLE_TWO</p>',
}
SCRIPTS = {
    '/lib/dep.js': 'import {leaf} from "./leaf.js"; export const dep="OK"+leaf;',
    '/lib/leaf.js': 'export const leaf="_LEAF";',
    '/lib/secret.js': 'export default 1;',
}
requested = []


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        requested.append(self.path)
        if self.path in PAGES:
            body, kind = PAGES[self.path].encode(), 'text/html; charset=utf-8'
        elif self.path in SCRIPTS:
            body, kind = SCRIPTS[self.path].encode(), 'text/javascript'
        else:
            self.send_response(404)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'

with tempfile.TemporaryDirectory(prefix='metis-modules-') as data:
    s = Session(data)
    try:
        s.wait_for('Create profile')
        s.send(b'mod\r')
        s.wait_for('Welcome to Metis')
        s.send(('\x0c' + base + '/ok\r').encode())
        s.wait_loaded(base + '/ok', 60)
        s.wait_for('GRAPH_OK_LEAF', 60)
        s.send(('\x0c' + base + '/closed\r').encode())
        s.wait_loaded(base + '/closed', 60)
        s.wait_for('VISIBLE_TWO', 60)
        text = s.screen_text()
        assert 'LEAKED_TWO' not in text, 'a module ran although its import was never preloaded'
        assert '/lib/secret.js' not in requested, 'an unpreloaded import reached the network'
    finally:
        s.close()
print('PASS: preloaded module graph is the only importable set; unpreloaded imports fail closed with no request')
