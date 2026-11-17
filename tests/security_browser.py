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
            body=b'x'*2_000_001
        elif self.path=='/deep':
            body=b'<div>'*300+b'hostile depth'+b'</div>'*300
        elif self.path=='/event-loop':
            body=b"<p>Event loop fallback survived</p><script>document.addEventListener('DOMContentLoaded',()=>{while(true){}})</script>"
        elif self.path=='/timer-loop':
            body=b"<p>Timer loop fallback survived</p><script>setTimeout(()=>{while(true){}},0)</script>"
        elif self.path=='/loop':
            body=b'<p>Loop fallback survived</p><script>while(true){}</script>'
        self.send_response(200)
        self.send_header('Content-Type',mime)
        for k,v in headers.items():self.send_header(k,v)
        self.end_headers()
        try:self.wfile.write(body)
        except (BrokenPipeError,ConnectionResetError):pass
    def log_message(self,*_):pass
server=ThreadingHTTPServer(('127.0.0.1',0),Handler);server.forbidden=0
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
            navigate('/large','Unable to load page')
            navigate('/deep','Unable to load page')
            navigate('/loop','Loop fallback survived')
            navigate('/event-loop','Event loop fallback survived')
            navigate('/timer-loop','Timer loop fallback survived')
            # A failed renderer must not prevent a subsequent safe navigation.
            navigate('/plain','Plain-text sentinel')
            session.send(b'q');assert session.process.wait(timeout=5)==0
        finally:session.close()
finally:server.shutdown();server.server_close()
print('PASS: CSP nonce/hash/eval/meta/forms, SRI, plain MIME, terminal escape, limits and recovery')
