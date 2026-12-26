use super::*;

const HELPERS: &str = r#"<script>
const same=(actual,expected)=>{if(!Object.is(actual,expected))throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
const fails=(name,run)=>{try{run();}catch(error){if(error.name===name)return;throw error;}throw new Error('accepted, expected '+name);};
const refuses=async(name,promise)=>{try{await promise;}catch(error){if(error.name===name)return;throw error;}throw new Error('accepted, expected '+name);};
const done=text=>{document.getElementById('result').textContent=text??'verified';};
</script>"#;

/// The session after a script ran over `fixture`, and a few turns of its timers.
fn page(fixture: &str, script: &str, headers: &[String]) -> Session {
    visit(fixture, script, headers, None)
}
fn visit(
    fixture: &str,
    script: &str,
    headers: &[String],
    timing: Option<crate::protocol::NavigationTiming>,
) -> Session {
    let html = format!("<p id=result>pending</p>{fixture}{HELPERS}<script>{script}</script>");
    let mut session = Session::new_document(
        html.as_bytes(),
        &Default::default(),
        "https://page.invalid/dir/page",
        headers,
        &Default::default(),
        80,
        timing,
    )
    .unwrap();
    for step in 1..=40 {
        session.tick(step * 100).unwrap();
    }
    session
}
fn text(session: &Session) -> String {
    let html = session.snapshot().unwrap();
    let parsed = crate::engine::ParsedDocument::parse_snapshot(&html, Default::default()).unwrap();
    crate::engine::render_parsed(
        &parsed,
        100,
        crate::css_import::Sources {
            raw: &Default::default(),
            expanded: &Default::default(),
        },
        "https://page.invalid/",
        &[],
    )
    .unwrap()
    .text()
}
fn verify(fixture: &str, script: &str) {
    let session = page(fixture, script, &[]);
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(text(&session).contains("verified"), "{}", text(&session));
}

#[test]
fn streams_read_pipe_tee_and_carry_errors() {
    verify(
        "",
        r#"(async()=>{
        const from=(...parts)=>new ReadableStream({start(c){for(const part of parts)c.enqueue(part);c.close();}});
        const all=async stream=>{const parts=[];for await(const part of stream)parts.push(part);return parts;};
        same((await all(from(1,2,3))).join(),'1,2,3');
        let pulls=0;
        const lazy=new ReadableStream({pull(c){if(++pulls>3)c.close();else c.enqueue(pulls);}});
        const reader=lazy.getReader();
        same(lazy.locked,true);fails('TypeError',()=>lazy.getReader());
        same((await reader.read()).value,1);reader.releaseLock();
        same((await all(lazy)).join(),'2,3');
        const [left,right]=from('a','b').tee();
        same((await all(left)).join('')+(await all(right)).join(''),'abab');
        const upper=new TransformStream({transform(part,c){c.enqueue(part.toUpperCase());},flush(c){c.enqueue('!');}});
        same((await all(from('x','y').pipeThrough(upper))).join(''),'XY!');
        let kept='';
        const pairs=new TransformStream({transform(part,c){kept+=part;if(kept.length===3){c.enqueue(kept);kept='';}},flush(c){if(kept)c.enqueue(kept);}});
        same((await all(from(...'abcdefgh').pipeThrough(pairs))).join(),'abc,def,gh');
        const many=new TransformStream({transform(part,c){for(let i=0;i<part;i++)c.enqueue(i);}});
        same((await all(from(3,0,2).pipeThrough(many))).join(),'0,1,2,0,1');
        const bytes=new TextEncoder().encode('Tiếng Việt');
        const halves=from(bytes.slice(0,4),bytes.slice(4)).pipeThrough(new TextDecoderStream());
        same((await all(halves)).join(''),'Tiếng Việt');
        const written=[];let closed=false;
        await from(1,2).pipeTo(new WritableStream({write(part){written.push(part);},close(){closed=true;}}));
        same(written.join()+closed,'1,2true');
        let reason;
        const cancelled=new ReadableStream({cancel(why){reason=why;}});
        await cancelled.cancel('enough');same(reason,'enough');
        const broken=new ReadableStream({start(c){c.error(new RangeError('lost'));}});
        await refuses('RangeError',broken.getReader().read());
        await refuses('RangeError',new ReadableStream({pull(){throw new RangeError('no');}}).getReader().read());
        await refuses('RangeError',from(1).pipeTo(new WritableStream({write(){throw new RangeError('full');}})));
        done();
        })().catch(error=>done(error.name+': '+error.message+' '+error.stack));"#,
    );
}

