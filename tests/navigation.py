"""Location navigation through the real sandbox, broker, history and cookie policy.

--module-only checks the new pure-JS bridge in the existing sandbox before its
global/protocol integration. The default mode requires actual end-to-end support.
"""
import argparse
import json
import pathlib
import time
import re
import sqlite3
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit
from startup import Session


MODULE = (pathlib.Path(__file__).resolve().parents[1] / 'crates/metis-engine/src/runtime/location.js').read_text()
DATA = b'Location download data\n' * 1024


# Keep an HTTP body or response headers pending until another tab has rendered.
started = threading.Event()
release = threading.Event()
sent = threading.Event()


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        path = urlsplit(self.path).path
        self.server.requests.append((path, self.headers.get('Cookie', '')))
        origin = f'http://127.0.0.1:{self.server.server_port}'
        headers = {}
        title = path
        body = '<h1>Navigation landing</h1>'
        if path == '/held':
            data = b'<h1>Background document ready</h1>'
            self.send_response(200)
            self.send_header('Content-Type', 'text/html')
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            started.set()
            if release.wait(12):
                self.wfile.write(data)
                sent.set()
            return
        elif path == '/previous':
            title = 'Previous title'
            body = '<a href="/forbidden-stale">Previous link</a><form><input name="old"></form>'
        elif path == '/obsolete':
            started.set()
            if release.wait(12):
                self.send_response(302)
                self.send_header('Location', '/forbidden-late')
                self.send_header('Set-Cookie', 'late=1; Path=/')
                self.end_headers()
                sent.set()
            return
        elif path == '/foreground':
            body = """<button id=b>Foreground 0</button><script>
            let clicks=0; const b=document.getElementById('b');
            b.onclick=()=>b.textContent='Foreground '+(++clicks);</script>"""
        elif path == '/module-only':
            initial = {'href': origin + '/module-only#start', 'origin': origin, 'protocol': 'http:',
                       'host': f'127.0.0.1:{self.server.server_port}', 'hostname': '127.0.0.1',
                       'port': str(self.server.server_port), 'pathname': '/module-only', 'search': '', 'hash': '#start'}
            headers['Content-Security-Policy'] = "script-src 'nonce-trusted'"
            body = '''<p id="result">Module pending</p><script nonce="trusted">
                let base='/captured/';const api=(''' + MODULE + ''')(DOMException,Event,''' + json.dumps(initial) + ''',()=>base);
                const check=(value,message)=>{if(!value)throw new Error(message);};
                check(api.location.href===''' + json.dumps(initial['href']) + ''','committed metadata');
                api.location.assign('next');base='/changed/';let request=api.takeNavigation();
                check(request.kind==='assign' && request.target==='next' && request.base==='/captured/' && !api.pending(),'request snapshot');
                api.location.replace('/final');check(api.takeNavigation().kind==='replace','replace kind');
                api.location.reload();request=api.takeNavigation();check(request.kind==='reload' && request.target==='' && request.base===null,'reload');
                const event=api.commit({...''' + json.dumps(initial) + ''',href:''' + json.dumps(origin + '/module-only#done') + ''',hash:'#done'});
                check(event instanceof Event && event instanceof api.HashChangeEvent && event.oldURL.endsWith('#start') && event.newURL.endsWith('#done') && api.location.hash==='#done','hash commit');
                let rejected=0;try{api.location.hash='#unsupported';}catch(error){if(error.name==='NotSupportedError')rejected++;}
                try{api.location.assign('é'.repeat(4097));}catch(error){if(error.name==='QuotaExceededError')rejected++;}
                check(rejected===2 && !api.pending(),'explicit unsupported/quota');
                document.getElementById('result').textContent='Location module verified under CSP';</script>'''
        elif path == '/http-redirect':
            self.send_response(302); self.send_header('Location', '/metadata?value=1#start'); self.end_headers(); return
        elif path == '/timer-auto':
            body = '<h1>Timer source</h1><script>setTimeout(()=>{window.location="/landing";},100)</script>'
        elif path == '/initial-assign':
            body = '<h1>Initial assign source</h1><script>location.href="/landing"</script>'
        elif path == '/event-default':
            body = '<h1>Event default source</h1><a id="go" href="/forbidden">Script supersedes default</a><script>document.getElementById("go").onclick=()=>{location.href="/landing";};</script>'
        elif path == '/start':
            body = '<h1>Navigation start</h1>'
        elif path == '/metadata':
            body = '''<base href="/other-base/"><p id="result">Metadata pending</p><script>
                if(window.location!==document.location || !(location instanceof Location) || document.URL!==location.href || document.documentURI!==location.href || location.pathname!=='/metadata' || location.search!=='?value=1' || location.hash!=='#start')throw new Error('Location metadata');
                document.getElementById('result').textContent='Final document URL metadata verified';</script>'''
        elif path in ('/assign', '/replace'):
            method = path[1:]
            body = f'''<h1>{method.title()} source</h1><a id="go" href="/forbidden">Go by script</a><script>
                document.getElementById('go').addEventListener('click',event=>{{event.preventDefault();location.{method}('/landing');}});</script>'''
        elif path == '/auto':
            body = '<h1>Automatic source</h1><script>location.replace("/landing")</script>'
        elif path == '/reload':
            count = sum(route == '/reload' for route, _ in self.server.requests)
            body = f'''<base href="/wrong/"><h1>Reload response {count}</h1><a id="reload" href="/forbidden">Reload by script</a><script>
                document.getElementById('reload').addEventListener('click',event=>{{event.preventDefault();location.reload();}});</script>'''
        elif path == '/base-snapshot':
            body = '''<base id="base" href="/first/"><h1>Base snapshot source</h1><a id="go" href="/forbidden">Navigate with base</a><script>
                document.getElementById('go').addEventListener('click',event=>{event.preventDefault();location.assign('landing');document.getElementById('base').setAttribute('href','/later/');});</script>'''
        elif path == '/first/landing':
            body = '<h1>Request-time base verified</h1>'
        elif path == '/base-blocked':
            headers['Content-Security-Policy'] = "base-uri 'none'"
            body = '''<base href="/forbidden/"><h1>Blocked base source</h1><a id="go" href="/forbidden">Navigate fallback</a><script>
                document.getElementById('go').addEventListener('click',event=>{event.preventDefault();location.assign('landing');});</script>'''
        elif path == '/short':
            self.send_response(302)
            self.send_header('Location', '/app/home')
            self.end_headers()
            return
        elif path == '/app/home':
            body = """<p id="route">App opened</p><script>
                history.replaceState({name:'Home'}, '');
                history.pushState({name:'Next'}, '', 'next');
                let visits = 0;
                onpopstate = e => document.getElementById('route').textContent =
                    e.state.name + ' visit ' + (++visits) + ' at ' + location.pathname;
                </script>"""
        elif path == '/static/links':
            body = '''<base href="assets/"><a href="next">Open static link</a>
                <script>history.pushState(null,'','/items/one');
                if(document.querySelector('base').getAttribute('href')!=='assets/' ||
                   document.querySelector('a').href!==location.origin+'/static/assets/next')
                    throw Error('Unexpected link address');</script>'''
        elif path in ('/loc/start', '/static/start', '/denied/start'):
            if path == '/denied/start':
                headers['Content-Security-Policy'] = "base-uri 'none'"
            body = '' if path == '/loc/start' else '<base href="assets/">'
            body += """<script>
                history.pushState(null,'','/items/one');
                location.assign('next');
                history.replaceState(null,'','/basket/current');
                </script>"""
        elif path in ('/items/next', '/static/assets/next'):
            body = '<p>Captured destination ' + path + '</p>'
        elif path in ('/blocked/base', '/dynamic/base', '/allowed/base'):
            if path == '/blocked/base':
                headers['Content-Security-Policy'] = "base-uri 'none'"
            body = '<base href="assets/"><p id="out">Pending requests</p>' if path != '/dynamic/base' else '<p id="out">Pending requests</p>'
            body += """<script>
                const tag=document.querySelector('base') || document.createElement('base');
                history.pushState(null,'','/items/one');
                if(!tag.parentNode){tag.href='assets/';document.head.appendChild(tag);}
                const request=new Request('product').clone(), stock=new XMLHttpRequest();
                stock.open('GET','stock');
                history.replaceState(null,'','/basket/current');
                tag.href='/forbidden/';
                setTimeout(async()=>{
                    const price=new Promise(resolve=>stock.onload=()=>resolve(stock.responseText));
                    stock.send();
                    const name=await (await fetch(request)).text();
                    document.getElementById('out').textContent='Captured '+name+' '+await price;
                },100);
                </script>"""
        elif path == '/spa-start':
            body = """<p id="result">Waiting for application data</p><script>
                history.pushState({},'', '/items/one?view=detail#top');
                const request=new Request('product');
                const xhr=new XMLHttpRequest();
                xhr.open('GET','stock');
                const first=document.URL;
                history.replaceState({},'', '/basket/current');
                if(first!==location.origin+'/items/one?view=detail#top' ||
                    request.url!==location.origin+'/items/product' ||
                    location.pathname!=='/basket/current' || document.baseURI!==location.href)
                    throw Error('stale route');
                const stock=new Promise(resolve=>xhr.onload=()=>resolve(xhr.responseText));
                xhr.send();
                Promise.all([fetch(request).then(r=>r.text()),stock,fetch('summary').then(r=>r.text())])
                    .then(rows=>document.getElementById('result').textContent=rows.join(' '));
                </script>"""
        elif path in ('/items/product', '/items/stock', '/basket/summary',
                      '/allowed/assets/product', '/allowed/assets/stock',
                      '/items/assets/product', '/items/assets/stock'):
            self.send_response(200)
            self.send_header('Content-Type', 'text/plain')
            self.end_headers()
            self.wfile.write(path.encode())
            return
        elif path == '/routes':
            body = """<h1>Routes fixture</h1>
                <a href="/forbidden-route" id="open">Open route</a>
                <button id="back">Script back</button>
                <button id="forward">Script forward</button>
                <a id="relative" href="details">Relative route</a>
                <p id="route">Start</p><p id="events">No hash event</p><script>
                const by=id=>document.getElementById(id);
                const show=()=>{by('route').textContent=history.state.name+' '+location.pathname+location.search+location.hash+
                    ' '+history.length+' entries '+visits+' visits';};
                let visits=0,hashes=0;
                history.replaceState({name:'Original'},'');
                by('open').addEventListener('click',event=>{
                    event.preventDefault();
                    class Route {constructor(name){this.name=name;}}
                    history.pushState(new Route('Draft'),'','/spa/first#draft');
                    history.replaceState(new Route('Saved'),'','second?from=app#saved');
                    for(const bad of ['file:///tmp/a','https://invalid.example/','http://user@'+location.host+'/bad']){
                        try{history.pushState({},'',bad);throw Error('route allowed');}
                        catch(e){if(e.name!=='SecurityError')throw e;}
                    }
                    if(document.URL!==location.href || document.baseURI!==location.href ||
                        by('relative').href!==location.origin+'/spa/details')throw Error('route metadata');
                    show();
                });
                by('back').addEventListener('click',()=>history.back());
                by('forward').addEventListener('click',()=>history.forward());
                onpopstate=event=>{
                    if(!event.isTrusted || event.state!==history.state)throw Error('invalid popstate');
                    ++visits;show();
                };
                onhashchange=event=>{
                    if(!event.isTrusted || event.newURL!==location.href)throw Error('invalid hashchange');
                    by('events').textContent='Hash after popstate '+visits+' count '+(++hashes);
                };
                </script>"""
        elif path == '/route-default':
            body = """<a href="/landing" id="plain">Follow after state</a><script>
                document.getElementById('plain').addEventListener('click',()=>{
                    history.replaceState({visited:true},'','/changed');
                });
                </script>"""
        elif path == '/state-history':
            body = """<p id="state">State history pending</p><script>
                const state=document.getElementById('state');
                history.replaceState({value:'first'},'');
                history.pushState({value:'second'},'');
                onpopstate=event=>{
                    if(!event.isTrusted || event.state.value!=='first' || history.length!==2)
                        throw new Error('Incorrect state traversal');
                    state.textContent='State history retained document';
                };
                history.back();
                </script>"""
        elif path == '/hash':
            body = '''<base href="/ignored/"><p id="state">Hash pending</p><a id="go" href="/forbidden">Change fragment</a><p id="count">Hash count 0</p><script>
                let count=0,events=0;document.getElementById('state').textContent='Hash initial '+location.hash;
                addEventListener('hashchange',event=>{if(!(event instanceof HashChangeEvent) || event.target!==window)throw new Error('hash event identity');document.getElementById('state').textContent='Hash event '+(++events)+' '+location.hash;});
                document.getElementById('go').addEventListener('click',event=>{event.preventDefault();document.getElementById('count').textContent='Hash count '+(++count);location.hash='done';});</script>'''
        elif path.startswith('/blocked/'):
            kind = path.rsplit('/', 1)[1]
            target = {'file': 'file:///etc/passwd', 'javascript': 'javascript:document.title="executed"',
                      'data': 'data:text/html,forbidden', 'credentials': origin.replace('://', '://user:password@') + '/forbidden'}[kind]
            body = '''<h1>Blocked navigation keeps document</h1><a id="probe" href="/forbidden">Blocked probe 0</a><script>
                let count=0;document.getElementById('probe').addEventListener('click',event=>{event.preventDefault();document.getElementById('probe').textContent='Blocked probe '+(++count);});
                location.assign(''' + json.dumps(target) + ''');</script>'''
        elif path == '/set-strict':
            headers['Set-Cookie'] = 'nav_strict=private; SameSite=Strict; Path=/'
            body = '<h1>Navigation cookie set</h1>'
        elif path == '/cross-source':
            body = f'''<base href="{origin}/"><h1>Cross-site script source</h1><a id="go" href="/forbidden">Cross-site navigate</a><script>
                document.getElementById('go').addEventListener('click',event=>{{event.preventDefault();location.assign('/cross-landing');}});</script>'''
        elif path == '/cross-landing':
            body = '<h1>Cross-site cookie policy preserved</h1>' if 'nav_strict=' not in self.headers.get('Cookie', '') else '<h1>Strict cookie leaked</h1>'
        elif path in ('/automatic-a', '/automatic-b'):
            target = '/automatic-b' if path.endswith('a') else '/automatic-a'
            body = f'<h1>Automatic document</h1><script>location.replace({json.dumps(target)})</script>'
        elif path == '/attachment-source':
            body = '''<h1>Attachment source</h1><a id="go" href="/forbidden">Attachment count 0</a><script>
                let count=0;document.getElementById('go').addEventListener('click',event=>{event.preventDefault();document.getElementById('go').textContent='Attachment count '+(++count);location.assign('/file');});</script>'''
        elif path == '/file':
            self.send_response(200); self.send_header('Content-Type', 'application/octet-stream')
            self.send_header('Content-Disposition', 'attachment; filename=navigation.bin'); self.send_header('Content-Length', str(len(DATA)))
            self.end_headers(); self.wfile.write(DATA); return
        self.send_response(200); self.send_header('Content-Type', 'text/html; charset=utf-8')
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers(); self.wfile.write(('<!doctype html><title>' + title + '</title>' + body).encode())

    def log_message(self, *_):
        pass


