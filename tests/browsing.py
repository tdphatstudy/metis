"""Browser workflow test through a real PTY and a local HTTP fixture server."""
from urllib.parse import parse_qs
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import pathlib
import gzip
import json
import os
import tempfile
import threading
import time
from startup import Session

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.identities.append((self.path,self.headers.get('User-Agent'),self.headers.get('Accept-Language')))
        page = (b'<title>First fixture</title><h1>Repository fixture</h1><a href="/next">Open file</a>'
                if self.path != '/next' else
                b'<title>Second fixture</title><pre>fn fixture() {\n    code_sample();\n}</pre>')
        if self.path == '/js':
            page = b"<p id='dynamic'>Before script</p><script>document.getElementById('dynamic').textContent='JavaScript fixture executed';</script>"
        elif self.path == '/loop':
            page = b"<p>Loop fixture survived</p><script>while(true){}</script>"
        mime='text/html; charset=utf-8'
        if self.path == '/after-encoded':
            page = b'clean' if 'Content-Encoding' not in self.headers and 'Content-Type' not in self.headers else b'wrong'
            mime = 'text/plain'
        elif self.path == '/external':
            page=b"<link rel='stylesheet' href='/style.css'><p class='hidden'>Hidden fixture secret</p><p id='external'>before</p><script src='/script.js'></script>"
        elif self.path == '/style.css':
            mime='text/css';page=b'.hidden { display: none; }'
        elif self.path == '/script.js':
            mime='application/javascript';page=b"document.getElementById('external').textContent='External script executed';"
        elif self.path == '/script-link':
            page=b"""<p>Dynamic navigation fixture</p><script>
                const link=document.createElement('a');
                link.href='/next'; link.textContent='Open dynamic result';
                link.className='result candidate';
                const classes=link.classList;
                classes.toggle('candidate',false);
                classes.add('link');
                if([...classes].join(' ')!=='result link' || classes[1]!=='link')
                    throw Error('Incorrect classList iteration');
                if(Array.from(link.attributes,attr=>attr.name).join(',')!=='href,class' ||
                    link.attributes.getNamedItem('href').value!=='/next')
                    throw Error('Incorrect attribute iteration');
                if(link.getAttribute('href')!=='/next' || link.href!==location.origin+'/next' || link.pathname!=='/next')
                    throw Error('Incorrect href reflection');
                document.body.append(link);
                </script>"""
        elif self.path == '/script-video':
            page=b"""<p>Media fixture</p><script>
                const video=document.createElement('video');
                video.title='Runtime video';
                const wide=document.createElement('source');
                wide.src='/wide-video'; wide.media='(min-width: 2000px)';
                const manifest=document.createElement('source');
                manifest.src='/video-manifest'; manifest.type='application/dash+xml';
                const source=document.createElement('source');
                source.src='/chosen-video'; source.type='video/webm';
                video.append(wide,manifest,source);
                document.body.append(video);
                </script>"""
        elif self.path == '/chosen-video':
            mime='text/plain';page=b'Not a video'
        elif self.path == '/xhr-binary':
            page=b"""<p id='binary'>Binary XHR pending</p><script>
                function get(path) {
                    return new Promise((resolve,reject)=>{
                        const xhr=new XMLHttpRequest();
                        xhr.open('GET',path);xhr.responseType='arraybuffer';
                        xhr.onload=()=>resolve(xhr);
                        xhr.onerror=()=>reject(xhr);xhr.send();
                    });
                }
                (async()=>{
                    const payload=await get('/binary-payload');
                    const view=new Uint8Array(payload.response);
                    if(!(payload.response instanceof ArrayBuffer) || view.join(',')!=='0,255,128,192,65')
                        throw Error('Bytes changed');
                    try { payload.responseText;throw Error('Binary text was readable'); }
                    catch(error) { if(error.name!=='InvalidStateError')throw error; }
                    const empty=await get('/binary-empty');
                    if(empty.response.byteLength!==0)throw Error('Empty payload');
                    try { await get('/binary-overflow'); throw Error('Oversized payload loaded'); }
                    catch(xhr) { if(xhr.status!==0 || xhr.response!==null)throw xhr; }
                    document.getElementById('binary').textContent='Binary XHR verified';
                })();
                </script>"""
        elif self.path == '/binary-range':
            if self.headers.get('Range') != 'bytes=1-3':
                self.send_error(400)
                return
            self.send_response(206)
            self.send_header('Content-Type','application/octet-stream')
            self.send_header('Content-Range','bytes 1-3/5')
            self.end_headers()
            self.wfile.write(bytes([255,128,192]))
            return
        elif self.path == '/cors-bytes':
            origin=f'http://127.0.0.1:{self.server.server_port}'
            if self.headers.get('Origin')!=origin or self.headers.get('Cookie') or self.headers.get('Range')!='bytes=1-3':
                self.send_error(400)
                return
            self.send_response(206)
            self.send_header('Content-Type','application/octet-stream')
            self.send_header('Access-Control-Allow-Origin',origin)
            self.send_header('Access-Control-Expose-Headers','Content-Range')
            self.send_header('Content-Range','bytes 1-3/5')
            self.send_header('X-Private','hidden')
            self.send_header('Set-Cookie','cors_write=1; Path=/')
            self.end_headers()
            self.wfile.write(bytes([255,128,192]))
            return
        elif self.path.startswith('/cors-preflight'):
            # Cookies never cross origins, even when the page asks for credentials.
            if self.headers.get('Cookie') or self.headers.get('X-Locale')!='vi':
                self.send_error(400)
                return
            self.send_response(200)
            self.send_header('Content-Type','text/plain')
            self.cors_answer()
            self.send_header('Set-Cookie','cors_write=1; Path=/')
            self.end_headers()
            self.wfile.write(b'preflighted')
            return
        elif self.path == '/cors-seed':
            page=b'<p>CORS cookie seeded</p>'
        elif self.path == '/cors-cookie':
            page=b'<p>CORS cookie isolated</p>' if self.headers.get('Cookie')=='cors_seed=1' else b'<p>Unexpected CORS cookie state</p>'
        elif self.path == '/cors-denied':
            page=b'<p>Unshared response</p>'
        elif self.path.startswith('/binary-'):
            mime='application/octet-stream'
            page={'/binary-payload':bytes([0,255,128,192,65]),
                  '/binary-empty':b'', '/binary-overflow':b'x'*1_048_577}[self.path]
        elif self.path == '/fetch':
            page=br"""<p id='state'>Fetch pending</p><script>
                (async()=>{
                    const original=new Request('/fetch-redirect',{headers:{Accept:'application/json'}});
                    const reply=await fetch(original.clone()), copy=reply.clone();
                    const payload=new Uint8Array([9,0,255,128,7]);
                    const post=new Request('/byte-post',{method:'POST',body:payload.subarray(1,4)});
                    payload.fill(0);
                    if(post.headers.has('content-type') || (await post.clone().bytes()).join(',')!=='0,255,128')
                        throw Error('binary request snapshot');
                    if(!(await fetch(post)).ok)throw Error('binary POST rejected');
                    const compressed = new Uint8Array([31,139,8,0,0,0,0,0,2,3,171,86,202,76,
                        81,178,50,172,5,0,197,248,93,68,8,0,0,0]);
                    const encodedPost=await fetch('/encoded-post',{method:'POST',body:compressed,
                        headers:{'Content-Type':'application/json','Content-Encoding':'gzip'}});
                    if(!encodedPost.redirected || await encodedPost.text()!=='clean')
                        throw Error('encoded POST redirect');
                    const form=new URLSearchParams([['q','a + b'],['q','c']]);
                    if(!(await fetch('/param-post',{method:'POST',body:form})).ok)throw Error('form POST rejected');
                    const direct=new XMLHttpRequest();
                    direct.open('POST','/byte-post');
                    const done=new Promise(resolve=>{direct.onloadend=()=>resolve(direct.status)});
                    direct.send(new DataView(new Uint8Array([0,255,128,9]).buffer,0,3));
                    if(await done!==200)throw Error('XHR POST rejected');
                    try{await fetch('/xhr-forbidden',{method:'POST',body:new Uint8Array(65537)});throw Error('oversize accepted')}
                    catch(e){if(!(e instanceof RangeError))throw e}
                    if(!reply.ok || !reply.redirected || !reply.url.endsWith('/fetch-data') ||
                       reply.headers.get('content-type')!=='application/json' ||
                       (await reply.json()).answer!==42 || !reply.bodyUsed ||
                       !(await copy.text()).includes('42'))throw Error('response metadata');
                    try{await reply.text();throw Error('body reused')}catch(e){if(!(e instanceof TypeError))throw e}
                    try{await fetch('//localhost:'+location.port+'/cors-denied');throw Error('cross origin accepted')}
                    catch(e){if(!(e instanceof TypeError))throw e}
                    if((await fetch('/xhr-status')).ok)throw Error('HTTP error marked successful');
                    const local=await fetch('data:application/json;base64,eyJvayI6dHJ1ZX0#unused');
                    if(local.status!==200 || local.headers.get('content-type')!=='application/json' ||
                        !(await local.json()).ok)throw Error('data response');
                    const large='data:text/plain,'+'x'.repeat(24000);
                    const largeResponse=await fetch(large);
                    if(largeResponse.url!==large || (await largeResponse.text()).length!==24000)throw Error('large data response');
                    for(const target of ['data:text/plain,'+'x'.repeat(65536),'/'+ 'x'.repeat(8192)]){
                      try{new Request(target);throw Error('URL budget not enforced');}
                      catch(error){if(!(error instanceof TypeError))throw error;}
                    }
                    try{await fetch('data:text/plain,'+'\u00e9'.repeat(20000));throw Error('expanded data URL accepted');}
                    catch(error){if(!(error instanceof TypeError))throw error;}
                    const encoded=await fetch('data:application/octet-stream,%00%ff%80+%23');
                    if(new Uint8Array(await encoded.arrayBuffer()).join(',')!=='0,255,128,43,35')
                        throw Error('data bytes');
                    try{await fetch('data:application/json;base64,not*base64');throw Error('invalid data accepted')}
                    catch(e){if(!(e instanceof TypeError))throw e}
                    const canceled=new AbortController(), reason={test:'queued cancellation'};
                    const source=new Request('/xhr-forbidden',{signal:canceled.signal});
                    let aborts=0;
                    canceled.signal.onabort=e=>{if(e.isTrusted)aborts++};
                    const pending=Promise.all([
                        fetch(source.clone()).catch(e=>e),
                        fetch('/xhr-forbidden',{signal:canceled.signal}).catch(e=>e)
                    ]);
                    canceled.abort(reason);canceled.abort();
                    const cancellations=await pending;
                    if(cancellations.some(e=>e!==reason) || aborts!==1 || !source.signal.aborted ||
                        source.signal.reason!==reason)throw Error('queued cancellation');
                    try{source.signal.throwIfAborted();throw Error('signal did not throw')}
                    catch(e){if(e!==reason)throw e}
                    try{await fetch('/xhr-forbidden',{signal:AbortSignal.abort()});throw Error('pre-abort ignored')}
                    catch(e){if(e.name!=='AbortError')throw e}
                    const synthetic=new AbortController();
                    const allowed=fetch('/fetch-data',{signal:synthetic.signal});
                    synthetic.signal.dispatchEvent(new Event('abort'));
                    if(!(await allowed).ok || synthetic.signal.aborted)throw Error('synthetic abort canceled fetch');
                    const anonymous=new Request('/fetch-omit-hop',{credentials:'omit'});
                    const omitted=await fetch(anonymous.clone());
                    if(anonymous.credentials!=='omit' || !omitted.redirected || await omitted.text()!=='omitted')
                        throw Error('credential omission failed');
                    if(await (await fetch('/fetch-cookie-state')).text()!=='seed only')
                        throw Error('cookie not isolated');
                    const raw=await fetch('/binary-payload'), clone=raw.clone();
                    const reader=raw.clone().body.getReader();
                    const chunk=await reader.read();
                    if(chunk.done || chunk.value.join(',')!=='0,255,128,192,65' || !(await reader.read()).done)
                        throw Error('binary reader');
                    chunk.value[0]=9;
                    reader.releaseLock();
                    const bytes=new Uint8Array(await raw.arrayBuffer());
                    if(bytes.join(',')!=='0,255,128,192,65' || !raw.bodyUsed)throw Error('binary fetch');
                    bytes[0]=42;
                    const text=await clone.text();
                    if(text.charCodeAt(0)!==0 || text.slice(1)!=='\uFFFD\uFFFD\uFFFDA')throw Error('UTF-8 replacement');
                    const constructed=new Response('caf\u00e9\uD800');
                    if(new Uint8Array(await constructed.arrayBuffer()).join(',')!=='99,97,102,195,169,239,191,189')
                        throw Error('UTF-8 encoding');
                    const destination=new Uint8Array(4);
                    const progress=new TextEncoder().encodeInto('caf\u00e9',destination);
                    if(progress.read!==3 || progress.written!==3 || destination.join(',')!=='99,97,102,0')
                        throw Error('UTF-8 bounded write');
                    const partial=await fetch(new URL('/binary-range',location.href),{headers:{Range:'bytes=1-3'}});
                    if(partial.status!==206 || partial.headers.get('content-range')!=='bytes 1-3/5' ||
                        new Uint8Array(await partial.arrayBuffer()).join(',')!=='255,128,192')
                        throw Error('partial binary response');
                    const cross='//localhost:'+location.port;
                    const segment=await fetch(cross+'/cors-bytes',{headers:{Range:'bytes=1-3'}});
                    if(segment.type!=='cors' || segment.status!==206 ||
                        segment.headers.get('content-range')!=='bytes 1-3/5' ||
                        segment.headers.get('x-private')!==null || segment.headers.get('set-cookie')!==null ||
                        new Uint8Array(await segment.arrayBuffer()).join(',')!=='255,128,192')
                        throw Error('invalid CORS response');
                    for(const options of [{mode:'same-origin'},{headers:{'X-Unsafe':'1'}},{method:'POST'},
                                          {method:'POST',body:new Uint8Array([0,255])}]){
                        try{await fetch(cross+'/xhr-forbidden',options);throw Error('unsafe request accepted')}
                        catch(e){if(!(e instanceof TypeError))throw e}
                    }
                    const locale={headers:{'X-Locale':'vi'}},include={...locale,credentials:'include'};
                    if(await (await fetch(cross+'/cors-preflight-any',locale)).text()!=='preflighted' ||
                       await (await fetch(cross+'/cors-preflight-credentials',include)).text()!=='preflighted')
                        throw Error('preflight');
                    // A wildcard grant is not enough for credentials, nor is a missing header grant.
                    for(const [path,options] of [['any',include],['refused',locale],['redirect',locale]]){
                        try{await fetch(cross+'/cors-preflight-'+path,options);throw Error('preflight ignored '+path)}
                        catch(e){if(!(e instanceof TypeError))throw e}
                    }
                    const probe=new XMLHttpRequest();probe.open('GET','/binary-range');
                    for(const bad of ['bytes=5-4','bytes=-8','bytes=0-3,9-12','bytes=18446744073709551616-']){
                        try{probe.setRequestHeader('Range',bad);throw Error('invalid byte range accepted')}
                        catch(e){if(e.name!=='SyntaxError')throw e}
                    }
                    document.getElementById('state').textContent='Fetch broker round trip verified';
                })().catch(e=>{document.getElementById('state').textContent='Fetch error '+e.message});
                </script>"""
        elif self.path == '/fetch-redirect':
            self.send_response(302);self.send_header('Location','/fetch-data');self.end_headers();return
        elif self.path == '/fetch-omit-hop':
            if self.headers.get('Cookie'):
                self.send_error(400)
                return
            self.send_response(302)
            self.send_header('Location','/fetch-omit-destination')
            self.send_header('Set-Cookie','omit_redirect=1; Path=/')
            self.end_headers()
            return
        elif self.path == '/fetch-omit-destination':
            self.send_response(200)
            self.send_header('Set-Cookie','omit_destination=1; Path=/')
            self.end_headers()
            self.wfile.write(b'omitted' if not self.headers.get('Cookie') else b'cookie leaked')
            return
        elif self.path == '/fetch-cookie-state':
            cookies=self.headers.get('Cookie','')
            page=b'seed only' if 'omit_seed=1' in cookies and 'omit_redirect=' not in cookies and 'omit_destination=' not in cookies else b'cookie state wrong'
            mime='text/plain'
        elif self.path == '/fetch-data':
            mime='application/json';page=b'{"answer":42}'
        elif self.path == '/xhr-replay':
            page=b"""<a id='wake' href='/xhr-forbidden'>Wake replay realm</a><p id='result'>Replay pending</p>
                <script>
                const output=document.getElementById('result');
                document.getElementById('wake').onclick=e=>e.preventDefault();
                const x=new XMLHttpRequest();
                x.onloadend=()=>{output.textContent=x.status===202?'Startup POST sent':'Startup POST replay suppressed'};
                x.open('POST','/xhr-data');
                x.setRequestHeader('X-Fixture','allowed');
                x.send('value=caf\\u00e9');
                </script>"""
        elif self.path in ('/xhr','/xhr-csp'):
            page=b"""<p id='xhr'>XHR pending</p><script>
              const output=document.getElementById('xhr');
              const check=(ok,msg)=>{if(!ok)throw Error(msg)};
              function call(path,options={}){
                return new Promise((resolve,reject)=>{
                  const x=new XMLHttpRequest(),states=[];let timedOut=false;
                  x.ontimeout=()=>{timedOut=true};
                  x.onreadystatechange=()=>states.push(x.readyState);
                  x.open(options.method||'GET',path);
                  if(options.json)x.responseType='json';
                  x.timeout=options.timeout||0;
                  x.setRequestHeader('Cookie','forged=1');
                  if(options.method){
                    x.setRequestHeader('Content-Type','text/plain');
                    x.setRequestHeader('X-Fixture','allowed');
                  }
                  x.onloadend=e=>{try{
                    check(e.isTrusted && x.readyState===4,'stable completion');
                    resolve({x,states,timedOut});
                  }catch(error){reject(error)}};
                  x.send(options.body);
                });
              }
              async function test(){
                if(location.pathname==='/xhr-csp'){
                  const {x}=await call('/xhr-forbidden');
                  check(x.status===0 && x.responseText==='','CSP connect rejection');
                  const local=await call('data:text/plain,blocked');
                  check(local.x.status===0 && local.x.responseText==='','CSP data URL rejection');
                  output.textContent='XHR CSP blocked before network';
                  return;
                }
                const aborted=new XMLHttpRequest();
                let aborts=0;
                aborted.onabort=()=>aborts++;
                aborted.open('GET','/xhr-forbidden');aborted.send();aborted.abort();
                check(aborts===1 && aborted.readyState===0,'queued abort');
                const {x,states}=await call('/xhr-data',{method:'POST',body:'value=caf\\u00e9',json:true});
                check(x.status===202 && x.response.message==='ok' && states.join(',')==='1,2,3,4','POST JSON and state events');
                check(x.getResponseHeader('X-Fixture')==='received' && x.getResponseHeader('Set-Cookie')===null,'filtered headers');
                const direct=await call('//localhost:'+location.port+'/cors-denied');
                check(direct.x.status===0,'cross-origin request rejection');
                const timeout=await call('/xhr-slow',{timeout:30});
                check(timeout.x.status===0 && timeout.timedOut,'deadline and timeout event');
                const rejected=await call('/xhr-redirect');
                check(rejected.x.status===0,'cross-origin redirect rejection');
                const cookie=await call('/xhr-cookie');
                check(cookie.x.status===200 && cookie.x.responseText==='cookie present','HTTP-only response cookie handled by broker');
                const status=await call('/xhr-status');
                check(status.x.status===403 && status.x.responseText==='forbidden response','HTTP errors remain responses');
                output.textContent='XHR broker round trip verified';
              }
              test().catch(e=>{output.textContent='XHR error '+e.message});
              </script>"""
        elif self.path == '/xhr-slow':
            time.sleep(0.2)
            self.close_connection=True
            return
        elif self.path == '/xhr-redirect':
            self.send_response(302)
            self.send_header('Location',f'http://localhost:{self.server.server_port}/xhr-forbidden')
            self.end_headers()
            return
        elif self.path == '/xhr-cookie':
            mime='text/plain'
            page=b'cookie present' if 'xhr_cookie=bound' in self.headers.get('Cookie','') else b'cookie absent'
        elif self.path == '/xhr-status':
            self.send_response(403)
            self.send_header('Content-Type','text/plain')
            self.end_headers()
            self.wfile.write(b'forbidden response')
            return
        elif self.path == '/computed-css':
            page=b"""<link id='sheet' rel='stylesheet' href='/computed.css'><p id='sample'>Computed size pending</p>
                <p id='extra'>Unstyled content</p><button id='toggle'>Change stylesheet</button>
                <script>
                const style=getComputedStyle(document.documentElement), sample=document.getElementById('sample');
                const sheet=document.getElementById('sheet');let step=0;
                const update=()=>{sample.textContent='Computed size '+style.getPropertyValue('font-size')};
                update();
                matchMedia('(min-width: 800px)').addEventListener('change',update);
                document.getElementById('toggle').addEventListener('click',()=>{
                    switch(++step){
                      case 1:sheet.disabled=true;break;
                      case 2:sheet.disabled=false;sheet.media='print';break;
                      case 3:sheet.media='screen';break;
                    }
                    update();
                    sample.textContent+=' step '+step;
                });
                </script>"""
        elif self.path == '/computed.css':
            mime='text/css'
            page=b':root{font-size:18px}#extra{display:none}@media(min-width:800px){:root{font-size:24px}}'
        elif self.path == '/timing-redirect':
            self.send_response(302);self.send_header('Location','/timing?redirected');self.end_headers();return
        elif self.path.startswith('/timing'):
            time.sleep(0.04)
            page=b"""<p id='timing'>Timing pending</p><script>
                const entries=performance.getEntriesByType('navigation');
                const report=document.getElementById('timing');
                if(location.search){
                  if(entries.length || performance.timing!==undefined)throw Error('Redirect timing leaked');
                  report.textContent='Redirect timing withheld';
                }else{
                  const entry=entries[0];
                  if(entry.entryType!=='navigation' || entry.name!==location.href || entry.startTime!==0 ||
                     entry.responseStart<30 || entry.responseEnd<entry.responseStart ||
                     performance.now()<entry.responseEnd || performance.getEntriesByName(location.href)[0]!==entry)
                      throw Error('Invalid navigation timing');
                  const legacy=performance.timing;
                  if(legacy.navigationStart!==performance.timeOrigin ||
                     legacy.responseStart-legacy.navigationStart!==entry.responseStart ||
                     legacy.responseEnd-legacy.navigationStart!==entry.responseEnd)
                      throw Error('Legacy timing inconsistent');
                  entries.pop();
                  if(performance.getEntries().length!==1 || typeof __metisNavigationTiming!=='undefined')
                      throw Error('Exposed or mutable timing state');
                  report.textContent='Navigation timing verified';
                }
                </script>"""
        elif self.path == '/navigator':
            assert self.headers.get('Accept','').startswith('text/html,'),dict(self.headers)
            page=('''<p id="identity">Navigator pending</p><script>
                if(window.navigator!==navigator || clientInformation!==navigator || !(navigator instanceof Navigator))throw new Error('navigator object');
                if(navigator.userAgent!=='''+json.dumps(self.headers.get('User-Agent'))+''' || navigator.language!=='''+json.dumps(self.headers.get('Accept-Language'))+''')throw new Error('HTTP/JS identity mismatch');
                navigatorIdentitySeen=navigator.userAgent;
                </script><script src="/navigator.js"></script>''').encode()
        elif self.path == '/navigator.js':
            mime='application/javascript'
            page=('''if(navigatorIdentitySeen!=='''+json.dumps(self.headers.get('User-Agent'))+''' || navigator.languages.join(',')!=='''+json.dumps(self.headers.get('Accept-Language'))+''')throw new Error('subresource identity mismatch');
                document.getElementById('identity').textContent='Navigator HTTP identity verified '+navigator.userAgent+' '+navigator.language;''').encode()
        elif self.path == '/fragments':
            self.server.fragment_requests += 1
            page='''<!doctype html><style>
                #cards { display:grid;grid-template-columns:1fr 1fr;gap:2 }
                article { padding:1;background:#123456;color:#f0f8ff }
                </style><div id="cards"></div><p id="state">Fragment pending</p><script nonce="fragment-fixture">
                const cards=document.querySelector('body > #cards'),state=document.getElementById('state');
                const first=document.createElement('article'),second=document.createElement('article');
                first.setAttribute('data-kind','RESULT');second.setAttribute('data-kind','result');
                const action=document.createElement('a');action.setAttribute('href','/should-not-load');action.setAttribute('data-action','swap');action.textContent='Move fragment cards';
                first.append('Tiếng Việt 日本語 ',action);second.textContent='Second fragment card';
                const fragment=new DocumentFragment();fragment.append(first,second);cards.replaceChildren(fragment);
                if(fragment.hasChildNodes() || !action.isConnected || action.getRootNode()!==document)throw new Error('fragment transfer');
                try{cards.replaceChildren(cards);throw new Error('cycle accepted');}catch(error){if(!(error instanceof DOMException) || error.name!=='HierarchyRequestError')throw error;}
                if(cards.firstElementChild!==first)throw new Error('failed operation destroyed cards');
                if(cards.querySelectorAll(':scope > article[data-kind="result" i]:not([hidden])').length!==2 || document.querySelector('script[nonce]').getAttribute('nonce')!=='fragment-fixture')throw new Error('compound selector');
                try{cards.querySelector('article[');throw new Error('invalid selector accepted');}catch(error){if(!(error instanceof DOMException) || error.name!=='SyntaxError')throw error;}
                state.textContent='Fragment ready';let clicks=0;
                cards.querySelector('article > a[data-action=swap]').addEventListener('click',event=>{event.preventDefault();if(event.target.closest('article')!==first)throw new Error('closest article');const moved=document.createDocumentFragment();moved.append(second,first);cards.replaceChildren(moved);if(first.previousElementSibling!==second || moved.firstChild!==null || cards.querySelector('article:nth-child(2) a[data-action=swap]')!==action)throw new Error('move order/fresh selector');state.textContent='Fragment clicks '+(++clicks);});
                </script>'''.encode()
        elif self.path == '/csp':
            page=b"<p id='csp'>CSP intact</p><script>document.getElementById('csp').textContent='CSP broken'</script>"
        elif self.path == '/redirect':
            self.send_response(302);self.send_header('Location','/dir/index');self.end_headers();return
        elif self.path == '/dir/index':
            page=b"<p>Redirect landed</p><a href='file'>Relative file</a>"
        elif self.path == '/dir/file':
            page=b'<p>Relative redirect link resolved</p>'
        if self.path == '/setcookie':
            page=b'<p>Cookies initialized</p>'
        elif self.path == '/cookie':
            page=b'<p>Cookie verified</p>' if 'session_test=1' in self.headers.get('Cookie','') else b'<p>Cookie absent</p>'
        elif self.path == '/persist':
            page=b'<p>Persistent cookie verified</p>' if 'persistent_test=1' in self.headers.get('Cookie','') else b'<p>Persistent cookie absent</p>'
        if self.path == '/form-mutate':
            page=b"""<h1>Survey fixture</h1>
                <form action="/survey-results"><input name="first" value="ok"><input name="extra" id="extra"></form>
                <script>fetch('/release-survey').then(()=>{
                    document.getElementById('extra').remove();
                    document.querySelector('input').setAttribute('aria-label','Remaining field');
                });</script>"""
        if self.path == '/release-survey':
            assert self.server.release_survey.wait(8)
            page=b'ok'
        if self.path == '/survey-results?first=ok':
            page=b'<p>Updated survey received</p>'
        if self.path == '/invalid-form':
            page=b"""<p>Rejected form fixture</p><form method="post" action="ftp://example.invalid/">
                <input name="color" value="red"></form>"""
        if self.path == '/after-invalid':
            page=b'<p>Normal GET after invalid submit</p>'
        if self.path == '/form':
            page=b"<h1>Login fixture</h1><form method='post' action='/submit'><input type='hidden' name='csrf' value='token'><input name='username' required><input type='password' name='password' required><button>Login</button></form>"
        if self.path == '/interactive':
            self.server.interactive_requests += 1
            page=b"""<p id='count'>Clicks 0</p><a id='advance' href='/should-not-load'>Advance</a><button id='increment'>Increment</button><p id='time'>Waiting</p><p id='interval'>Interval pending</p><script>
            let count=0;const increment=e=>{e.preventDefault();document.getElementById('count').textContent='Clicks '+(++count);};
            document.getElementById('advance').addEventListener('click',increment);document.getElementById('increment').addEventListener('click',increment);
            setTimeout(()=>document.getElementById('time').textContent='Delayed timer fired',200);
            let ticks=0;const interval=setInterval(()=>{if(++ticks===3){clearInterval(interval);document.getElementById('interval').textContent='Interval completed';}},60);
            </script>"""
        elif self.path == '/should-not-load':
            self.server.prevented_requests += 1
            page=b'<p>Default navigation was not prevented</p>'
        if self.path == '/script-form':
            page=b"""<p id='feedback'>No input yet</p><form id='live-form' action='/should-not-load' method='post'><input id='live-input' name='name'><button>Send</button></form><script>
            const field=document.getElementById('live-input');field.addEventListener('input',()=>document.getElementById('feedback').textContent='Input event '+field.value);
            document.getElementById('live-form').addEventListener('submit',event=>{event.preventDefault();const data=new FormData(event.target,event.submitter);document.getElementById('feedback').textContent='Submit prevented '+data.get('name');});
            </script>"""
        if self.path == '/strict-check':
            page=b'<p>Strict cookie present</p>' if 'strict_test=1' in self.headers.get('Cookie','') else b'<p>Strict cookie absent</p>'
        elif self.path == '/cross-link':
            page=f"<p>Cross-site link fixture</p><a href='http://127.0.0.1:{self.server.server_port}/strict-check'>Check strict cookie</a>".encode()
        elif self.path == '/setstrict':
            page=b'<p>Strict cookie initialized</p>'
        self.send_response(200)
        self.send_header('Content-Type',mime)
        if self.path == '/fetch':self.send_header('Set-Cookie','omit_seed=1; Path=/')
        if self.path == '/cors-seed':self.send_header('Set-Cookie','cors_seed=1; Path=/')
        if self.path == '/setstrict':self.send_header('Set-Cookie','strict_test=1; SameSite=Strict; Path=/')
        if self.path == '/setcookie':
            self.send_header('Set-Cookie','session_test=1; HttpOnly; SameSite=Lax; Path=/')
            self.send_header('Set-Cookie','persistent_test=1; Max-Age=3600; HttpOnly; SameSite=Lax; Path=/')
        if self.path == '/xhr-csp':
            self.send_header('Content-Security-Policy',"connect-src 'none'")
        if self.path == '/csp':
            self.send_header('Content-Security-Policy',"script-src 'none'")
        self.end_headers()
        self.wfile.write(page)
    def cors_answer(self):
        if self.path.endswith('credentials'):
            self.send_header('Access-Control-Allow-Origin',f'http://127.0.0.1:{self.server.server_port}')
            self.send_header('Access-Control-Allow-Credentials','true')
        else:self.send_header('Access-Control-Allow-Origin','*')
    def do_OPTIONS(self):
        assert self.headers.get('Origin')==f'http://127.0.0.1:{self.server.server_port}' and not self.headers.get('Cookie'),dict(self.headers)
        assert self.headers.get('Access-Control-Request-Method')=='GET' and self.headers.get('Access-Control-Request-Headers').lower() in ('x-locale','x-unsafe'),dict(self.headers)
        redirect=self.path.endswith('redirect')
        self.send_response(307 if redirect else 204)
        if redirect:self.send_header('Location','/cors-preflight-any')
        self.cors_answer()
        if not self.path.endswith('refused'):self.send_header('Access-Control-Allow-Headers','X-Locale')
        self.end_headers()
    def do_POST(self):
        length=int(self.headers.get('Content-Length',0))
        data=self.rfile.read(min(length,65536))
        if self.path == '/encoded-post':
            valid = (self.headers.get('Content-Encoding') == 'gzip' and
                     self.headers.get('Content-Type') == 'application/json' and
                     gzip.decompress(data) == b'{"id":1}')
            self.send_response(303 if valid else 400)
            if valid:
                self.send_header('Location', '/after-encoded')
            self.end_headers()
            return
        if self.path in ('/byte-post','/param-post'):
            if self.path == '/byte-post':
                valid = data == bytes([0,255,128]) and 'Content-Type' not in self.headers
            else:
                valid = (data == b'q=a+%2B+b&q=c' and self.headers.get('Content-Type') ==
                         'application/x-www-form-urlencoded;charset=UTF-8')
            valid = valid and self.headers.get('Origin') == f'http://127.0.0.1:{self.server.server_port}'
            self.send_response(200 if valid else 400)
            self.end_headers()
            return
        received=data.decode(errors="replace")
        if self.path == '/xhr-data':
            self.server.xhr_posts+=1
            valid=(received=='value=café' and self.headers.get('Origin')==f'http://127.0.0.1:{self.server.server_port}'
                   and self.headers.get('X-Fixture')=='allowed' and 'forged=1' not in self.headers.get('Cookie',''))
            self.send_response(202 if valid else 400)
            self.send_header('Content-Type','application/json')
            self.send_header('X-Fixture','received')
            self.send_header('Set-Cookie','xhr_cookie=bound; HttpOnly; SameSite=Strict; Path=/')
            self.end_headers()
            self.wfile.write(b'{"message":"ok"}')
            return
        params=parse_qs(received)
        valid=self.path=='/submit' and params=={'csrf':['token'],'username':['alice'],'password':['topsecret']} and self.headers.get('Origin')==f'http://127.0.0.1:{self.server.server_port}'
        self.send_response(200 if valid else 400)
        self.send_header('Content-Type','text/html')
        self.end_headers()
        self.wfile.write(b'<p>Form submission verified</p>' if valid else b'<p>Invalid form submission</p>')
    def log_message(self, *_):
        pass