#[test]
fn packed_streams_are_read_and_written() {
    verify(
        "",
        r#"(async()=>{
        const bytes=text=>Uint8Array.from(atob(text),c=>c.charCodeAt(0)),want='Xin chào Metis! '.repeat(40);
        const from=(...parts)=>new ReadableStream({start(c){for(const part of parts)c.enqueue(part);c.close();}});
        const read=async(stream)=>new Response(stream).text();
        const gzip=bytes('H4sIAAAAAAACA4vIzFNIzji8IF/BN7Uks1hRIWJUYFRg8AkAAA6YLMeoAgAA'),zlib=bytes('eJyLyMxTSM44vCBfwTe1JLNYUSFiVGBUYPAJAABAFPxZ');
        const open=(kind,...parts)=>read(from(...parts).pipeThrough(new DecompressionStream(kind)));
        same(await open('gzip',gzip),want);same(await open('deflate',zlib),want);
        same(await open('deflate-raw',zlib.slice(2,-4)),want);
        // One byte at a time, as a slow connection could deliver it.
        same(await open('gzip',...Array.from(gzip,byte=>Uint8Array.of(byte))),want);
        for(const kind of ['gzip','deflate','deflate-raw']){
          const packed=await new Response(from(new TextEncoder().encode(want)).pipeThrough(new CompressionStream(kind))).arrayBuffer();
          same(packed.byteLength<120,true);same(await open(kind,packed),want);
        }
        const damaged=gzip.slice();damaged[30]^=4;
        await refuses('TypeError',open('gzip',damaged));
        await refuses('TypeError',open('gzip',gzip.slice(0,-1)));
        await refuses('TypeError',open('gzip',gzip,Uint8Array.of(0)));
        await refuses('TypeError',open('gzip','text'));
        fails('TypeError',()=>new DecompressionStream('brotli'));fails('TypeError',()=>DecompressionStream.prototype.readable);
        same(HTMLScriptElement.supports('importmap')+','+HTMLScriptElement.supports('speculationrules'),'true,false');
        done();
        })().catch(error=>done(error.name+': '+error.message+' '+error.stack));"#,
    );
}

#[test]
fn bodies_are_streams_and_blobs_have_addresses() {
    verify(
        "",
        r#"(async()=>{
        const response=new Response('hello');
        same(response.body instanceof ReadableStream,true);same(response.bodyUsed,false);
        const reader=response.body.getReader();
        same(new TextDecoder().decode((await reader.read()).value),'hello');same((await reader.read()).done,true);
        same(response.bodyUsed,true);
        const made=new Response(new ReadableStream({start(c){c.enqueue(new TextEncoder().encode('{"a":'));c.enqueue(new TextEncoder().encode('1}'));c.close();}}));
        same((await made.clone().json()).a,1);same((await made.json()).a,1);
        await refuses('TypeError',made.text());
        await refuses('TypeError',new Response(new ReadableStream({start(c){c.enqueue('text');c.close();}})).text());
        same(new Response(null).body,null);
        const blob=new Blob(['from a blob'],{type:'text/plain'}),address=URL.createObjectURL(blob);
        same(address.startsWith('blob:https://page.invalid/'),true);
        const read=await fetch(address);
        same(await read.text(),'from a blob');same(read.headers.get('content-type'),'text/plain');
        URL.revokeObjectURL(address);
        await refuses('TypeError',fetch(address));
        fails('TypeError',()=>URL.createObjectURL({}));
        const form=await new Response(new URLSearchParams({q:'tìm'})).formData();same(form.get('q'),'tìm');
        done();
        })().catch(error=>done(error.name+': '+error.message+' '+error.stack));"#,
    );
}