parser = argparse.ArgumentParser()
parser.add_argument('--module-only', action='store_true')
args = parser.parse_args()
server = ThreadingHTTPServer(('127.0.0.1', 0), Handler); server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    with tempfile.TemporaryDirectory(prefix='metis-navigation-') as data:
        session = Session(data)
        def visit(path, expected):
            session.send(('\x0c' + base + path + '\r').encode()); session.wait_loaded(base + path); session.wait_for(expected)
        try:
            session.wait_for('Create profile'); session.send(b'nav\r'); session.wait_for('Welcome to Metis')
            if args.module_only:
                visit('/module-only', 'Location module verified under CSP')
            else:
                visit('/previous', 'Previous link')
                session.send(('\x0c' + base + '/held\r').encode())
                assert started.wait(5), 'slow body did not start'
                session.wait_for('Fetching page')
                assert 'Previous' not in session.screen_text()
                session.send(b'f1\rO\x1b[19~')
                session.wait_for('Waiting for the new page')
                session.send(b'\x1b')
                session.wait_for('Opening 127.0.0.1')
                assert not any(path == '/forbidden-stale' for path, _ in server.requests)
                session.send(b'\x14')
                session.wait_for('Welcome to Metis')
                session.send((base + '/foreground\r').encode())
                session.wait_for('Foreground 0', 6)
                session.send(b'\r')
                session.wait_for('Foreground 1')
                release.set()
                assert sent.wait(5)
                # A background completion must not replace the foreground VM.
                time.sleep(.3)
                session.send(b'\r')
                session.wait_for('Foreground 2')
                # Visiting Home in another tab must not restart the script.
                session.send(b'\x14')
                session.wait_for('Welcome to Metis')
                session.send(b'\x17')
                session.wait_for('Foreground 2')
                session.send(b'\r')
                session.wait_for('Foreground 3')
                session.send(b'\x1b[17~')
                session.wait_for('Background document ready')
                assert sum(path == '/held' for path, _ in server.requests) == 1
                for close in (False, True):
                    started.clear()
                    release.clear()
                    sent.clear()
                    session.send(('\x0c' + base + '/obsolete\r').encode())
                    assert started.wait(5)
                    if close:
                        session.send(b'\x17')
                        session.wait_for('Foreground')
                    else:
                        visit('/start', 'Navigation start')
                    release.set()
                    assert sent.wait(5)
                    time.sleep(.2)
                    visit('/landing', 'Navigation landing')
                    assert 'late=1' not in server.requests[-1][1], server.requests
                    assert not any(path == '/forbidden-late' for path, _ in server.requests)
                visit('/metadata?value=1#start', 'Final document URL metadata verified')
                session.send(('\x0c' + base + '/http-redirect\r').encode()); session.wait_loaded(base + '/metadata?value=1#start'); session.wait_for('Final document URL metadata verified')
                session.send(('\x0c' + base + '/timer-auto\r').encode()); session.wait_loaded(base + '/landing'); session.wait_for('Navigation landing')
                visit('/event-default', 'Event default source'); session.send(b'\r'); session.wait_loaded(base + '/landing'); session.wait_for('Navigation landing')
                visit('/start', 'Navigation start'); visit('/assign', 'Assign source')
                session.send(b'\r'); session.wait_loaded(base + '/landing'); session.wait_for('Navigation landing')
                session.send(b'\x1b[1;3D'); session.wait_loaded(base + '/assign'); session.wait_for('Assign source')
                visit('/start', 'Navigation start'); visit('/replace', 'Replace source')
                session.send(b'\r'); session.wait_loaded(base + '/landing'); session.wait_for('Navigation landing')
                session.send(b'\x1b[1;3D'); session.wait_loaded(base + '/start'); session.wait_for('Navigation start')
                session.send(('\x0c' + base + '/auto\r').encode()); session.wait_loaded(base + '/landing'); session.wait_for('Navigation landing')
                visit('/start', 'Navigation start'); visit('/reload', 'Reload response 1')
                session.send(b'\r'); session.wait_for('Reload response 2')
                session.send(b'\x1b[1;3D'); session.wait_loaded(base + '/start'); session.wait_for('Navigation start')
                visit('/base-snapshot', 'Base snapshot source')
                session.send(b'\r'); session.wait_loaded(base + '/first/landing'); session.wait_for('Request-time base verified')
                visit('/base-blocked', 'Blocked base source')
                session.send(b'\r'); session.wait_loaded(base + '/landing'); session.wait_for('Navigation landing')
                visit('/route-default', 'Follow after state')
                session.send(b'\r')
                session.wait_loaded(base + '/landing')
                session.wait_for('Navigation landing')
                for path in ('/app/home', '/short'):
                    session.send(('\x0c' + base + path + '\r').encode())
                    session.wait_loaded(base + '/app/next')
                    session.wait_for('App opened')
                    before = len(server.requests)
                    session.send(b'\x1b[1;3D')
                    session.wait_for('Home visit 1 at /app/home', 4)
                    session.wait_loaded(base + '/app/home')
                    session.send(b'\x1b[1;3C')
                    session.wait_for('Next visit 2 at /app/next')
                    session.wait_loaded(base + '/app/next')
                    assert len(server.requests) == before, server.requests[before:]
                session.send(('\x0c' + base + '/static/links\r').encode())
                session.wait_loaded(base + '/items/one')
                session.wait_for('Open static link')
                session.send(b'\r')
                session.wait_loaded(base + '/static/assets/next')
                session.wait_for('Captured destination /static/assets/next')
                for start, end in [('/loc/start', '/items/next'),
                                   ('/static/start', '/static/assets/next'),
                                   ('/denied/start', '/items/next')]:
                    before = len(server.requests)
                    session.send(('\x0c' + base + start + '\r').encode())
                    session.wait_loaded(base + end)
                    session.wait_for('Captured destination ' + end)
                    assert [path for path, _ in server.requests[before:]] == [start, end]
                for start, prefix in [('/blocked/base', '/items/'),
                                      ('/allowed/base', '/allowed/assets/'),
                                      ('/dynamic/base', '/items/assets/')]:
                    before = len(server.requests)
                    session.send(('\x0c' + base + start + '\r').encode())
                    session.wait_loaded(base + '/basket/current')
                    session.wait_for('Captured ' + prefix + 'product ' + prefix + 'stock')
                    assert sorted(path for path, _ in server.requests[before:]) == sorted([
                        start, prefix + 'product', prefix + 'stock'])
                before = len(server.requests)
                session.send(('\x0c' + base + '/spa-start\r').encode())
                session.wait_loaded(base + '/basket/current')
                session.wait_for('/items/product /items/stock /basket/summary')
                assert sorted(path for path, _ in server.requests[before:]) == [
                    '/basket/summary', '/items/product', '/items/stock', '/spa-start']
                visit('/routes', 'Routes fixture')
                before = len(server.requests)
                session.send(b'\r')
                route = base + '/spa/second?from=app#saved'
                session.wait_loaded(route)
                session.wait_for('Saved /spa/second?from=app#saved 2 entries 0 visits')
                session.wait_for('No hash event')
                # Traverse from the browser and from the page, keeping the same JS heap.
                for n, keys in enumerate((b'\x1b[1;3D', b'\x1b[1;3C', b'2\r', b'3\r'), 1):
                    session.send(keys)
                    session.wait_loaded(base + '/routes' if n % 2 else route)
                    title = 'Original /routes' if n % 2 else 'Saved /spa/second?from=app#saved'
                    session.wait_for(f'{title} 2 entries {n} visits')
                    session.wait_for(f'Hash after popstate {n} count {n}')
                assert len(server.requests) == before, server.requests[before:]
                session.send(b'4\r')
                session.wait_loaded(base + '/spa/details')
                session.wait_for('Navigation landing')
                visit('/state-history', 'State history retained document')
                assert sum(path == '/state-history' for path, _ in server.requests) == 1
                before = sum(path == '/hash' for path, _ in server.requests)
                visit('/hash#start', 'Hash initial #start')
                session.send(b'\r'); session.wait_for('Hash event 1 #done'); session.wait_for('Hash count 1')
                session.send(b'\r'); session.wait_for('Hash count 2')
                assert sum(path == '/hash' for path, _ in server.requests) == before + 1
                session.send(b'\x1b[1;3D'); session.wait_loaded(base + '/hash#start'); session.wait_for('Hash event 2 #start'); session.wait_for('Hash count 2')
                assert sum(path == '/hash' for path, _ in server.requests) == before + 1
                for kind in ['file', 'javascript', 'data', 'credentials']:
                    visit('/blocked/' + kind, 'Blocked navigation keeps document')
                    session.wait_until(lambda: bool(re.search(r'[1-9]\d* warnings', session.screen_lines()[29])) or any(word in session.screen_lines()[29].lower() for word in ['blocked', 'unsupported', 'rejected', 'http(s)']), label='script navigation rejection')
                    session.send(b'\r'); session.wait_for('Blocked probe 1')
                visit('/set-strict', 'Navigation cookie set')
                cross = f'http://localhost:{server.server_port}/cross-source'
                session.send(('\x0c' + cross + '\r').encode()); session.wait_loaded(cross); session.wait_for('Cross-site script source')
                session.send(b'\r'); session.wait_loaded(base + '/cross-landing'); session.wait_for('Cross-site cookie policy preserved')
                before = len(server.requests)
                session.send(('\x0c' + base + '/automatic-a\r').encode())
                session.wait_until(lambda: any(word in session.screen_lines()[29].lower() for word in ['limit', 'cycle', 'loop']) or 'Unable to load page' in session.screen_text(), timeout=30, label='automatic navigation bounded')
                assert len(server.requests) - before <= 10, server.requests[before:]
                visit('/start', 'Navigation start')
                visit('/attachment-source', 'Attachment source')
                session.send(b'\r'); session.wait_for('Downloads ·'); session.wait_for('Completed')
                database = pathlib.Path(data, 'metis/nav/browser.sqlite')
                saved = ''
                for _ in range(100):
                    with sqlite3.connect(database) as connection:
                        row = connection.execute('SELECT path FROM downloads ORDER BY id DESC LIMIT 1').fetchone()
                    saved = row[0] if row else ''
                    if saved and pathlib.Path(saved).is_file():
                        break
                    time.sleep(0.1)
                assert pathlib.Path(saved).read_bytes() == DATA
                session.send(b'\x1b'); session.wait_until(lambda: 'Downloads ·' not in session.screen_text() and 'Attachment count 1' in session.screen_text(), label='the page after closing downloads, count 1')
                session.send(b'\r'); session.wait_for('Downloads ·')
                # The first file is already listed as completed; quitting before the second is asks first.
                session.wait_until(lambda: session.screen_text().count('Completed') == 2, label='both files completed')
                session.send(b'\x1b'); session.wait_until(lambda: 'Downloads ·' not in session.screen_text() and 'Attachment count 2' in session.screen_text(), label='the page after closing downloads, count 2')
                assert not any(path.startswith('/forbidden') or path.startswith('/later/') or path.startswith('/wrong/') for path, _ in server.requests)
            session.send(b'q'); assert session.process.wait(timeout=5) == 0
        finally:
            session.close()
    print('PASS: Location module under nonce CSP' if args.module_only else 'PASS: Location metadata, assign/replace/reload/automatic navigation, request-time base/CSP, fragments/events/VM/back stack, scheme/credential rejection, cookies, loops, attachments and recovery')
finally:
    release.set()
    server.shutdown(); server.server_close()
