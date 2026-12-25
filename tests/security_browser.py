"""Security acceptance against a local origin, through the real sandbox/TUI."""
import base64
import hashlib
import tempfile
import threading
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from startup import Session

SCRIPT=b"document.getElementById('result').textContent='Integrity script allowed';"
HASH=base64.b64encode(hashlib.sha256(SCRIPT).digest()).decode()
class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        body=self.rfile.read(int(self.headers.get('Content-Length','0')))
        self.server.beacons.append((self.path,self.headers.get('Content-Type'),body))
        self.send_response(204)
        self.end_headers()
    def do_HEAD(self):
        self.server.media_probes.append((self.path,self.headers.get("Cookie")))
        self.send_response(200)
        self.send_header('Content-Type','audio/ogg' if self.path=='/fixture.ogg' else 'text/html')
        self.end_headers()
    def do_GET(self):
        headers={};mime='text/html';body=b'<p>Security fixture</p>'
        if self.path=='/plain':
            mime='text/plain';body=b"<p>Plain-text sentinel</p><script>document.title='PLAINTEXTSCRIPTEXECUTED';</script>"
        elif self.path=='/nonce':
            headers['Content-Security-Policy']="script-src 'nonce-trusted'; style-src 'none'"
            body=b"<p id='result'>initial</p><script>document.getElementById('result').textContent='Untrusted inline ran';</script><script nonce='trusted'>try { eval(\"document.title='unsafe'\"); }catch(e){document.getElementById('result').textContent='Nonce allowed eval blocked';}</script>"
        elif self.path=='/integrity':
            headers['Content-Security-Policy']=f"script-src 'sha256-{HASH}'"
            body=f"<p id='result'>initial</p><script src='/trusted.js' integrity='sha256-{HASH}'></script>".encode()
        elif self.path=='/sloppy-csp':
            headers['Content-Security-Policy']="script-src 'nonce-trusted'"
            body=b'''<p id="result">CSP check pending</p><script nonce="trusted">
                metisSloppyUnderCsp=7;let blocked=0;
                function legacyConstructor(){return arguments.callee.constructor('return 1');}
                for(const compile of [()=>eval('1'),()=>Function('return 1'),legacyConstructor,
                    ()=>Object.getPrototypeOf(async function(){}).constructor('return 1'),
                    ()=>Object.getPrototypeOf(function*(){}).constructor('return 1'),
                    ()=>Object.getPrototypeOf(async function*(){}).constructor('return 1')]){
                    try{compile();throw new Error('CSP compilation bypass');}catch(error){if(error instanceof EvalError)blocked++;else throw error;}
                }
                if(blocked!==6 || window.metisSloppyUnderCsp!==7)throw new Error('CSP/sloppy behavior');
                document.querySelector('p[id=result]').textContent='Sloppy script preserved CSP';
                </script>'''
        elif self.path=='/typed-resources':
            body=b"""<link rel="stylesheet" href="/same-resource">
                <p id="typed">Loading typed resources</p>
                <script src="/same-resource"></script>
                <script>document.getElementById("typed").textContent=globalThis.executedCSS?
                    "Unexpected stylesheet execution":"CSS script isolation verified";</script>"""
        elif self.path=='/same-resource':
            mime='text/css'
            body=b"globalThis.executedCSS=true;"
        elif self.path=='/bad-integrity':
            body=b"<p id='result'>Integrity mismatch blocked</p><script src='/trusted.js' integrity='sha256-wrong'></script>"
        elif self.path=='/html-fragment':
            headers['Content-Security-Policy']="script-src 'nonce-trusted'; style-src 'none'"
            body=b'''<div id="host"></div><p id="result">Fragment security pending</p><script nonce="trusted">
                const template=document.createElement('template');globalThis.fragmentUnexpected=0;
                template.innerHTML='<p>Parsed content survived CSP</p><script nonce="trusted">fragmentUnexpected=1<'+'/script><button onclick="fragmentUnexpected=2">Fragment action</button>';
                const host=document.getElementById('host');host.append(template.content);
                host.querySelector('button').addEventListener('click',event=>{if(!event.isTrusted || fragmentUnexpected!==0)throw new Error('Fragment trust/CSP');document.getElementById('result').textContent='Fragment scripts stayed inert';});
                let rejected=0;for(const text of ['x'.repeat(1048577),'<b>'.repeat(270)]){try{host.innerHTML=text;}catch(error){if(error.name==='QuotaExceededError')rejected++;else throw error;}}
                if(rejected!==2 || !host.querySelector('button') || fragmentUnexpected!==0)throw new Error('Fragment quota atomicity');
                try{Function('fragmentUnexpected=3');throw new Error('CSP bypass');}catch(error){if(!(error instanceof EvalError))throw error;}
                document.getElementById('result').textContent='Fragment quota and CSP preserved';
                </script>'''
        elif self.path=='/trusted.js':
            mime='application/javascript';body=SCRIPT
        elif self.path=='/blocked-form':
            headers['Content-Security-Policy']="form-action 'none'"
            body=b"<p>Blocked form fixture</p><form action='/must-not-submit'><button>Submit</button></form>"
        elif self.path=='/must-not-submit':
            self.server.forbidden+=1
        elif self.path=='/meta':
            body=b"<meta http-equiv='Content-Security-Policy' content=\"script-src 'none'\"><p id='result'>Meta policy enforced</p><script>document.getElementById('result').textContent='Meta policy bypassed';</script>"
        elif self.path=='/style-breakout':
            body=b'''<style id="dynamic"></style><p>Stylesheet raw text guarded</p><a href="/plain">Safe navigation</a><script>
                const style=document.getElementById('dynamic');
                style.appendChild(document.createTextNode('/* </sty'));
                style.appendChild(document.createTextNode('LE><a href="/must-not-submit">Injected link</a> */ p > [title="a&b"]{color:lime}'));
                </script>'''
        elif self.path=='/control':
            body=b"<p id='result'>initial</p><script>document.getElementById('result').textContent='Escape-safe '+String.fromCharCode(27)+']52;c;secret'+String.fromCharCode(7);</script>"
        elif self.path=='/style-roundtrip':
            body=b'''<style>#host > [title="a&b"]{color:lime}</style><div id="host"><p title="a&amp;b">Raw style remains readable</p></div><style id="dynamic"></style><script>
                const style=document.getElementById('dynamic');
                style.appendChild(document.createTextNode('/* </sty'));
                style.appendChild(document.createTextNode('LE><a href="/injected">Injected stylesheet markup</a> */ #host > p{background:navy}'));
                </script>'''
        elif self.path=='/selector-control':
            body=b"<p>Selector failure remains readable</p><script>document.querySelector('[x'+String.fromCharCode(27)+']52;c;secret'+String.fromCharCode(7))</script>"
        elif self.path=='/large':
            body=(b'<p id=large>Oversized page start</p><script>document.getElementById("large").textContent="Oversized script ran"</script>'
                  b'<p hidden>'+b'x'*4_000_000+b'</p><p>Past the limit</p>')
        elif self.path=='/deep':
            body=b'<div>'*300+b'hostile depth'+b'</div>'*300
        elif self.path=='/deep-live':
            body=b'''<main id="root">Deep live fallback</main><script>
                let parent=document.getElementById('root');
                for(let i=0;i<270;i++){
                    const child=document.createElement('div');
                    parent.appendChild(child);
                    parent=child;
                }
                parent.textContent='Oversized DOM rendered';
                </script>'''
        elif self.path=='/deep-live-request':
            body=b'''<main id="root">Deep request fallback</main><script>
                setTimeout(()=>{
                    fetch('/must-not-submit').catch(()=>{});
                    let parent=document.getElementById('root');
                    for(let i=0;i<270;i++){
                        const child=document.createElement('div');
                        parent.appendChild(child);
                        parent=child;
                    }
                    parent.textContent='Oversized timed mutation';
                },100);
                </script>'''
        elif self.path=='/event-loop':
            body=b"<p>Event loop fallback survived</p><script>document.addEventListener('DOMContentLoaded',()=>{while(true){}})</script>"
        elif self.path=='/timer-loop':
            body=b"<p>Timer loop fallback survived</p><script>setTimeout(()=>{while(true){}},0)</script>"
        elif self.path=='/media-probe':
            headers['Content-Security-Policy']="connect-src 'none'; media-src 'self'"
            headers['Set-Cookie']="probe=isolated; Path=/"
            body=b'''<p id="result">Media probe pending</p><script>
                const media=new Audio('/fixture.ogg'), trace=[];
                media.addEventListener('loadstart',()=>trace.push(media.networkState));
                media.addEventListener('suspend',()=>{
                  if(media.readyState!==0 || media.networkState!==1 || media.error!==null ||
                      !media.currentSrc.endsWith('/fixture.ogg') || trace.join()!=='2')
                    throw Error('Incorrect probe state');
                  const bad=new Audio('/wrong-media');
                  bad.addEventListener('error',()=>{
                    if(bad.networkState===3 && bad.error.code===4)
                      document.getElementById('result').textContent='Media probe verified';
                  });
                  bad.load();
                });
                media.load();
                </script>'''
        elif self.path in ('/beacon-page','/beacon-blocked'):
            if self.path=='/beacon-blocked':
                headers['Content-Security-Policy']="connect-src 'none'"
            target='/beacon-received' if self.path=='/beacon-page' else '/beacon-denied'
            confirmation="fetch('/beacon-order-check').catch(()=>document.getElementById('result').textContent='Blocked beacon drained');" if self.path=='/beacon-blocked' else ''
            body=f'''<p id="result">Beacon pending</p><script>
                if(navigator.sendBeacon('{target}','fixture') &&
                  !navigator.sendBeacon('https://different.invalid/beacon','fixture')) {{
                  document.getElementById('result').textContent='Beacon queued';
                  {confirmation}
                }}
                </script>'''.encode()
        elif self.path=='/media-probe-sources':
            body=b'''<p id="result">Media candidates pending</p>
                <audio id="media"><source src="/skip-type" type="text/html">
                <source id="first-candidate" src="/wrong-media"><source src="/fixture.ogg" type="audio/ogg">
                </audio><script>
                const media=document.getElementById('media'), trace=[];
                document.getElementById('first-candidate').addEventListener('error',()=>trace.push('first error'));
                media.addEventListener('loadstart',()=>trace.push('start'));
                media.addEventListener('suspend',()=>{
                  if(media.currentSrc.endsWith('/fixture.ogg') && trace.join(',')==='start,first error')
                    document.getElementById('result').textContent='Media candidates verified';
                });
                media.load();
                </script>'''
        elif self.path=='/media-probe-blocked':
            headers['Content-Security-Policy']="media-src 'none'"
            body=b'''<p id="result">Blocked media pending</p><script>
                const media=new Audio('/blocked-media');
                media.addEventListener('error',()=>{
                  if(media.error.code===4)document.getElementById('result').textContent='Media CSP blocked';
                });
                media.load();
                </script>'''
        elif self.path=='/late-timer-loop':
            body=b'''<p id="result">Late timer fallback</p><a href="/plain">Retained navigation</a><script>
                document.getElementById('result').textContent='Live before timer';
                setTimeout(()=>{fetch('/must-not-submit').catch(()=>{});while(true){}},800);
                </script>'''
        elif self.path=='/loop':
            body=b'<p>Loop fallback survived</p><script>while(true){}</script>'
        self.send_response(200)
        self.send_header('Content-Type',mime)
        for k,v in headers.items():self.send_header(k,v)
        self.end_headers()
        try:self.wfile.write(body)
        except (BrokenPipeError,ConnectionResetError):pass
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.forbidden=0;server.media_probes=[];server.beacons=[]
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-security-') as data:
        session=Session(data)
        try:
            session.wait_for('Create profile');session.send(b'security\r');session.wait_for('Welcome to Metis')
            def navigate(path,expected):
                session.send(f'\x0chttp://127.0.0.1:{server.server_port}{path}\r'.encode());session.wait_for(expected)
            navigate('/plain','Plain-text sentinel')
            assert '<script>' in session.screen_text()
            assert 'PLAINTEXTSCRIPTEXECUTED' not in session.screen_lines()[0]
            navigate('/nonce','Nonce allowed eval blocked')
            assert 'Untrusted inline ran' not in session.screen_text()
            navigate('/sloppy-csp','Sloppy script preserved CSP')
            navigate('/html-fragment','Fragment quota and CSP preserved')
            session.wait_for('Parsed content survived CSP');session.send(b'\r');session.wait_for('Fragment scripts stayed inert')
            navigate('/integrity','Integrity script allowed')
            navigate('/typed-resources','CSS script isolation verified')
            assert 'Unexpected stylesheet execution' not in session.screen_text()
            navigate('/bad-integrity','Integrity mismatch blocked')
            assert 'Integrity script allowed' not in session.screen_text()
            navigate('/meta','Meta policy enforced')
            navigate('/blocked-form','Blocked form fixture');session.send(b'\r');session.wait_for('Form 1/1')
            session.send(b'\r');session.wait_for('blocked or uses an unsupported')
            assert server.forbidden==0
            session.send(b'\x1b')
            navigate('/style-breakout','Stylesheet raw text guarded')
            assert 'Injected link' not in session.screen_text()
            session.send(b'\r');session.wait_for('Plain-text sentinel')
            assert server.forbidden==0
            navigate('/control','Escape-safe')
            assert b'\x1b]52;' not in session.screen_bytes
            navigate('/style-roundtrip','Raw style remains readable')
            assert 'Injected stylesheet markup' not in session.screen_text()
            session.send(b'\x1b[19~');session.wait_for('0 links')
            session.send(b'\x1b');session.wait_for('Raw style remains readable')
            navigate('/selector-control','Selector failure remains readable')
            session.send(b'\x1b[19~');session.wait_for('Invalid selector:')
            assert b'\x1b]52;' not in session.screen_bytes
            session.send(b'\x1b');session.wait_for('Selector failure remains readable')
            navigate('/large','Oversized page start')
            session.send(b'\x1b[19~');session.wait_for('Document exceeds byte limit')
            session.send(b'\x1b');session.wait_for('Oversized page start')
            assert 'Past the limit' not in session.screen_text() and 'script ran' not in session.screen_text()
            navigate('/deep','Unable to load page')
            navigate('/deep-live','Deep live fallback')
            assert 'Oversized DOM rendered' not in session.screen_text()
            session.send(b'\x1b[19~');session.wait_for('JavaScript DOM exceeded limits')
            session.send(b'\x1b');session.wait_for('Deep live fallback')
            navigate('/deep-live-request','Deep request fallback')
            session.wait_for('F8 details')
            session.send(b'\x1b[19~');session.wait_for('JavaScript DOM exceeded limits')
            assert server.forbidden==0
            session.send(b'\x1b');session.wait_for('Deep request fallback')
            navigate('/loop','Loop fallback survived')
            navigate('/event-loop','Event loop fallback survived')
            navigate('/timer-loop','Timer loop fallback survived')
            navigate('/beacon-page','Beacon queued')
            session.wait_until(lambda: bool(server.beacons),label='same-origin beacon received')
            assert server.beacons==[('/beacon-received','text/plain;charset=UTF-8',b'fixture')]
            navigate('/beacon-blocked','Blocked beacon drained')
            navigate('/media-probe','Media probe verified')
            assert len(server.beacons)==1,server.beacons
            navigate('/media-probe-blocked','Media CSP blocked')
            navigate('/media-probe-sources','Media candidates verified')
            assert server.media_probes==[('/fixture.ogg',None),('/wrong-media',None),
                                         ('/wrong-media',None),('/fixture.ogg',None)],server.media_probes
            navigate('/late-timer-loop','Live before timer')
            session.wait_for('F8 details')
            session.send(b'\x1b[19~');session.wait_for('JavaScript background task failed')
            session.wait_for('timer callback deadline')
            assert server.forbidden==0
            session.send(b'\x1b');session.wait_for('Live before timer')
            session.send(b'\r');session.wait_for('Plain-text sentinel')
            session.send(b'q');assert session.process.wait(timeout=5)==0
        finally:session.close()
finally:server.shutdown();server.server_close()
print('PASS: CSP nonce/hash/eval/meta/forms, SRI, plain MIME, terminal escape, limits and recovery')