#[test]
fn form_controls_report_what_is_wrong_and_reset() {
    verify(
        r#"<form id=f><label for=mail>Mail</label><input id=mail type=email name=mail required value=start>
        <input id=age type=number min=18 max=99 step=1><input id=code pattern="[A-Z]{3}"><input id=site type=url>
        <input id=agree type=checkbox required><textarea id=note>first</textarea>
        <select id=pick required><option value="">Pick<option value=a>A</select><input id=off required disabled><button id=go>Go</button></form>"#,
        r#"
        const get=id=>document.getElementById(id),form=get('f'),mail=get('mail'),age=get('age');
        same(mail.validity.typeMismatch,true);same(mail.validity.valid,false);same(mail.validity instanceof ValidityState,true);
        mail.value='ban@page.invalid';same(mail.checkValidity(),true);mail.value='';same(mail.validity.valueMissing,true);
        same(mail.validationMessage,'Please fill out this field.');mail.value='a@b';
        age.value='17';same(age.validity.rangeUnderflow,true);age.value='100';same(age.validity.rangeOverflow,true);
        age.value='18.5';same(age.validity.stepMismatch,true);age.value='20';same(age.validity.valid,true);
        age.stepUp(5);same(age.value,'25');age.stepDown(50);same(age.value,'18');same(age.valueAsNumber,18);
        get('code').value='abc';same(get('code').validity.patternMismatch,true);get('code').value='ABC';same(get('code').checkValidity(),true);
        get('site').value='not a url';same(get('site').validity.typeMismatch,true);get('site').value='';
        same(get('off').willValidate,false);same(get('off').checkValidity(),true);
        const invalid=[];form.addEventListener('invalid',event=>invalid.push(event.target.id),true);
        same(form.checkValidity(),false);same(invalid.join(),'agree,pick');
        get('agree').click();get('pick').value='a';same(form.checkValidity(),true);
        mail.setCustomValidity('Taken');same(form.checkValidity(),false);same(mail.validationMessage,'Taken');mail.setCustomValidity('');
        same(mail.labels[0].control,mail);same(mail.defaultValue,'start');get('note').value='changed';
        form.addEventListener('reset',event=>{if(form.dataset.keep)event.preventDefault();});
        form.dataset.keep='1';form.reset();same(mail.value,'a@b');delete form.dataset.keep;form.reset();
        same(mail.value,'start');same(get('note').value,'first');same(get('agree').checked,false);same(get('pick').value,'');same(age.value,'');
        const date=document.createElement('input');date.type='date';date.value='2026-12-25';
        same(date.valueAsDate.toISOString(),'2026-12-25T00:00:00.000Z');date.stepUp();same(date.value,'2026-12-26');
        mail.type='text';mail.value='abcdef';mail.setRangeText('XY',1,3);same(mail.value,'aXYdef');fails('IndexSizeError',()=>mail.setRangeText('',3,1));
        same(form.method,'get');same(form.action,'https://page.invalid/dir/page');same(get('pick').size,0);same(mail.maxLength,-1);
        done();"#,
    );
}

#[test]
fn documents_answer_the_questions_pages_ask() {
    verify(
        "<div id=box role=tab part='a b'><a name=here href='/x' rel='noopener next'>one</a>two</div><table id=t><tr><td>1</table>",
        r#"
        same(document.hasFocus(),true);same(document.scrollingElement,document.documentElement);
        same(document.getElementsByName('here').length,1);same(document.links.length,1);same(document.execCommand('copy'),false);
        const box=document.getElementById('box'),link=box.firstChild;
        same(box.role,'tab');box.ariaExpanded='true';same(box.getAttribute('aria-expanded'),'true');box.ariaExpanded=null;same(box.hasAttribute('aria-expanded'),false);
        same(box.part.contains('b'),true);link.relList.add('nofollow');same(link.rel,'noopener next nofollow');
        same(document.createElement('link').relList.supports('modulepreload'),true);fails('TypeError',()=>box.classList.supports('x'));
        same(box.tabIndex,-1);same(link.tabIndex,0);same(box.isContentEditable,false);box.contentEditable='true';same(link.isContentEditable,true);
        fails('SyntaxError',()=>{box.contentEditable='maybe';});
        const attribute=document.createAttribute('data-x');attribute.value='1';box.setAttributeNode(attribute);
        same(box.dataset.x,'1');same(box.getAttributeNode('data-x'),attribute);fails('InUseAttributeError',()=>link.setAttributeNode(attribute));
        box.removeAttributeNode(attribute);same(box.hasAttribute('data-x'),false);
        const nodes=document.createNodeIterator(box,NodeFilter.SHOW_TEXT),seen=[];
        for(let node;(node=nodes.nextNode());)seen.push(node.data);same(seen.join(),'one,two');same(nodes.previousNode().data,'two');same(nodes.previousNode().data,'one');same(nodes.previousNode(),null);
        const table=document.getElementById('t'),row=table.insertRow();row.insertCell().textContent='2';
        same(table.rows.length,2);same(row.rowIndex,1);same(row.cells[0].cellIndex,0);table.deleteRow(0);same(table.rows.length,1);fails('IndexSizeError',()=>table.insertRow(9));
        table.createTHead().insertRow();same(table.rows[0].parentNode.localName,'thead');same(table.tBodies.length,1);
        box.append('three');box.normalize();same(box.childNodes.length,2);same(box.lastChild.data,'twothree');
        same(box.checkVisibility(),true);box.style.display='none';same(link.checkVisibility(),false);
        same(new XMLSerializer().serializeToString(link),link.outerHTML.replace('<a ','<a xmlns="http://www.w3.org/1999/xhtml" '));
        same(new DOMMatrix('matrix(1, 0, 0, 1, 5, 6)').translate(1,1).e,6);same(window.opener,null);same(window.length,0);
        same(visualViewport.width,innerWidth);same(origin,'https://page.invalid');
        done();"#,
    );
}

