"""ES modules through the real broker: lazy loading, CORS, CSP, bare specifiers and the per-document cap."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

other = None
requested = []
other_requested = []
other_headers = []


def page(body, csp=None):
    return (body, csp)


def pages(other_base):
    return {
        # An intercepted click changes route immediately, then waits for a
        # classic script and a data request before committing the new view.
        '/results': page(f"""<a id=go href="/watch">Open result</a><main>Still searching</main>
            <script>
            document.querySelector('#go').addEventListener('click', async event => {{
                event.preventDefault();
                history.pushState(null, '', '/watch');
                const load = name => new Promise(resolve => {{
                    const script = document.createElement('script');
                    script.onload = () => resolve('ok');
                    script.onerror = () => resolve('denied');
                    script.src = '{other_base}/' + name + '.js';
                    document.head.append(script);
                }});
                const [title, first, second] = await Promise.all([
                    fetch('/title').then(r => r.text()), load('view'), load('private-view')]);
                if (first === 'ok' && second === 'denied' && !globalThis.leak)
                    showView(title);
            }});
            </script>"""),
        '/title': page('LOCAL_WATCH_TITLE'),
        # Nothing is preloaded: dep.js and leaf.js are found and fetched on demand.
        '/empty': page("""<p id=r>Waiting</p><script type=module>
            import '/static-empty.js';
            Promise.all([import('/dynamic-empty.js'), import('/missing.js').then(
                ()=>'BAD', ()=>'REFUSED')]).then(([ns,missing])=>{
                document.getElementById('r').textContent='EMPTY_'+Object.keys(ns).length+'_'+missing
            });</script>"""),
        '/lazy': page('<p id=r>WAITING_LAZY</p><script type=module>import {dep} from "/lib/dep.js";'
                      'document.getElementById("r").textContent="GRAPH_"+dep;</script>'),
        '/cors-no': page('<p id=r>WAITING_NO</p><script type=module>import "' + other_base + '/nocors.js";'
                         'document.getElementById("r").textContent="LEAKED_NO";</script><p>VISIBLE_NO</p>'),
        '/cors-yes': page('<p id=r>WAITING_YES</p><script type=module>import {v} from "' + other_base + '/cors.js";'
                          'document.getElementById("r").textContent="CROSS_"+v;</script>'),
        '/csp': page('<p id=r>WAITING_CSP</p><script type=module>import "/lib/blocked.js";'
                     'document.getElementById("r").textContent="LEAKED_CSP";</script><p>VISIBLE_CSP</p>',
                     "script-src 'unsafe-inline'"),
        '/bare': page('<p id=r>WAITING_BARE</p><script type=module>import "react";'
                      'document.getElementById("r").textContent="LEAKED_BARE";</script><p>VISIBLE_BARE</p>'),
        # Bare specifiers resolve through the page's import map, exact and prefix keys alike.
        '/map': page('<script type="importmap">{"imports":{"mapped":"/lib/dep.js","pre/":"/lib/"}}</script>'
                     '<p id=r>WAITING_MAP</p><script type=module>import {dep} from "mapped";'
                     'import {leaf} from "pre/leaf.js";'
                     'document.getElementById("r").textContent="MAP_"+dep+leaf;</script>'),
        '/cdn': page(f"""<p id=r>Loading CDN modules</p>
            <link rel=modulepreload href="{other_base}/cdn-lib.js">
            <script crossorigin="anonymous" src="{other_base}/anon.js"></script>
            <script type=module src="{other_base}/cdn-entry.js"></script>
            <script type=module src="{other_base}/denied.js"></script>
            <script type=module src="{other_base}/wrong-mime.js"></script>
            <script type=module src="{other_base}/two-origins.js"></script>
            <script type=module src="{other_base}/redirect.js"></script>
            <script type=module crossorigin="use-credentials" src="{other_base}/private.js"></script>
            <script type=module crossorigin="use-credentials" src="{other_base}/anon.js"></script>
            <script type=module>document.getElementById('r').textContent=
                'CDN_'+globalThis.entry+'_'+globalThis.runs+'_'+(globalThis.leak||'safe');</script>"""),
        '/cdn-csp': page(f'<p>CDN_BLOCKED_BY_CSP</p><script type=module src="{other_base}/blocked.js"></script>',
                         "script-src 'self'"),
        '/scoped': page("""<script type="importmap">{
                "imports":{"feature":"/wrong.js","blocked":"/wrong.js","pre/":"/lib/",
                           "/ui/check.js":"/lib/leaf.js","/lib/later.js":"/wrong.js"},
                "scopes":{"/ui/":{"feature":"/lib/dep.js","later":"/lib/later.js","blocked":null}}
            }</script>
            <p id=r>WAITING_SCOPED</p>
            <script type=module>import {ready} from "/ui/main.js";
              ready.then(text=>{document.getElementById('r').textContent='SCOPED_'+text});
            </script>"""),
        # A mapped cross-origin target is still a CORS-mode request: without the header nothing runs.
        '/map-cross': page('<script type="importmap">{"imports":{"far":"' + other_base + '/nocors.js"}}</script>'
                           '<p id=r>WAITING_MAPX</p><script type=module>import "far";'
                           'document.getElementById("r").textContent="LEAKED_MAPX";</script><p>VISIBLE_MAPX</p>'),
        '/fanout': page('<p>FANOUT_PAGE</p><script type=module>' +
                        ''.join(f'import "/gen/{n}.js";' for n in range(300)) + '</script>'),
    }


SCRIPTS = {
    '/static-empty.js': '',
    '/dynamic-empty.js': '',
    '/lib/dep.js': 'import {leaf} from "./leaf.js"; export const dep="OK"+leaf;',
    '/lib/leaf.js': 'export const leaf="_LEAF";',
    '/lib/blocked.js': 'export default 1;',
    '/ui/main.js': """import {dep} from 'feature'; import {leaf} from './check.js';
        const denied=name=>import(name).then(()=>'BAD',()=>'DENIED');
        export const ready=Promise.all([import('later'),denied('blocked'),denied('pre/../escape.js')])
            .then(([loaded,a,b])=>[dep,leaf,loaded.default,a,b].join(':'));""",
    '/lib/later.js': 'export default "DYNAMIC";',
}


CDN = {
    '/cdn-lib.js': 'export const label="loaded";',
    '/anon.js': 'globalThis.runs=(globalThis.runs||0)+1;',
    '/cdn-entry.js': 'import {label} from "./cdn-lib.js";globalThis.entry=label;',
    **{key: 'globalThis.leak="blocked_script_ran";' for key in [
        '/denied.js', '/wrong-mime.js', '/two-origins.js', '/redirect.js', '/private.js', '/blocked.js',
    ]},
}


class Handler(BaseHTTPRequestHandler):
    PAGES = {}
    IS_OTHER = False

    def do_GET(self):
        (other_requested if self.IS_OTHER else requested).append(self.path)
        csp = None
        if self.IS_OTHER:
            other_headers.append((self.path, self.headers.get('Origin'), self.headers.get('Cookie')))
        if self.IS_OTHER and self.path in ('/view.js', '/private-view.js'):
            body = (b"globalThis.showView = title => document.querySelector('main').innerHTML = "
                    b"'<video></video><p>' + title + '</p>';" if self.path == '/view.js'
                    else b'globalThis.leak = true;')
            kind = 'text/javascript'
        elif self.IS_OTHER and self.path in CDN:
            body = CDN[self.path].encode()
            kind = 'text/css' if self.path == '/wrong-mime.js' else 'Text/JavaScript; charset=UTF-8'
        elif self.path in self.PAGES:
            (body, csp), kind = self.PAGES[self.path], 'text/html; charset=utf-8'
            body = body.encode()
        elif self.IS_OTHER and self.path in ('/nocors.js', '/cors.js'):
            body, kind = (b'export default 1;' if self.path == '/nocors.js' else b'export const v="OK";'), 'text/javascript'
        elif not self.IS_OTHER and (self.path in SCRIPTS or self.path.startswith('/gen/')):
            body, kind = SCRIPTS.get(self.path, b'export default 1;'.decode()).encode(), 'text/javascript'
        else:
            self.send_response(404)
            self.end_headers()
            return
        self.send_response(302 if self.path == '/redirect.js' else 200)
        if self.path == '/redirect.js':
            self.send_header('Location', '/must-not-follow')
        if self.path == '/lazy':
            self.send_header('Set-Cookie', 'same-host=private; Path=/')
        if self.path == '/view.js':
            self.send_header('Cross-Origin-Resource-Policy', 'cross-origin')
        if self.path == '/private-view.js':
            self.send_header('Cross-Origin-Resource-Policy', 'same-origin')
        if self.IS_OTHER and self.path in CDN and self.path != '/denied.js':
            self.send_header('Access-Control-Allow-Origin', self.headers.get('Origin', '*'))
            if self.path == '/two-origins.js':
                self.send_header('Access-Control-Allow-Origin', '*')
        self.send_header('Content-Type', 'Application/JavaScript' if self.path == '/lib/later.js' else kind)
        self.send_header('Content-Length', str(len(body)))
        if csp:
            self.send_header('Content-Security-Policy', csp)
        if self.IS_OTHER and self.path == '/cors.js':
            self.send_header('Access-Control-Allow-Origin', self.headers.get('Origin', '*'))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class Other(Handler):
    IS_OTHER = True


main = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
second = ThreadingHTTPServer(('127.0.0.1', 0), Other)
for srv in (main, second):
    threading.Thread(target=srv.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{main.server_port}'
other_base = f'http://127.0.0.1:{second.server_port}'
Handler.PAGES = pages(other_base)
Other.PAGES = {}


def visit(s, path, wait):
    s.send(('\x0c' + base + path + '\r').encode())
    s.wait_loaded(base + path, 60)
    s.wait_for(wait, 60)


with tempfile.TemporaryDirectory(prefix='metis-modules-') as data:
    s = Session(data)
    try:
        s.wait_for('Create profile')
        s.send(b'mod\r')
        s.wait_for('Welcome to Metis')
        # Lazy graph: nothing preloaded, both modules are fetched on demand through the broker.
        visit(s, '/empty', 'EMPTY_0_REFUSED')
        for path in ('/static-empty.js', '/dynamic-empty.js', '/missing.js'):
            assert requested.count(path) == 1, requested
        visit(s, '/lazy', 'GRAPH_OK_LEAF')
        assert '/lib/dep.js' in requested and '/lib/leaf.js' in requested, requested
        start = len(other_headers)
        visit(s, '/results', 'Still searching')
        s.send(b'1\r')
        s.wait_loaded(base + '/watch')
        s.wait_for('LOCAL_WATCH_TITLE')
        assert '[video]' in s.screen_text() and 'Still searching' not in s.screen_text()
        assert '/watch' not in requested and requested.count('/title') == 1, requested
        assert sorted(other_headers[start:]) == [
            ('/private-view.js', None, None), ('/view.js', None, None)
        ], other_headers[start:]
        # A cross-origin module needs Access-Control-Allow-Origin; without it nothing runs.
        visit(s, '/cors-no', 'VISIBLE_NO')
        assert 'LEAKED_NO' not in s.screen_text(), 'a cross-origin module without CORS ran'
        visit(s, '/cors-yes', 'CROSS_OK')
        start = len(other_headers)
        visit(s, '/cdn', 'CDN_loaded_1_safe')
        visit(s, '/cdn-csp', 'CDN_BLOCKED_BY_CSP')
        sent = other_headers[start:]
        assert sorted(p for p, _, _ in sent) == sorted(set(CDN) - {'/private.js', '/blocked.js'}), sent
        assert all(origin == base and cookie is None for _, origin, cookie in sent), sent
        # The page CSP applies to module graphs: the blocked import is never requested.
        before = list(requested)
        visit(s, '/csp', 'VISIBLE_CSP')
        assert 'LEAKED_CSP' not in s.screen_text()
        assert '/lib/blocked.js' not in requested[len(before):], 'CSP did not stop a module request'
        # Bare specifiers need an import map, which does not exist: no request, no run.
        before = list(requested)
        visit(s, '/bare', 'VISIBLE_BARE')
        assert 'LEAKED_BARE' not in s.screen_text()
        assert not [p for p in requested[len(before):] if p != '/bare'], requested[len(before):]
        visit(s, '/map', 'MAP_OK_LEAF_LEAF')
        start = len(requested)
        visit(s, '/scoped', 'SCOPED_OK_LEAF:_LEAF:DYNAMIC:DENIED:DENIED')
        actual = requested[start:]
        assert sorted(actual) == sorted([
            '/scoped', '/ui/main.js', '/lib/dep.js', '/lib/leaf.js', '/lib/later.js',
        ]), actual
        visit(s, '/map-cross', 'VISIBLE_MAPX')
        assert 'LEAKED_MAPX' not in s.screen_text(), 'a mapped cross-origin module without CORS ran'
        # Import fan-out is bounded by the per-document module budget.
        before = len(requested)
        visit(s, '/fanout', 'FANOUT_PAGE')
        import time
        time.sleep(8)
        count = len([p for p in requested[before:] if p.startswith('/gen/')])
        assert 0 < count <= 128, f'{count} module requests for one document'
    finally:
        s.close()
print('PASS: lazy module graph, scoped import maps, CORS, CSP, bare specifiers and the per-document module cap through the real broker')
