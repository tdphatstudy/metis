"""Real external-script execution must respect the entire document byte budget."""
import pathlib
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import STRICT, Session, configure


def script(padding, result):
    return b'/*' + padding + b'*/document.getElementById("result").textContent="' + result + b'";'


LARGE = script(b'x' * 1_210_000, b'Large script executed')
SECOND = script(b'x' * 900_000, b'OVERBUDGET SCRIPT RAN')
FOLLOWUP = script(b'x' * 900_000, b'Followup executed')
ENCODED = script(b'\xe9' * 700_000, b'Encoded script executed')


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        mime = 'text/html; charset=utf-8'
        body = b'<h1 id=result>Original document remains</h1>'
        if self.path in ['/large', '/aggregate', '/bad-integrity']:
            integrity = b' integrity="sha256-wrong"' if self.path == '/bad-integrity' else b''
            body += b'<script src="/large.js"' + integrity + b'></script>'
        if self.path in ['/encoded', '/encoded-aggregate']:
            body += b'<script src="/encoded.js"></script>'
        if self.path in ['/aggregate', '/encoded-aggregate', '/bad-integrity']:
            body += b'<script src="/second.js"></script>'
        if self.path in ['/too-big', '/unknown-length']:
            body += b'<script src="' + self.path.encode() + b'.js"></script>'
        if self.path == '/truncated':
            body += b'<script src="/partial.js"></script><script src="/followup.js"></script>'
        if self.path == '/style-first':
            body += b'<link rel="stylesheet" href="/huge.css"><script src="/large.js"></script>'
        if self.path == '/repeat':
            body += b'<script src="/repeat.js"></script>' * 2
        if self.path == '/script-order':
            body += b'''<link rel="stylesheet" href="/huge.css">
                <script src="/first.js"></script><script src="/last.js"></script>'''
        if self.path == '/defer-order':
            body += b'''<script src="/deferred.js" defer></script>
                <script>globalThis.deferredOrder='inline '+document.readyState;</script>'''
        if self.path == '/script-events':
            body += b'''<script>
                const seen=[];
                for(const [id,type] of [['blocked-script','error'],['loaded-script','load']]){
                    const script=document.getElementById(id);
                    script.addEventListener(type,event=>{
                        if(event.target!==script || !event.isTrusted || event.bubbles ||
                           document.currentScript!==null)throw Error('Incorrect script event');
                        seen.push(type);
                    });
                }
                document.addEventListener('DOMContentLoaded',()=>{
                    document.getElementById('result').textContent=seen.join(' ');
                });
                </script>
                <script id="blocked-script" src="/ready.js" integrity="sha256-wrong"></script>
                <script id="loaded-script" src="/ready.js" defer></script>'''
        if self.path == '/dynamic-scripts':
            body += br'''<script nonce="boot">
                const seen=[];
                function add(src, nonce, integrity) {
                    return new Promise(resolve=>{
                        const el=document.createElement('script');
                        el.src=src;
                        if(nonce)el.setAttribute('nonce',nonce);
                        if(integrity)el.integrity=integrity;
                        el.onload=e=>resolve(e.isTrusted && document.currentScript===null?'load':'bad load');
                        el.onerror=e=>resolve(e.isTrusted && document.currentScript===null?'error':'bad error');
                        document.head.appendChild(el);
                    });
                }
                const inert=document.createElement('div');
                inert.innerHTML='<script src="/never-inert.js"><\/script>';
                document.body.appendChild(inert);
                (async()=>{
                    const loaded=await add('/dynamic-ok.js','boot');
                    const blocked=await add('/never-policy.js');
                    const integrity=await add('/dynamic-ok.js','boot','sha256-wrong');
                    const cross=await add('//localhost:'+location.port+'/unshared-script.js','boot');
                    if(loaded==='load' && blocked==='error' && integrity==='error' && cross==='error' && seen.join(',')==='executed'){
                        const large=await add('/dynamic-large.js','boot');
                        document.getElementById('result').textContent='Dynamic scripts verified '+large;
                    }
                })();
                </script>'''
        if self.path == '/dynamic-embed':
            body += b'''<script nonce="boot">
                const seen=[];
                window.addEventListener('error',e=>{
                    if(e.message==='Script error.' && e.error===null)e.preventDefault();
                    else seen.push('unmuted');
                });
                const script=document.createElement('script');
                script.src='//localhost:'+location.port+'/embeddable.js';
                script.setAttribute('nonce','boot');
                script.onload=()=>{
                    if(seen.join(',')==='executed')
                        document.getElementById('result').textContent='Embedded classic script verified';
                };
                document.head.appendChild(script);
                </script>'''
        if self.path == '/dynamic-cors':
            body += b'''<script nonce="boot">
                const seen=[];
                function load(path,mode,nonce='boot'){
                    return new Promise(resolve=>{
                        const script=document.createElement('script');
                        script.src='//localhost:'+location.port+path;
                        script.crossOrigin=mode;
                        script.setAttribute('nonce',nonce);
                        script.onload=()=>resolve('load');
                        script.onerror=()=>resolve('error');
                        document.head.appendChild(script);
                    });
                }
                (async()=>{
                    const loaded=await load('/allowed-cross.js','anonymous');
                    const denied=await load('/denied-cross.js','');
                    const credentials=await load('/never-credentialed.js','use-credentials');
                    const policy=await load('/never-csp.js','anonymous','wrong');
                    if([loaded,denied,credentials,policy].join(' ')==='load error error error' &&
                       seen.join(' ')==='approved')
                        document.getElementById('result').textContent='Anonymous script verified';
                })();
                </script>'''
        if self.path == '/other-origin':
            origin = f'http://localhost:{self.server.server_port}'.encode()
            body += b'<script src="' + origin + b'/other.js"></script>'
            body += b'<link rel="stylesheet" crossorigin href="' + origin + b'/denied.css">'
            body += b'<link rel="stylesheet" crossorigin="anonymous" href="' + origin + b'/allowed.css">'
            # Without `crossorigin` no grant is needed, but the type must still be CSS.
            body += b'<link rel="stylesheet" href="' + origin + b'/open.css">'
            body += b'<link rel="stylesheet" href="' + origin + b'/mislabeled.css">'
            body += b'<p class="open-hide">Ungranted stylesheet should hide this</p>'
            body += b'<link rel="stylesheet" crossorigin="use-credentials" href="' + origin + b'/credentialed.css">'
            body += b'<p class="cross-hide">Cross-origin stylesheet should hide this</p>'
        if self.path == '/other-style-csp':
            origin = f'http://localhost:{self.server.server_port}'.encode()
            body += b'<link rel="stylesheet" href="' + origin + b'/never-style.css">'
        if self.path in ['/denied.css','/allowed.css']:
            origin=f'http://127.0.0.1:{self.server.server_port}'
            assert self.headers.get('Origin') == origin and not self.headers.get('Cookie')
            mime='text/css'
            body=b'.cross-hide {display:none}' if self.path == '/allowed.css' else b'h1 {display:none}'
        if self.path in ['/open.css','/mislabeled.css']:
            assert not self.headers.get('Cookie') and not self.headers.get('Origin')
            mime='text/css' if self.path == '/open.css' else 'text/plain'
            body=b'.open-hide {display:none}' if self.path == '/open.css' else b'h1 {display:none}'
        if self.path == '/template-inert':
            body += b'''<template id="inert"><base href="/wrong-base/"><meta http-equiv="Content-Security-Policy" content="script-src 'none'; style-src 'none'"><style>h1{display:none}</style><link rel="stylesheet" href="/inert-template.css"><script src="/inert-template.js"></script><script>throw new Error('Inert template script ran');</script><p>Invisible template content</p></template><script src="/template-active.js"></script>'''
        if self.path == '/dynamic-style':
            other = f'http://localhost:{self.server.server_port}'.encode()
            body += b'''<p class="added-hide">A rule added later should hide this</p><script nonce="boot">
                const seen={};
                const add=(name,href,integrity)=>{const link=document.createElement('link');link.rel='stylesheet';if(integrity)link.integrity=integrity;
                    const done=type=>{seen[name]=type;if(Object.keys(seen).length===4)
                        document.getElementById('result').textContent='Added styles '+seen.same+' '+seen.kind+' '+seen.other+' '+seen.checked;};
                    link.onload=()=>done('load');link.onerror=()=>done('error');link.href=href;document.head.append(link);};
                add('same','/added.css');add('kind','/added.txt');add('checked','/checked.css','sha256-wrong');add('other','OTHER/never-added.css');
                </script>'''.replace(b'OTHER', other)
        if self.path in ['/added.css', '/added.txt', '/checked.css']:
            mime = 'text/plain' if self.path == '/added.txt' else 'text/css'
            body = b'.added-hide{display:none}' if self.path == '/added.css' else b'h1{display:none}'
        if self.path == '/huge.css':
            mime = 'text/css'
            body = b'/*' + b'x' * 2_000_001 + b'*/'
        if self.path.endswith('.js'):
            mime = 'application/javascript; charset=windows-1252' if self.path == '/encoded.js' else 'application/javascript'
            body = {'/large.js': LARGE, '/second.js': SECOND, '/encoded.js': ENCODED,
                    '/partial.js': b'/*' + b'x' * 600_000, '/followup.js': FOLLOWUP}.get(
                self.path, b'/*' + b'x' * 2_000_001 + b'*/')
            if self.path == '/template-active.js':
                body = b"const template=document.getElementById('inert');if(!(template instanceof HTMLTemplateElement) || template.childNodes.length || template.content.ownerDocument.defaultView!==null)throw new Error('Template boundary');document.getElementById('result').textContent='Template boundaries verified';"
            if self.path == '/repeat.js':
                body = b'globalThis.n=(globalThis.n||0)+1;document.getElementById("result").textContent="Repeated "+globalThis.n;'
            if self.path == '/first.js':
                body = b'globalThis.resourceOrder="first";'
            if self.path == '/last.js':
                body = b'document.getElementById("result").textContent=resourceOrder+" then last";'
            if self.path == '/deferred.js':
                body = b'document.getElementById("result").textContent=deferredOrder+" then deferred "+document.readyState;'
            if self.path == '/ready.js':
                body = b"seen.push('executed');"
            if self.path == '/dynamic-ok.js':
                body = b"if(document.currentScript?.getAttribute('src')==='/dynamic-ok.js')seen.push('executed');"
            if self.path == '/dynamic-large.js':
                body = b'/*' + b'x' * 1_010_000 + b'*/'
            if self.path == '/unshared-script.js':
                body = b"seen.push('unexpected');"
            if self.path == '/embeddable.js':
                assert not self.headers.get('Cookie') and not self.headers.get('Origin')
                body = b"seen.push('executed');throw new Error('Embedded error detail');"
            if self.path in ['/allowed-cross.js','/denied-cross.js']:
                origin=f'http://127.0.0.1:{self.server.server_port}'
                assert self.headers.get('Origin') == origin and not self.headers.get('Cookie')
                body = b"seen.push('approved');" if self.path == '/allowed-cross.js' else b"seen.push('denied');"
        self.send_response(200)
        self.send_header('Content-Type', mime)
        if self.path == '/allowed.css':
            self.send_header('Access-Control-Allow-Origin', origin)
        if self.path == '/other-style-csp':
            self.send_header('Content-Security-Policy', "style-src 'self'")
        if self.path in ['/dynamic-scripts','/dynamic-cors','/dynamic-embed']:
            self.send_header('Content-Security-Policy', "script-src 'nonce-boot'; connect-src 'none'")
        if self.path == '/embeddable.js':
            self.send_header('Cross-Origin-Resource-Policy', 'cross-origin')
        # Another origin may use what it is given, unless the server says otherwise.
        if self.path in ['/unshared-script.js', '/other.js']:
            self.send_header('Cross-Origin-Resource-Policy', 'same-origin')
        if self.path == '/dynamic-style':
            self.send_header('Content-Security-Policy', "style-src 'self'; script-src 'nonce-boot'")
        if self.path == '/allowed-cross.js':
            self.send_header('Access-Control-Allow-Origin',origin)
        if self.path != '/unknown-length.js':
            self.send_header('Content-Length', str(len(body) + (100 if self.path == '/partial.js' else 0)))
        self.end_headers()
        try:
            self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    for limit in [2_000_000, 1_000_000]:
        with tempfile.TemporaryDirectory(prefix='metis-resources-') as data:
            configure(data, 'resource', STRICT + f'[limits]\nresource_bytes = {limit}\n')
            s = Session(data)
            try:
                s.wait_for('Create profile')
                s.send(b'resource\r')
                s.wait_for('Welcome to Metis')
                for path in ['/repeat', '/large', '/aggregate', '/encoded', '/encoded-aggregate', '/bad-integrity', '/too-big', '/unknown-length', '/truncated', '/style-first', '/script-order', '/defer-order', '/script-events', '/dynamic-scripts', '/dynamic-cors', '/dynamic-embed', '/dynamic-style', '/template-inert', '/other-origin', '/other-style-csp']:
                    before = len(server.requests)
                    s.send(('\x0c' + base + path + '\r').encode())
                    s.wait_loaded(base + path)
                    expected = 'Original document remains'
                    if limit == 2_000_000 and path in ['/large', '/aggregate', '/style-first']:
                        expected = 'Large script executed'
                    if limit == 2_000_000 and path in ['/encoded', '/encoded-aggregate']:
                        expected = 'Encoded script executed'
                    if limit == 2_000_000 and path == '/truncated':
                        expected = 'Followup executed'
                    if path == '/repeat':
                        expected = 'Repeated 2'
                    if path == '/script-order':
                        expected = 'first then last'
                    if path == '/defer-order':
                        expected = 'inline loading then deferred interactive'
                    if path == '/script-events':
                        expected = 'error executed load'
                    if path == '/dynamic-scripts':
                        expected = 'Dynamic scripts verified ' + ('load' if limit == 2_000_000 else 'error')
                    if path == '/dynamic-cors':
                        expected = 'Anonymous script verified'
                    if path == '/dynamic-embed':
                        expected = 'Embedded classic script verified'
                    if path == '/template-inert':
                        expected = 'Template boundaries verified'
                    if path == '/dynamic-style':
                        expected = 'Added styles load error error error'
                    s.wait_for(expected)
                    assert 'OVERBUDGET SCRIPT RAN' not in s.screen_text()
                    if path == '/repeat':
                        assert server.requests[before:] == ['/repeat', '/repeat.js'], server.requests[before:]
                    if path == '/dynamic-scripts':
                        assert server.requests[before:] == ['/dynamic-scripts', '/dynamic-ok.js', '/dynamic-ok.js', '/unshared-script.js', '/dynamic-large.js'], server.requests[before:]
                    if path == '/dynamic-cors':
                        assert server.requests[before:] == ['/dynamic-cors', '/allowed-cross.js', '/denied-cross.js'], server.requests[before:]
                    if path == '/dynamic-embed':
                        assert server.requests[before:] == ['/dynamic-embed', '/embeddable.js'], server.requests[before:]
                    if path == '/dynamic-style':
                        s.wait_until(lambda: 'A rule added later' not in s.screen_text(), label='the added rule applied')
                        assert server.requests[before] == path and sorted(server.requests[before + 1:]) == ['/added.css', '/added.txt', '/checked.css'], server.requests[before:]
                    if path == '/other-origin':
                        assert 'Cross-origin stylesheet should hide this' not in s.screen_text()
                        assert 'Ungranted stylesheet should hide this' not in s.screen_text()
                        s.send(b'\x1b[19~')
                        s.wait_for('Cross-origin script refused by its server')
                        s.wait_for('CORS stylesheet response denied')
                        s.wait_for('Cross-origin stylesheet blocked')
                        s.wait_for('Stylesheet MIME type blocked')
                        assert server.requests[before] == '/other-origin' and sorted(server.requests[before + 1:]) == ['/allowed.css', '/denied.css', '/mislabeled.css', '/open.css', '/other.js'], server.requests[before:]
                        s.send(b'\x1b')
                        s.wait_for(expected)
                    if path == '/other-style-csp':
                        assert server.requests[before:] == ['/other-style-csp'], server.requests[before:]
                        s.send(b'\x1b[19~')
                        s.wait_for('Resource blocked by CSP')
                        s.send(b'\x1b')
                        s.wait_for(expected)
                    if path == '/template-inert':
                        assert server.requests[before:] == ['/template-inert', '/template-active.js'], server.requests[before:]
                        assert 'Invisible template content' not in s.screen_text()
                        s.send(b'\x1b[19~'); s.wait_for('No document warnings')
                        s.send(b'\x1b'); s.wait_for(expected)

                    if path in ['/style-first', '/script-order']:
                        # Subresources download concurrently, so arrival order is not
                        # deterministic. Priority is enforced when the shared budget is
                        # charged, in script-first order; every admitted resource is requested.
                        wanted = ['/large.js', '/huge.css'] if path == '/style-first' else ['/first.js', '/last.js', '/huge.css']
                        # The expected text can still be a previous page's screen while the
                        # requests are in flight, so wait for all of them before comparing.
                        s.wait_until(lambda: len(server.requests[before:]) >= 1 + len(wanted), timeout=20, label='all subresource requests')
                        requests = server.requests[before:]
                        assert requests[0] == path and sorted(requests[1:]) == sorted(wanted), requests
                    # The ordered budget pass still rejects a resource after the shared
                    # limit is spent, even though its download may already be in flight.
                    # The user-visible outcome is asserted by the page text above.
                    # F8 explains the actual resource rejection, rather than hiding
                    # byte/UTF-8/integrity errors behind an indistinguishable warning.
                    if path in ['/too-big', '/unknown-length', '/bad-integrity', '/script-order']:
                        s.send(b'\x1b[19~')
                        detail = 'Resource integrity mismatch' if path == '/bad-integrity' and limit == 2_000_000 else 'Resource exceeds byte limit'
                        s.wait_for(detail)
                        s.wait_for('Subresource unavailable (stylesheet)' if path == '/script-order' else 'Subresource unavailable (script)')
                        s.send(b'\x1b')
                        s.wait_for(expected)
                s.send(('\x0c' + base + '/large\r').encode())
                s.wait_loaded(base + '/large')
                s.wait_for('Large script executed' if limit == 2_000_000 else 'Original document remains')
                s.send(b'q')
                assert s.process.wait(timeout=5) == 0
            finally:
                s.close()
    print('PASS: 1.21 MB scripts, script fetch priority/execution order, aggregate/tightened budgets, charset expansion, failed SRI/partial reads, unknown-length bounds, diagnostics and recovery')
finally:
    server.shutdown()
    server.server_close()