#[test]
fn ranges_take_put_and_wrap_content() {
    verify(
        "<div id=box>ab<b>cd<i>ef</i></b><u>gh</u>ij</div>",
        r#"
        const box=document.getElementById('box'),html=box.innerHTML,range=document.createRange();
        const span=()=>{range.setStart(box.querySelector('b').firstChild,1);range.setEnd(box.lastChild,1);};
        const show=part=>{const holder=document.createElement('p');holder.append(part);return holder.innerHTML;};
        span();same(show(range.cloneContents()),'<b>d<i>ef</i></b><u>gh</u>i');same(box.innerHTML,html);
        same(show(range.extractContents()),'<b>d<i>ef</i></b><u>gh</u>i');same(box.innerHTML,'ab<b>c</b>j');same(range.collapsed,true);
        range.insertNode(document.createElement('hr'));same(box.innerHTML,'ab<b>c</b><hr>j');
        range.setStart(box.firstChild,1);range.setEnd(box.firstChild,2);range.surroundContents(document.createElement('mark'));same(box.innerHTML,'a<mark>b</mark><b>c</b><hr>j');
        range.setStart(box.querySelector('mark').firstChild,0);range.setEnd(box.querySelector('b').firstChild,1);
        fails('InvalidStateError',()=>range.surroundContents(document.createElement('s')));
        range.selectNodeContents(box);range.deleteContents();same(box.innerHTML,'');
        done();"#,
    );
}

#[test]
fn device_questions_are_answered_and_refused_honestly() {
    verify(
        "",
        r#"(async()=>{
        same((await navigator.permissions.query({name:'geolocation'})).state,'denied');
        await refuses('NotAllowedError',navigator.clipboard.writeText('secret'));
        await refuses('NotAllowedError',navigator.clipboard.readText());
        await refuses('NotFoundError',navigator.mediaDevices.getUserMedia({audio:true}));
        await refuses('TypeError',document.body.requestFullscreen());
        same(await new Promise(resolve=>navigator.geolocation.getCurrentPosition(()=>resolve(0),error=>resolve(error.code))),1);
        const order=[];
        await Promise.all([navigator.locks.request('one',async()=>{order.push(1);await scheduler.yield();order.push(2);}),navigator.locks.request('one',()=>order.push(3))]);
        same(order.join(),'1,2,3');
        const first=new BroadcastChannel('news'),second=new BroadcastChannel('news');
        const heard=new Promise(resolve=>{second.onmessage=event=>resolve(event.data.text);});
        first.onmessage=()=>done('heard itself');first.postMessage({text:'hi'});same(await heard,'hi');
        first.close();fails('InvalidStateError',()=>first.postMessage(1));
        same(await scheduler.postTask(()=>7),7);
        done();
        })().catch(error=>done(error.name+': '+error.message));"#,
    );
}

#[test]
fn a_page_opens_windows_only_after_a_person_acts() {
    let session = page(
        "",
        "same(window.open('https://other.invalid/'),null);window.open('');fails('SyntaxError',()=>window.open('https://['));done();",
        &[],
    );
    assert!(text(&session).contains("verified"));
    assert_eq!(session.warnings.len(), 2, "{:?}", session.warnings);
    assert!(session.warnings[0].contains("blocked"));
}

