"""DOM event ordering, error recovery and actual default navigation through the TUI."""
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from startup import Session

PAGE = b'''<!doctype html><title>Event fixture</title><div id="outer"><a id="action" href="/forbidden">Count 0</a></div><div id="alternate">Alternate container</div><p id="trace">pending</p><script>
    const action=document.getElementById('action'),outer=document.getElementById('outer'),alternate=document.getElementById('alternate'),out=document.getElementById('trace');
    let count=0,trace=[];
    document.addEventListener('click',()=>{trace=['document capture'];},true);
    outer.addEventListener('click',()=>trace.push('outer capture'),true);
    alternate.addEventListener('click',()=>trace.push('alternate capture'),true);
    outer.addEventListener('click',()=>trace.push('outer bubble'));
    alternate.addEventListener('click',()=>trace.push('alternate bubble'));
    action.addEventListener('click',event=>{trace.push('target');if(count===0)alternate.appendChild(action);if(!event.isTrusted)throw new Error('native event lost trust');if(!(event instanceof MouseEvent) || !(event instanceof UIEvent) || event.view!==window || event.detail!==0 || !event.composed || event.button!==0 || event.buttons!==0)throw new Error('native MouseEvent data');});
    action.addEventListener('click',()=>{throw new Error('listener boom recovered');});
    action.addEventListener('click',()=>{action.textContent='Count '+(++count);});
    window.addEventListener('click',function(event){if(this!==window || event.currentTarget!==window || event.target!==action)throw new Error('wrong window identity');trace.push('window bubble');out.textContent=trace.join(' / ');event.preventDefault();});
    </script>'''


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(self.path)
        body = PAGE
        if self.path == '/landed':
            body = b'<p>Default navigation landed</p>'
        elif self.path == '/late-links':
            body = b"""<button id=toggle>Toggle listener</button>
                <a href="/same">Alpha</a> <a id=beta href="/same">Beta</a>
                <script>
                const beta=document.getElementById('beta');
                const stop=e=>e.preventDefault();
                document.getElementById('toggle').onclick=()=>{
                    beta.onclick=beta.onclick ? null : stop;
                };
                </script>"""
        elif self.path == '/same-links':
            body = b"""<a href="/forbidden" id="one">First</a>
                <a href="/forbidden" id="two">Second</a>
                <div id="parent"><a href="/other" id="icon"><img src="x" alt=""></a>
                <a href="/other" id="text">Other</a></div><p id="result">Choose link</p>
                <script>
                function show(e) {
                    e.preventDefault();
                    document.getElementById('result').textContent='Chosen '+e.target.id;
                }
                document.getElementById('one').onclick=show;
                document.getElementById('two').addEventListener('click',show);
                document.getElementById('parent').addEventListener('click',show);
                </script>"""
        elif self.path == '/keyboard-focus':
            body = b'''<button id="action">Activate focus fixture</button><output id="result">Focus pending</output><script>
                const button=document.getElementById('action'), result=document.getElementById('result');
                let focused=0,clicked=0;
                button.addEventListener('focus',event=>{
                  if(event.isTrusted && document.activeElement===button)focused++;
                });
                button.addEventListener('click',event=>{
                  clicked++;
                  if(event.isTrusted && focused===1 && document.activeElement===button)
                    result.textContent='Focused activation '+clicked;
                });
                </script>'''
        elif self.path == '/shadow':
            body = b'''<style>.shadow-action{display:none}</style><x-vote><b slot="label">Vote label</b><i>Unassigned</i></x-vote><p id="result">Waiting</p><script>
                customElements.define('x-vote',class extends HTMLElement {
                  constructor(){
                    super();
                    const root=this.attachShadow({mode:'open'});
                    root.innerHTML='<link rel="stylesheet" href="/forbidden"><style>p{display:none}</style><p>Shadow hidden</p><button class="shadow-action">Shadow vote</button><slot name="label">Missing label</slot>';
                    const button=root.querySelector('button');
                    let count=0;
                    button.addEventListener('click',event=>{
                      if(event.isTrusted && root.activeElement===button && document.activeElement===this){
                        button.textContent='Shadow vote '+(++count);
                        this.firstChild.slot=count===1?'hidden':'label';
                      }
                    });
                  }
                });
                document.addEventListener('click',event=>{
                  if(event.target===document.querySelector('x-vote') && event.composedPath()[0].tagName==='BUTTON')
                    document.getElementById('result').textContent='Host received click';
                });
                </script>'''
        elif self.path == '/passive':
            body = b'''<a id="action" href="/landed">Passive navigation fixture</a><script>
                document.getElementById('action').addEventListener('click',event=>event.preventDefault(),{passive:true});
                </script>'''
        elif self.path == '/capture-stop':
            body = b'''<a id="action" href="/landed">Capture stop fixture</a><script>
                document.addEventListener('click',event=>event.stopPropagation(),true);
                document.getElementById('action').addEventListener('click',event=>event.preventDefault());
                </script>'''
        elif self.path == '/handler':
            body = b'''<p id="status">Handler pending</p><a href="/forbidden" onclick="document.getElementById('status').textContent='Handler return cancelled';return false">Handler fixture</a>'''
        elif self.path == '/once':
            body = b'''<button id="action">Once fixture</button><p id="status">Attempts 0</p><script>
                let attempts=0,once=0;const action=document.getElementById('action');
                action.addEventListener('click',()=>once++,{once:true});
                action.addEventListener('click',()=>document.getElementById('status').textContent='Attempts '+(++attempts)+' / once '+once);
                </script>'''
        elif self.path == '/timer':
            body = b'''<p id="status">Timer pending</p><script>
                setTimeout(()=>{throw new Error('timer boom recovered');},0);
                setTimeout(function(){if(this!==window)throw new Error('wrong timer receiver');document.getElementById('status').textContent='Other timer continued';},0);
                </script>'''
        elif self.path == '/animation':
            body = b'''<p id="status">Animation pending</p><script>
                requestAnimationFrame(function(first){
                    if(this!==window || performance.now()<first || performance.timeOrigin<=0)throw new Error('animation timing/receiver');
                    requestAnimationFrame(second=>{
                        if(second<=first)throw new Error('nested frame not deferred');
                        document.getElementById('status').textContent='Animation frame 2';
                    });
                });
                requestAnimationFrame(()=>{throw new Error('animation boom recovered');});
                </script>'''
        elif self.path == '/warning-only':
            body = b'''<p>Warning-only fixture</p><script>
                setInterval(()=>{throw new Error('warning only callback');},200);
                </script>'''
        elif self.path == '/documents':
            body = b'''<p id="status">Document workflow pending</p><script>
                if(!(window instanceof Window) || !(window instanceof EventTarget) || document.defaultView!==window)throw new Error('Window realm identity');
                const inert=document.implementation.createHTMLDocument('inert title');
                const host=inert.createElement('section'),button=inert.createElement('button');
                button.id='inert-action';button.textContent='Adopted document action';host.append(button);inert.body.append(host);
                let originalCalls=0;button.addEventListener('click',()=>originalCalls++);
                const imported=document.importNode(host,true);document.body.append(imported);
                const action=document.getElementById('inert-action'),text=action.firstChild;
                const tail=text.splitText(7);text.appendData(tail.data);tail.remove();
                if(!(action instanceof HTMLElement) || !(text instanceof Text) || action.ownerDocument!==document || text.ownerDocument!==document || button.ownerDocument!==inert)throw new Error('Document ownership/interface');
                const extra=inert.createTextNode('Adopted detached text');document.adoptNode(extra);
                if(extra.ownerDocument!==document || extra.parentNode!==null)throw new Error('Explicit adoption');
                let calls=0;action.addEventListener('click',event=>{
                    if(!event.isTrusted || !(event instanceof MouseEvent) || originalCalls!==0)throw new Error('Imported action/listener identity');
                    document.getElementById('status').textContent='Imported document click '+(++calls);
                });
                let rejected=false;try{document.importNode(inert,true);}catch(error){rejected=error.name==='NotSupportedError';}
                if(!rejected || inert.defaultView!==null || inert.body.firstChild!==host)throw new Error('Document import rejection');
                document.getElementById('status').textContent='Document workflow ready';
                </script>'''
        elif self.path == '/messaging':
            body = b'''<button id="action">Send cloned channel message</button><p id="status">Channel waiting</p><p id="received">No channel delivery</p><script>
                const channel=new MessageChannel(),status=document.getElementById('status'),received=document.getElementById('received');let count=0;
                channel.port1.addEventListener('message',event=>{if(event.data.value===1)throw new Error('message UI callback recovered');});
                channel.port1.onmessage=function(event){
                    if(this!==channel.port1 || !(event instanceof MessageEvent) || !event.isTrusted || event.data.value!==count)throw new Error('Message channel delivery identity');
                    received.textContent='Cloned channel value '+event.data.value;received.style.color='lime';
                    Promise.resolve().then(()=>status.textContent='Channel delivery '+event.data.value);
                };
                document.getElementById('action').addEventListener('click',event=>{if(!event.isTrusted)throw new Error('Native message action');const payload={value:++count};channel.port2.postMessage(payload);payload.value=-1;status.textContent='Channel queued';});
                </script>'''
        elif self.path == '/elements':
            body = '''<title>Typed element controls</title><style>#element-panel{color:lime}</style><button id="action">Toggle typed panel</button><div id="element-panel" hidden><p>Tiếng Việt 日本語 · live panel</p></div><p id="status">Element pending</p><script>
                const action=document.getElementById('action'),panel=document.getElementById('element-panel'),status=document.getElementById('status'),child=panel.firstChild;let shows=0;
                if(!(panel instanceof HTMLDivElement) || !(action instanceof HTMLButtonElement) || !(child instanceof HTMLParagraphElement) || !panel.hidden)throw new Error('Typed element state');
                panel.title='Live reflected panel';panel.lang='vi';action.name='toggle';
                if(panel.getAttribute('title')!==panel.title || panel.getAttribute('lang')!=='vi' || action.getAttribute('name')!=='toggle')throw new Error('Reflected attributes');
                if(!panel.hasAttributes() || panel.getAttributeNames().indexOf('lang')<0)throw new Error('Attribute inspection');
                action.addEventListener('click',event=>{if(!event.isTrusted || child!==panel.firstChild)throw new Error('Typed panel identity');panel.hidden=!panel.hidden;status.textContent=panel.hidden?'Element panel hidden':'Element panel shown '+(++shows);});
                status.textContent='Typed elements ready';
                </script>'''.encode()
        elif self.path == '/templates':
            body = b'''<button id="activate">Activate template</button><template id="sample"><p>Static template must be replaced</p></template><p id="status">Template waiting</p><script>
                const template=document.getElementById('sample'),status=document.getElementById('status');
                template.innerHTML='<style>#template-card{color:lime}</style><p id="template-card">Activated card</p><button id="template-action">Template counter</button><template><i>Nested inert card</i></template>';
                if(!template.innerHTML.includes('<template><i>Nested inert card</i></template>'))throw new Error('Parsed template serialization');
                if(document.getElementById('template-card')!==null || template.childNodes.length)throw new Error('Template content leaked');
                const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
                for(const name of ['template','h:template']){
                    const foreign=document.createElementNS('http://www.w3.org/1999/xhtml',name),style=document.createElement('style'),link=document.createElement('link');
                    style.textContent='button,p{display:none}';link.setAttribute('rel','stylesheet');link.setAttribute('href','/inert-namespace.css');foreign.content.append(style,link);svg.append(foreign);
                }document.body.append(svg);

                document.getElementById('activate').addEventListener('click',event=>{
                    if(!event.isTrusted)throw new Error('Template activation trust');
                    const fragment=document.importNode(template.content,true),card=fragment.getElementById('template-card'),action=fragment.getElementById('template-action');let count=0;
                    document.body.append(fragment);
                    if(card.ownerDocument!==document || !card.isConnected || template.content.firstChild.ownerDocument===document)throw new Error('Template ownership');
                    action.addEventListener('click',click=>{if(!click.isTrusted)throw new Error('Template click trust');card.textContent='Template clicks '+(++count);status.textContent='Template click '+count;});
                    status.textContent='Template activated';
                });
                </script>'''
        elif self.path == '/cdata':
            body = b'''<button id="action">Edit CDATA</button><p id="source"></p><p id="status">CDATA waiting</p><script>
                const xml=new Document(),data=xml.createCDATASection('Literal <b>text</b>'),source=document.getElementById('source');
                source.append(document.importNode(data,true));const imported=source.firstChild;let count=0;
                if(!(imported instanceof CDATASection) || !(imported instanceof Text) || imported.ownerDocument!==document || source.children.length)throw new Error('CDATA import');
                const observer=new MutationObserver(records=>{
                    if(records.length!==1 || records[0].type!=='characterData' || records[0].target!==imported || records[0].oldValue===imported.data)throw new Error('CDATA observation');
                    document.getElementById('status').textContent='CDATA delivery '+count;
                });observer.observe(imported,{characterData:true,characterDataOldValue:true});
                document.getElementById('action').addEventListener('click',event=>{
                    if(!event.isTrusted)throw new Error('CDATA native activation');
                    imported.data='Literal <b>text</b> '+(++count);
                });
                </script>'''
        elif self.path == '/mutations':
            body = b'''<button id="action">Mutation observer action</button><p id="source">Initial source</p><p id="status">Observer waiting</p><script>
                const action=document.getElementById('action'),source=document.getElementById('source');let count=0;
                const failed=new MutationObserver(()=>{throw new Error('observer UI callback recovered');});failed.observe(source,{subtree:true,characterData:true});
                const observer=new MutationObserver(records=>{
                    if(records.length!==2 || records[0].type!=='characterData' || records[0].target!==source.firstChild || records[1].type!=='attributes' || records[1].target!==source || records[1].attributeName!=='data-count')throw new Error('Wrong observer UI batch');
                    document.getElementById('status').textContent='Observer delivery '+count;
                });
                observer.observe(source,{subtree:true,characterData:true,characterDataOldValue:true,attributes:true,attributeOldValue:true,attributeFilter:['data-count']});
                action.addEventListener('click',event=>{if(!event.isTrusted)throw new Error('Synthetic observer activation');source.firstChild.data='Click '+(++count);source.setAttribute('data-count',''+count);});
                </script>'''
        elif self.path == '/traversal':
            body = b'''<button id="action">Traverse next card</button><section id="cards"><div><article>A</article></div><div class="reject"><article>Hidden</article></div><article>B</article></section><p id="status">Traversal waiting</p><script>
                const root=document.getElementById('cards');
                const walker=document.createTreeWalker(root,NodeFilter.SHOW_ELEMENT,node=>node.className==='reject'?NodeFilter.FILTER_REJECT:node.localName==='article'?NodeFilter.FILTER_ACCEPT:NodeFilter.FILTER_SKIP);
                document.getElementById('action').addEventListener('click',event=>{
                    if(!event.isTrusted)throw new Error('Traversal native activation');
                    let next=walker.nextNode();if(next===null){walker.currentNode=root;next=walker.nextNode();}
                    if(next===null || next.textContent==='Hidden')throw new Error('Traversal pruning failed');
                    next.style.color='lime';document.getElementById('status').textContent='Walked '+next.textContent;
                });
                </script>'''
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
server.requests = []
threading.Thread(target=server.serve_forever, daemon=True).start()
base = f'http://127.0.0.1:{server.server_port}'
try:
    with tempfile.TemporaryDirectory(prefix='metis-events-') as data:
        session = Session(data)
        try:
            session.wait_for('Create profile'); session.send(b'events\r'); session.wait_for('Welcome to Metis')
            def visit(path, expected):
                session.send(('\x0c' + base + path + '\r').encode())
                session.wait_loaded(base + path); session.wait_for(expected)
            visit('/', 'Count 0')
            session.send(b'\r'); session.wait_for('Count 1')
            session.wait_for('document capture / outer capture / target / outer bubble / window bubble')
            assert '/forbidden' not in server.requests
            session.send(b'\x1b[19~'); session.wait_for('listener boom recovered')
            session.send(b'\x1b'); session.wait_for('Count 1')
            session.send(b'\r'); session.wait_for('Count 2')
            session.wait_for('document capture / alternate capture / target / alternate bubble / window bubble')
            assert server.requests.count('/') == 1 and '/forbidden' not in server.requests
            for path, expected in [('/passive', 'Passive navigation fixture'), ('/capture-stop', 'Capture stop fixture')]:
                before = server.requests.count('/landed')
                visit(path, expected); session.send(b'\r')
                session.wait_for('Default navigation landed')
                assert server.requests.count('/landed') == before + 1
            visit('/handler', 'Handler fixture'); session.send(b'\r'); session.wait_for('Handler return cancelled')
            assert '/forbidden' not in server.requests
            visit('/once', 'Once fixture'); session.send(b'\r'); session.wait_for('Attempts 1 / once 1')
            session.send(b'\r'); session.wait_for('Attempts 2 / once 1')
            visit('/timer', 'Other timer continued')
            session.send(b'\x1b[19~'); session.wait_for('Timer callback: timer boom recovered')
            session.send(b'\x1b'); session.wait_for('Other timer continued')
            visit('/animation', 'Animation frame 2')
            session.send(b'\x1b[19~'); session.wait_for('Timer callback: animation boom recovered')
            session.send(b'\x1b'); session.wait_for('Animation frame 2')
            visit('/documents', 'Document workflow ready')
            session.send(b'\r'); session.wait_for('Imported document click 1')
            session.send(b'\r'); session.wait_for('Imported document click 2')
            visit('/messaging', 'Channel waiting')
            session.send(b'\r'); session.wait_for('Channel delivery 1'); session.wait_for('Cloned channel value 1')
            session.send(b'\x1b[19~'); session.wait_for('Event listener: message UI callback recovered')
            session.send(b'\x1b'); session.wait_for('Channel delivery 1')
            session.send(b'\r'); session.wait_for('Channel delivery 2'); session.wait_for('Cloned channel value 2')
            visit('/elements', 'Typed elements ready')
            assert 'live panel' not in session.screen_text()
            session.send(b'\r'); session.wait_for('Element panel shown 1'); session.wait_for('Tiếng Việt 日本語 · live panel')
            session.send(b'\r'); session.wait_for('Element panel hidden')
            assert 'live panel' not in session.screen_text()
            session.send(b'\r'); session.wait_for('Element panel shown 2'); session.wait_for('Tiếng Việt 日本語 · live panel')
            visit('/templates', 'Template waiting')
            assert 'Activated card' not in session.screen_text()
            activation_offset=len(session.screen_bytes)
            session.send(b'\r'); session.wait_for('Template activated'); session.wait_for('Activated card')
            assert 'Nested inert card' not in session.screen_text()
            assert 'Static template must be replaced' not in session.screen_text()
            assert b'38;5;46' in session.screen_bytes[activation_offset:], 'parsed active template stylesheet missing in 256-color terminal'
            session.send(b'\t\r'); session.wait_for('Template click 1'); session.wait_for('Template clicks 1')
            session.send(b'\r'); session.wait_for('Template click 2')
            assert '/inert-namespace.css' not in server.requests, server.requests
            visit('/cdata', 'CDATA waiting')
            session.wait_for('Literal <b>text</b>')
            session.send(b'\r'); session.wait_for('CDATA delivery 1')
            session.wait_for('Literal <b>text</b> 1')
            session.send(b'\r'); session.wait_for('CDATA delivery 2')
            visit('/mutations', 'Observer waiting')
            session.send(b'\r'); session.wait_for('Observer delivery 1')
            session.send(b'\x1b[19~'); session.wait_for('Mutation observer callback: observer UI callback recovered')
            session.send(b'\x1b'); session.wait_for('Observer delivery 1')
            session.send(b'\r'); session.wait_for('Observer delivery 2')
            visit('/traversal', 'Traversal waiting')
            session.send(b'\r'); session.wait_for('Walked A')
            session.send(b'\r'); session.wait_for('Walked B')
            session.send(b'\r'); session.wait_for('Walked A')
            visit('/warning-only', 'Warning-only fixture')
            session.send(b'\x1b[19~'); session.wait_for('Timer callback: warning only callback')
            session.send(b'\x1b'); session.wait_for('Warning-only fixture')
            # A handler change alone must invalidate the cached snapshot.
            visit('/late-links', '[2]Alpha Beta')
            session.send(b'\r')
            session.wait_for('[3]Beta')
            session.send(b'\r')
            session.wait_for('[2]Alpha Beta')
            visit('/same-links', 'Choose link')
            for index, target in enumerate(('one','two','icon','text')):
                session.send(b'\t\r' if index else b'\r')
                session.wait_for('Chosen ' + target)
            assert '/forbidden' not in server.requests and '/other' not in server.requests
            visit('/shadow', 'Shadow vote')
            session.wait_for('Vote label')
            assert 'Shadow hidden' not in session.screen_text()
            assert 'Unassigned' not in session.screen_text() and 'Missing label' not in session.screen_text()
            session.send(b'\r'); session.wait_for('Shadow vote 1')
            session.wait_for('Missing label'); session.wait_for('Host received click')
            assert 'Vote label' not in session.screen_text()
            session.send(b'\r'); session.wait_for('Shadow vote 2'); session.wait_for('Vote label')
            assert '/forbidden' not in server.requests
            visit('/keyboard-focus', 'Activate focus fixture')
            session.send(b'\r');session.wait_for('Focused activation 1')
            session.send(b'\r');session.wait_for('Focused activation 2')
            session.send(b'q'); assert session.process.wait(timeout=5) == 0
        finally:
            session.close()
    print('PASS: capture/target/bubble, imported/adopted DOM and typed text, real window/trusted input, listener/timer failure recovery, passive/default navigation, handler return false, once and F8 diagnostics')
finally:
    server.shutdown(); server.server_close()