server = ThreadingHTTPServer(('127.0.0.1',0),Handler)
server.release_survey=threading.Event()
server.interactive_requests=0
server.fragment_requests=0
server.identities=[]
server.xhr_posts=0
server.prevented_requests=0
threading.Thread(target=server.serve_forever,daemon=True).start()
try:
    with tempfile.TemporaryDirectory(prefix='metis-browser-') as data:
        # Previews are offered only with FFmpeg. The fixture is refused before anything is decoded.
        decoder=pathlib.Path(data,'video-runtime/usr/bin/ffmpeg');decoder.parent.mkdir(parents=True);decoder.touch()
        os.environ['METIS_VIDEO_RUNTIME']=str(decoder.parents[2])
        session=Session(data)
        try:
            session.wait_for('Create profile')
            session.send(b'test\r')
            session.wait_for('Welcome to Metis')
            session.send(f'http://127.0.0.1:{server.server_port}/\r'.encode())
            session.wait_for('Repository fixture')
            session.send(b'\r')
            session.wait_for('code_sample();')
            session.send(b'\x1b[1;3D')  # Alt+Left
            session.wait_for('Repository fixture')
            session.send(b'\x1b[1;3C')  # Alt+Right
            session.wait_for('code_sample();')
            session.send(b'b')
            session.wait_for('Bookmark saved.')
            session.send(b'B')
            session.wait_for('Bookmarks')
            session.send(b'\x14')  # Ctrl+T
            session.wait_for('Welcome to Metis')
            session.send(b'\x17')  # Ctrl+W
            session.wait_for('Bookmarks')
            session.send(b's')
            session.wait_for('Settings')
            session.send(b'\r')
            session.wait_for('Edit setting')
            session.send(f'http://127.0.0.1:{server.server_port}/\r'.encode())
            session.wait_for('Settings saved')
            config=pathlib.Path(data,'config/metis/profiles/test/config.toml')
            assert config.exists() and 'homepage' in config.read_text()
            session.send(b'\x1b')
            session.wait_for('Bookmarks')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/js\r'.encode())
            session.wait_for('JavaScript fixture executed')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/loop\r'.encode())
            session.wait_for('Loop fixture survived')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/external\r'.encode())
            session.wait_for('External script executed')
            assert 'Hidden fixture secret' not in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/script-link\r'.encode())
            session.wait_for('Open dynamic result')
            session.send(b'\r')
            session.wait_for('code_sample();')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/script-video\r'.encode())
            session.wait_for('Runtime video')
            session.send(b'v')
            session.wait_for('Videos in this page')
            session.send(b'\r')
            session.wait_for('Resource is not a video')
            assert any(path=='/chosen-video' for path,_,_ in server.identities)
            assert all(path not in ('/wide-video','/video-manifest') for path,_,_ in server.identities)
            session.send(b'\x1b')
            session.send(f'\x0chttp://localhost:{server.server_port}/cors-seed\r'.encode())
            session.wait_for('CORS cookie seeded')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/fetch\r'.encode())
            session.wait_for('Fetch broker round trip verified')
            session.send(f'\x0chttp://localhost:{server.server_port}/cors-cookie\r'.encode())
            session.wait_for('CORS cookie isolated')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/xhr-binary\r'.encode())
            session.wait_for('Binary XHR verified')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/xhr\r'.encode())
            session.wait_for('XHR broker round trip verified')
            before_replay=server.xhr_posts
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/xhr-replay\r'.encode())
            session.wait_for('Startup POST sent')
            session.send(b'\x14')
            session.wait_for('Welcome to Metis')
            # A second origin forces eviction. A small same-origin page can
            # preserve the first realm and would not exercise replay denial.
            session.send(f'http://localhost:{server.server_port}/cors-seed\r'.encode())
            session.wait_for('CORS cookie seeded')
            session.send(b'\x17')
            session.wait_for('Wake replay realm')
            session.send(b'\r')
            session.wait_for('Startup POST replay suppressed')
            assert server.xhr_posts==before_replay+1,server.xhr_posts
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/xhr-csp\r'.encode())
            session.wait_for('XHR CSP blocked before network')
            assert all(path!='/xhr-forbidden' for path,_,_ in server.identities),server.identities
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/timing\r'.encode())
            session.wait_for('Navigation timing verified')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/timing-redirect\r'.encode())
            session.wait_for('Redirect timing withheld')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/navigator\r'.encode())
            session.wait_for('Navigator HTTP identity verified Metis/')
            assert 'en-US' in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/fragments\r'.encode())
            session.wait_for('Fragment ready')
            session.wait_for('Tiếng Việt 日本語')
            session.wait_for('Second fragment card')
            session.send(b'\r');session.wait_for('Fragment clicks 1')
            session.send(b'\r');session.wait_for('Fragment clicks 2')
            assert server.fragment_requests==1 and server.prevented_requests==0
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/csp\r'.encode())
            session.wait_for('CSP intact')
            assert 'CSP broken' not in session.screen_text()
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/redirect\r'.encode())
            session.wait_for('Redirect landed')
            session.send(b'\r')
            session.wait_for('Relative redirect link resolved')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/interactive\r'.encode())
            session.wait_for('Clicks 0')
            session.send(b'\r')
            session.wait_for('Clicks 1')
            session.send(b'\r')
            session.wait_for('Clicks 2')
            session.wait_for('Delayed timer fired')
            session.wait_for('Interval completed')
            assert server.prevented_requests==0
            import fcntl, termios, struct, signal
            fcntl.ioctl(session.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,70,0,0))
            session.process.send_signal(signal.SIGWINCH)
            session.send(b'\t\rg')
            session.wait_for('Clicks 3')
            assert server.interactive_requests==1
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/computed-css\r'.encode())
            session.wait_for('Computed size 18px')
            fcntl.ioctl(session.master,termios.TIOCSWINSZ,struct.pack('HHHH',30,110,0,0))
            session.process.send_signal(signal.SIGWINCH)
            session.wait_for('Computed size 24px')
            assert 'Unstyled content' not in session.screen_text()
            session.send(b'\r')
            session.wait_for('Computed size 16px step 1')
            session.wait_for('Unstyled content')
            session.send(b'\r')
            session.wait_for('Computed size 16px step 2')
            session.wait_for('Unstyled content')
            session.send(b'\r')
            session.wait_for('Computed size 24px step 3')
            assert 'Unstyled content' not in session.screen_text()
            assert sum(path=='/computed.css' for path,_,_ in server.identities)==1
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/script-form\r'.encode())
            session.wait_for('No input yet')
            session.send(b'\r')
            session.wait_for('Form 1/1')
            session.send(b'\ralice\r\x1b')
            session.wait_for('Input event alice')
            session.send(b'\r')
            session.wait_for('Form 1/1')
            session.send(b'\x1b[B\r')
            session.wait_for('Submit prevented alice')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/form\r'.encode())
            session.wait_for('Login fixture')
            session.send(b'\r')
            session.wait_for('Form 1/1')
            session.send(b'\ralice\r\x1b[B\r')
            session.wait_for('password')
            session.send(b'topsecret')
            # The form must not echo the password as plaintext.
            session.wait_for('*********')
            assert 'topsecret' not in session.screen_text()
            session.send(b'\r\x1b[B\r')
            session.wait_for('Form submission verified')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/invalid-form\r'.encode())
            session.wait_for('Rejected form fixture')
            session.send(b'f\x1b[B\r')
            session.wait_for('Only HTTP(S) URLs')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/after-invalid\r'.encode())
            session.wait_for('Normal GET after invalid submit')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/form-mutate\r'.encode())
            session.wait_for('Survey fixture')
            session.send(b'f\x1b[B\x1b[B')
            session.wait_for('> [ Submit ]')
            server.release_survey.set()
            session.wait_for('Remaining field')
            session.wait_for('> [ Submit ]')
            session.send(b'\r')
            session.wait_for('Updated survey received')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/setstrict\r'.encode())
            session.wait_for('Strict cookie initialized')
            session.send(f'\x0chttp://localhost:{server.server_port}/cross-link\r'.encode())
            session.wait_for('Cross-site link fixture')
            session.send(b'\r')
            session.wait_for('Strict cookie absent')
            session.send(f'\x0chttp://localhost:{server.server_port}/cross-link\r'.encode())
            session.wait_for('Cross-site link fixture')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/strict-check\r'.encode())
            session.wait_for('Strict cookie present')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/setcookie\r'.encode())
            session.wait_for('Cookies initialized')
            session.send(f'\x0chttp://127.0.0.1:{server.server_port}/cookie\r'.encode())
            session.wait_for('Cookie verified')
            isolated=Session(data)
            try:
                isolated.wait_for('Profiles')
                isolated.send(b'n')
                isolated.wait_for('Create profile')
                isolated.send(b'isolated\r')
                isolated.wait_for('Welcome to Metis')
                isolated.send(f'http://127.0.0.1:{server.server_port}/cookie\r'.encode())
                isolated.wait_for('Cookie absent')
                isolated.send(b'q')
                assert isolated.process.wait(timeout=5)==0
            finally:
                isolated.close()
            session.send(b'q')
            assert session.process.wait(timeout=5)==0
            assert pathlib.Path(data,'metis/test/browser.sqlite').exists()
            identities={(ua,language)for _,ua,language in server.identities}
            assert len(identities)==1 and next(iter(identities))[0].startswith('Metis/') and next(iter(identities))[1]=='en-US',identities
            reopened=Session(data)
            try:
                reopened.wait_for('Profiles')
                reopened.send(b'\x1b[B\r')
                reopened.wait_for('Repository fixture')
                reopened.send(f'\x0chttp://127.0.0.1:{server.server_port}/persist\r'.encode())
                reopened.wait_for('Persistent cookie verified')
                reopened.send(f'\x0chttp://127.0.0.1:{server.server_port}/cookie\r'.encode())
                reopened.wait_for('Cookie absent')
                reopened.send(b'q')
                assert reopened.process.wait(timeout=5)==0
            finally:
                reopened.close()
        finally:
            session.close()
finally:
    server.shutdown()
    server.server_close()
print('PASS: domain navigation, link, code, back/forward, bookmarks, tabs, settings, sandboxed JavaScript, hostile script fallback, external resources, HTTP/Navigator identity, navigation timing and redirect isolation, brokered XHR and CSP, responsive computed font size, fragment-built multilingual cards/moves/listeners/invalid cycles, CSP, redirects, cookie persistence/isolation, POST form, live click/input/submit/preventDefault/timers/resize, close')