#[test]
fn written_markup_and_added_inline_scripts_run_under_the_policy() {
    let body = r#"
        document.write('<p id=written>written</p><script>window.fromWrite=1<\/script>');
        same(document.getElementById('written').textContent,'written');same(window.fromWrite,1);
        const script=document.createElement('script');script.textContent='window.current=document.currentScript;window.count=(window.count||0)+1;';
        same(window.count,undefined);document.body.append(script);same(window.count,1);same(window.current,script);
        document.body.append(script);same(window.count,1);
        const data=document.createElement('script');data.type='application/json';data.textContent='{"a":1}';document.body.append(data);
        const holder=document.createElement('div');holder.innerHTML='<script>window.inert=1<\/script>';document.body.append(holder);same(window.inert,undefined);
        done();"#;
    verify("", body);
    let blocked = page(
        "",
        "const script=document.createElement('script');script.textContent='window.ran=1';document.body.append(script);\
         const other=document.createElement('script');other.setAttribute('nonce','abc');other.textContent='window.allowed=1';document.body.append(other);\
         done(String(window.ran)+window.allowed);",
        &[],
    );
    assert!(text(&blocked).contains("11"));
    let html = "<p id=result>pending</p><script nonce=abc>\
        const add=(nonce,text)=>{const script=document.createElement('script');if(nonce)script.setAttribute('nonce',nonce);script.textContent=text;document.body.append(script);};\
        add('','window.ran=1');add('wrong','window.ran=1');add('abc','window.allowed=1');\
        document.getElementById('result').textContent=window.ran+' '+window.allowed;</script>";
    let session = Session::new_policy(
        html.as_bytes(),
        &Default::default(),
        "https://page.invalid/",
        &["script-src 'nonce-abc'".into()],
        &Default::default(),
    )
    .unwrap();
    assert!(
        text(&session).contains("undefined 1"),
        "{} {:?}",
        text(&session),
        session.warnings
    );
    assert!(session
        .warnings
        .iter()
        .any(|w| w.contains("blocked by CSP")));
}

#[test]
fn imports_inherit_the_nonce_of_the_script_that_asks() {
    let html = r#"<base href="https://page.invalid/"><p>x</p>
        <script type="module" nonce="abc">import './static.js';</script>
        <script nonce="abc">import('./called.js').catch(()=>{});
        const s=document.createElement('script');s.type='module';s.src='added.js';document.head.append(s);</script>"#;
    let mut session = Session::new_policy(
        html.as_bytes(),
        &Default::default(),
        "https://page.invalid/",
        &["script-src 'nonce-abc' 'strict-dynamic'".into()],
        &Default::default(),
    )
    .unwrap();
    let mut asked = Vec::new();
    for step in 1..=4 {
        session.tick(step * 100).unwrap();
        while let Some(request) = session.take_script_http().unwrap() {
            let script = request.script.unwrap();
            let name = request.target.rsplit('/').next().unwrap().to_owned();
            asked.push((name, script.nonce, script.parser_inserted));
        }
    }
    asked.sort();
    let nonce = || Some("abc".to_owned());
    assert_eq!(
        asked,
        [
            ("added.js".into(), None, false),
            ("called.js".into(), nonce(), false),
            ("static.js".into(), nonce(), true),
        ]
    );
}

#[test]
fn components_share_the_text_of_their_styles() {
    let session = page(
        "<div id=many></div><x-own></x-own>",
        r#"
        const common=new CSSStyleSheet(),own=new CSSStyleSheet(),off=new CSSStyleSheet();
        common.replaceSync('.gone{display:none}'+'.pad{color:red}'.repeat(200));own.replaceSync('.gone{display:block}');off.replaceSync('b{display:none}');off.disabled=true;
        const add=(parent,sheets,inner)=>{const root=parent.attachShadow({mode:'open'});root.adoptedStyleSheets=sheets;root.innerHTML=inner;return root;};
        for(let i=0;i<30;i++){const host=document.createElement('x-item');many.append(host);add(host,[common,off],'<i class=gone>hidden'+i+'</i><b>item'+i+'</b>');}
        add(document.querySelector('x-own'),[common,own],'<i class=gone>shown</i>');
        const written='<style>.away{display:none}/*'+'x'.repeat(400)+'*/</style><u class=away>unseen</u><u>word</u>';
        for(let i=0;i<20;i++){const host=document.createElement('x-text');many.append(host);add(host,[],written);}
        done();"#,
        &[],
    );
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
    assert_eq!(
        html.matches(&".pad{color:red}\n".repeat(50)).count().min(1),
        1
    );
    assert_eq!(html.matches("xxxxxxxx").count(), 50);
    assert!(html.len() < 40_000, "{}", html.len());
    let shown = text(&session);
    assert!(
        !shown.contains("hidden") && !shown.contains("unseen"),
        "{shown}"
    );
    assert!(
        shown.contains("item29") && shown.contains("shown"),
        "{shown}"
    );
    assert_eq!(shown.matches("word").count(), 20);
    // The next snapshot starts over and names nothing that is not in it.
    assert_eq!(session.snapshot().unwrap(), html.into_bytes());
}

#[test]
fn node_lists_and_collections_follow_the_tree() {
    page(
        "<ul id=list><li class=x name=one>1</li><li class=x>2</li><li class=x>3</li></ul><form id=f name=login><input name=q><select id=s><option>a</option><option>b</option></select></form><table id=t><tr><td>1</td><td>2</td></tr></table>",
        r#"
        const byClass=document.getElementsByClassName('x'),byTag=list.getElementsByTagName('LI'),fixed=document.querySelectorAll('li');
        check([byClass,byTag,list.children,document.forms,f.elements,t.rows,t.rows[0].cells].every(l=>l instanceof HTMLCollection && !Array.isArray(l) && l.map===undefined && l.forEach===undefined),'collections');
        check([fixed,list.childNodes,document.getElementsByName('q'),f.elements[0].labels].every(l=>l instanceof NodeList && !(l instanceof HTMLCollection) && typeof l.item==='function' && typeof l.forEach==='function'),'node lists');
        check(String(fixed)==='[object NodeList]' && String(byTag)==='[object HTMLCollection]' && fixed.constructor===NodeList,'names');
        check(fixed.item(0)===fixed[0] && fixed.item(9)===null && fixed[9]===undefined && byTag.item(-1)===null,'item');
        check([...byClass].length===3 && Array.prototype.slice.call(byTag,1).length===2 && Object.keys(fixed).join()==='0,1,2' && Object.keys(byTag).join()==='0,1,2' && 2 in byTag && !(3 in byTag),'indexes');
        check(byTag.one===byTag[0] && byTag.namedItem('one')===byTag[0] && document.forms.login===f && document.forms.nothing===undefined,'names of items');
        check(list.children===list.children && list.childNodes===list.childNodes && document.forms===document.forms && t.rows===t.rows,'identity');
        // What a page does to a list never reaches the tree.
        list.childNodes.length=0;try{list.childNodes[0]=null;}catch{}delete list.childNodes[0];
        try{Array.prototype.splice.call(list.childNodes,0,2);}catch{}
        check(list.childNodes.length===3 && list.firstChild.textContent==='1','tree is safe');
        // The usual loop that empties a live list ends.
        let turns=0;while(byClass.length && turns<10){byClass[0].classList.remove('x');turns++;}
        check(turns===3 && byClass.length===0 && fixed.length===3,'live by class');
        while(list.children.length && turns<20){list.removeChild(list.children[0]);turns++;}
        check(turns===6 && byTag.length===0 && fixed.length===3 && fixed[0].parentNode===null,'live children');
        s.options[2]=new Option('c');s.options[0]=null;s.options[1]=new Option('z');
        check([...s.options].map(o=>o.text).join()==='b,z','options by index');
        s.value='z';check(s.selectedOptions.length===1 && s.selectedOptions[0].text==='z','selected');
        for(const wrong of [()=>new NodeList(),()=>new HTMLCollection(),()=>NodeList.prototype.length,()=>fixed.item()]){let threw=false;try{wrong();}catch(error){threw=error instanceof TypeError;}check(threw,String(wrong));}
        NodeList.prototype.last=function(){return this[this.length-1];};check(fixed.last()===fixed[2],'prototype additions');
        done();"#,
        &[],
    );
}

#[test]
fn xml_is_read_and_written_with_its_namespaces() {
    page(
        "<div id=here></div>",
        r#"
        const read=(text,type='application/xml')=>new DOMParser().parseFromString(text,type),write=node=>new XMLSerializer().serializeToString(node);
        const feed=read(`<?xml version="1.0"?><!DOCTYPE rss [<!ENTITY big "x">]><!-- top --><rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom"><channel><title>A &amp; B &#233;</title><atom:link href="/feed" rel='self'/><item><link>https://a.example/1</link><description><![CDATA[<b>bold</b>]]></description></item></channel></rss>`);
        const item=feed.querySelector('item');
        check(feed.contentType==='application/xml' && feed.documentElement.tagName==='rss' && feed.documentElement.getAttribute('version')==='2.0','root');
        check(feed.querySelector('title').textContent==='A & B é' && item.querySelector('link').textContent==='https://a.example/1' && item.querySelector('description').textContent==='<b>bold</b>','text');
        check(feed.getElementsByTagNameNS('http://www.w3.org/2005/Atom','link').length===1 && feed.getElementsByTagName('atom:link')[0].prefix==='atom' && feed.querySelector('title').namespaceURI===null,'namespaces');
        const again=read(write(feed));check(again.querySelector('description').textContent==='<b>bold</b>' && write(again)===write(feed),'round trip '+write(feed));
        const drawing=read('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2 2"><path d="M0 0"/></svg>','image/svg+xml');
        check(drawing.documentElement instanceof SVGElement && drawing.contentType==='image/svg+xml' && !drawing.querySelector('parsererror'),'svg');
        here.append(document.importNode(drawing.documentElement,true));check(here.querySelector('path').namespaceURI==='http://www.w3.org/2000/svg','import');
        const made=document.createElementNS('http://www.w3.org/2000/svg','svg');made.append(document.createElementNS('http://www.w3.org/2000/svg','g'));made.setAttribute('title','a"<b>');
        check(write(made)==='<svg xmlns="http://www.w3.org/2000/svg" title="a&quot;&lt;b&gt;"><g/></svg>',write(made));
        const part=document.createElement('p');part.innerHTML='a<br>b&nbsp;c';check(write(part)==='<p xmlns="http://www.w3.org/1999/xhtml">a<br />b\u00a0c</p>',write(part));
        for(const wrong of ['','<a>','<a></b>','<a/><b/>','text','<a x=1/>','<a x="1" x="2"/>','<a>&big;</a>','<a>&</a>','<p:a/>','<a b="<"/>','<!DOCTYPE a [<!ENTITY big "x">]><a>&big;</a>']){
          const result=read(wrong);check(result.querySelector('parsererror') && result.documentElement.localName==='parsererror','accepted '+wrong);
        }
        const fails=(run,name)=>{let seen='';try{run();}catch(error){seen=error.name;}check(seen===name,name+' '+seen);};
        fails(()=>read('<a>'.repeat(300)),'QuotaExceededError');fails(()=>read('x'.repeat(2e6)),'QuotaExceededError');fails(()=>read('<a/>','text/plain'),'TypeError');
        done();"#,
        &[],
    );
}

#[test]
fn a_page_that_forbids_eval_may_still_name_constructors() {
    page(
        "<p>x</p>",
        r#"
        (()=>{'use strict';
          // What regenerator and other generated helpers do.
          function Generator(){}function Wrapper(){}Generator.constructor=Wrapper;check(Generator.constructor===Wrapper,'own constructor');
          class Shape{}Shape.constructor=Wrapper;check(Shape.constructor===Wrapper,'class');
        })();
        const compilers=()=>[Function,(()=>{}).constructor,(async()=>{}).constructor,(function*(){}).constructor,(async function*(){}).constructor,Function.prototype.constructor];
        const closed=when=>{for(const compile of compilers()){
          let seen='';try{compile('return 1');}catch(error){seen=error.name;}check(seen==='EvalError',when+' '+seen);
          try{new compile('return 1');seen='';}catch(error){seen=error.name;}check(seen==='EvalError',when+' new '+seen);
        }let seen='';try{eval('1');}catch(error){seen=error.name;}check(seen==='EvalError','eval '+seen);};
        closed('before');
        const kept=Function.prototype.constructor;Function.prototype.constructor=Array;delete Function.prototype.constructor;
        check((()=>{}).constructor===Array,'the page changed its own copy');
        Function.prototype.constructor=kept;closed('after');
        done();"#,
        &["script-src 'unsafe-inline'".into()],
    );
}

#[test]
fn performance_tells_how_far_the_page_has_come() {
    visit(
        "<p>x</p>",
        r#"
        const t=performance.timing;
        check(performance instanceof Performance && performance instanceof EventTarget && String(performance)==='[object Performance]','class');
        check(performance.navigation.type===performance.navigation.TYPE_NAVIGATE && performance.navigation.redirectCount===0,'navigation');
        check(t.navigationStart===1700000000000 && t.responseStart-t.navigationStart===30 && t.responseEnd>=t.responseStart && t.responseStart>=t.navigationStart && t.unloadEventStart===0,'network');
        check(t.domContentLoadedEventStart===0 && t.loadEventEnd===0,'not yet');
        const names=[];for(const name in t)if(typeof t[name]==='number')names.push(name);check(names.length===21,'names '+names.length+names);
        check(JSON.parse(JSON.stringify(t)).navigationStart===t.navigationStart,'json');
        // Monitoring scripts wrap and listen; strict code must be able to.
        (()=>{'use strict';const mark=performance.mark;let seen=0;performance.mark=function(...args){seen++;return Reflect.apply(mark,this,args);};performance.mark('a');check(seen===1,'wrap');performance.mark=mark;})();
        let heard=0;performance.addEventListener('resourcetimingbufferfull',()=>heard++);performance.dispatchEvent(new Event('resourcetimingbufferfull'));check(heard===1,'event');
        performance.clearResourceTimings();
        for(const Type of [Performance,PerformanceTiming,PerformanceNavigation]){let seen='';try{new Type();}catch(error){seen=error.name;}check(seen==='TypeError','constructor '+seen);}
        addEventListener('load',()=>setTimeout(()=>{
          check(t.domInteractive>0 && t.domContentLoadedEventEnd>=t.domContentLoadedEventStart && t.loadEventEnd>=t.loadEventStart && t.loadEventStart>=t.domComplete && t.domComplete>=t.domInteractive,'loaded '+JSON.stringify(t));
          done();},0));"#,
        &[],
        Some(crate::protocol::NavigationTiming {
            time_origin_ms: 1_700_000_000_000,
            response_start_ms: 30,
            response_end_ms: 35,
            script_start_ms: 40,
        }),
    );
    // A visit that was redirected is not measured, and the page is not told.
    page(
        "<p>x</p>",
        r#"
        check(performance.timing===undefined && performance.getEntriesByType('navigation').length===0,'withheld');
        check(performance.navigation.type===0 && !/3[05]/.test(JSON.stringify(performance.navigation)),'navigation');
        done();"#,
        &[],
    );
}

#[test]
fn controls_a_script_puts_inside_each_other_leave_the_rest_of_the_page_in_place() {
    let session = page(
        "<div id=outer><div id=box></div><p id=under>under</p></div><p>last</p>",
        "const make=(tag,...inside)=>{const el=document.createElement(tag);el.append(...inside);return el;};
         box.append(make('button','One ',make('div',make('button','Two'))),
                    make('a','Three ',make('div',make('a','Four'))),
                    make('p','Five ',make('div','Six')));",
        &[],
    );
    let html = session.snapshot().unwrap();
    let parsed = crate::engine::ParsedDocument::parse_snapshot(&html, Default::default()).unwrap();
    for nested in [
        "#box > button > div > button",
        "#box > a > div > a",
        "#box > p > div",
        "#outer > #under",
    ] {
        let query = scraper::Selector::parse(nested).unwrap();
        assert_eq!(parsed.select_count(&query), 1, "{nested}");
    }
}

#[test]
fn text_written_by_a_script_of_the_head_opens_the_body() {
    let page = "<!doctype html><html><head><title>t</title><script>\
        document.write('<meta name=a><style>.gone{display:none}</style><p id=one>First words</p><meta name=b>');\
        document.write('<p>Second words</p><p class=gone>Styled away</p>');\
        document.write('<link rel=x>');\
        const say=(value,what)=>{if(!value)throw new Error(what)};\
        say(document.head.querySelector('meta[name=a]') && document.head.querySelector('style') && document.head.querySelector('link'),'head');\
        say(document.getElementById('one').parentNode===document.body && document.body.querySelector('meta[name=b]'),'body');\
        </script></head><body><p>Own words</p></body></html>";
    let (html, warnings) = execute(page.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = crate::engine::render(&html, 80).unwrap().text();
    let at = |words: &str| {
        text.find(words)
            .unwrap_or_else(|| panic!("{words}: {text}"))
    };
    assert!(at("First words") < at("Second words") && at("Second words") < at("Own words"));
    assert!(!text.contains("Styled away"), "{text}");
}

#[test]
fn a_module_that_fails_says_so() {
    let page = "<!doctype html><p>Page</p><script>window.onerror=message=>{document.querySelector('p').title+=message+';'}</script>\
        <script type=module>missing.thing();</script><script type=module>await 0;throw new Error('late')</script>\
        <script type=module>document.querySelector('p').textContent='Third ran '+document.querySelector('p').title</script>";
    let (html, warnings) = execute(page.as_bytes()).unwrap();
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(
        warnings[0].starts_with("Script 2: missing is not defined"),
        "{warnings:?}"
    );
    assert!(warnings[1].starts_with("Script 3: late"), "{warnings:?}");
    let text = crate::engine::render(&html, 80).unwrap().text();
    assert!(
        text.contains("Third ran missing is not defined;late;"),
        "{text}"
    );
}
