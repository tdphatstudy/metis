use super::*;

#[test]
fn hyperlink_components_read_and_update_the_resolved_destination() {
    verify(
        r#"<a id="link" href="/results?q=one#start">Results</a>"#,
        r#"
      const link=document.getElementById('link');
      check(link.pathname==='/results' && link.origin==='https://metis.invalid' &&
            link.hostname==='metis.invalid' && link.search==='?q=one','initial URL parts');
      link.hash='top';link.pathname='/new page';
      check(link.getAttribute('href')==='https://metis.invalid/new%20page?q=one#top','component setters');
      const area=document.createElement('area');
      check(area.pathname==='' && area.protocol===':','missing destination');
      area.href='https://[';area.pathname='/ignored';
      check(area.getAttribute('href')==='https://[' && area.pathname==='','malformed destination');
      reject(()=>Object.getOwnPropertyDescriptor(HTMLAnchorElement.prototype,'pathname').get.call(area),'TypeError');
    "#,
    );
}

#[test]
fn native_tree_getters_track_mutations_beneath_a_polyfill() {
    verify(
        "",
        r#"
      const descriptor=Object.getOwnPropertyDescriptor(Node.prototype,'parentNode');
      const childDescriptor=Object.getOwnPropertyDescriptor(Node.prototype,'childNodes');
      const parent=document.createElement('div'), child=document.createElement('span');
      const list=childDescriptor.get.call(parent);
      document.body.append(parent);
      check(typeof descriptor.get==='function' && descriptor.set===undefined &&
            !Object.hasOwn(child,'parentNode') && descriptor.get.call(child)===null,'prototype accessor');
      reject(()=>descriptor.get.call({}),'TypeError');
      reject(()=>childDescriptor.get.call({}),'TypeError');
      Object.defineProperty(Node.prototype,'parentNode',{...descriptor,get(){return null;}});
      Object.defineProperty(Node.prototype,'childNodes',{...childDescriptor,get(){return [];}});
      try{
        const fragment=document.createDocumentFragment();fragment.append(child);
        check(descriptor.get.call(child)===fragment,'fragment parent');
        parent.append(fragment);
        check(descriptor.get.call(child)===parent && child.parentElement===parent && parent.contains(child),'internal move');
        check(childDescriptor.get.call(parent)===list && list[0]===child && parent.firstChild===child,'native live list');
        reject(()=>child.append(parent),'HierarchyRequestError');
        child.remove();
        check(descriptor.get.call(child)===null && list.length===0,'internal detachment');
      }finally{
        Object.defineProperty(Node.prototype,'parentNode',descriptor);
        Object.defineProperty(Node.prototype,'childNodes',childDescriptor);
      }
    "#,
    );
}

#[test]
fn element_attribute_methods_can_be_captured_by_a_polyfill() {
    verify(
        "",
        r#"
      const element=document.createElement('div'), proto=Element.prototype;
      const methods={};
      for(const name of ['getAttribute','setAttribute','hasAttribute','removeAttribute']){
        const descriptor=Object.getOwnPropertyDescriptor(proto,name);
        check(typeof descriptor?.value==='function','own Element method '+name);
        methods[name]=descriptor.value;
        reject(()=>methods[name].call(document.createTextNode(''), 'data-value', 'one'),'TypeError');
      }
      const read=methods.getAttribute, has=methods.hasAttribute;
      proto.getAttribute=()=>{throw Error('polyfill hook');};
      try{
        methods.setAttribute.call(element,'DATA-VALUE','one');
        check(read.call(element,'DATA-VALUE')==='one' && has.call(element,'data-value'),'captured reads');
        methods.removeAttribute.call(element,'DATA-VALUE');
        check(read.call(element,'data-value')===null && !has.call(element,'data-value'),'captured removal');
      }finally{proto.getAttribute=read;}
    "#,
    );
}

#[test]
fn element_attributes_are_live_for_template_walkers() {
    verify(
        r#"<template id="source"><div id="row" class="one" data-value="1"></div></template>"#,
        r#"
      const fragment=document.importNode(document.getElementById('source').content,true);
      const row=fragment.firstElementChild, attrs=row.attributes;
      check(attrs===row.attributes && attrs instanceof NamedNodeMap,'stable map');
      const names=Array.from(attrs,x=>x.name);
      check(names.slice().sort().join(',')==='class,data-value,id','iteration includes attributes');
      const id=attrs.getNamedItem('ID');
      const index=names.indexOf('id');
      check(id===attrs.item(index) && attrs[index]===id && id instanceof Attr && id.ownerElement===row,'lookup');
      row.id='updated';check(id.value==='updated','live value');
      id.value='renamed';check(fragment.getElementById('renamed')===row,'reflect attr edits');
      row.removeAttribute('id');
      check(id.ownerElement===null && id.value==='renamed' && attrs.length===2 && attrs.item(2)===null,'detached attr');
      row.setAttribute('id','recreated');check(attrs.getNamedItem('id')!==id && attrs.length===3,'new Attr');
      row.setAttributeNS('urn:fixture','p:Name','foreign');
      const namespaced=attrs.getNamedItemNS('urn:fixture','Name');
      namespaced.value='changed';
      check(namespaced.prefix==='p' && namespaced.localName==='Name' &&
          row.getAttributeNS('urn:fixture','Name')==='changed','namespace reflection');
      reject(()=>NamedNodeMap.prototype.item.call({},0),'TypeError');
    "#,
    );
}

#[test]
fn class_list_is_live_and_iterable() {
    verify(
        r#"<p id="tokens" class="a b a"></p>"#,
        r#"
      const element=document.getElementById('tokens'), list=element.classList;
      check(list instanceof DOMTokenList && element.classList===list,'stable DOMTokenList');
      check([...list].join(',')==='a,b' && list.item(1)==='b' && list[1]==='b','ordered tokens');
      element.className='x y';
      const iterator=list[Symbol.iterator]();
      check(iterator.next().value==='x','iterator starts at current tokens');
      list.add('z');
      check(iterator.next().value==='y' && iterator.next().value==='z','iterator observes edits');
      check(list.toggle('z',false)===false && list.replace('x','y')===true && list.value==='y','mutations');
      reject(()=>list.add('new','bad token'),'InvalidCharacterError');
      check(list.value==='y','invalid batch is atomic');
      reject(()=>DOMTokenList.prototype.contains.call({},'y'),'TypeError');
    "#,
    );
}

#[test]
fn text_encoding_handles_views_split_sequences_and_fatal_errors() {
    verify(
        "",
        r#"
      const encoder=new TextEncoder();
      check(encoder.encoding==='utf-8' && encoder.encode('A\uD800').join(',')==='65,239,191,189','encode and USV');
      const bytes=new Uint8Array([9,9,9,9,9,9,9,9]);
      const small=encoder.encodeInto('A😀B',bytes.subarray(1,5));
      check(small.read===1 && small.written===1 && bytes.join(',')==='9,65,9,9,9,9,9,9','no partial code point');
      const enough=encoder.encodeInto('😀\uD800',bytes.subarray(1));
      check(enough.read===3 && enough.written===7 && bytes.join(',')==='9,240,159,152,128,239,191,189','UTF-16 counts and view offsets');
      reject(()=>encoder.encodeInto('A',new Uint8ClampedArray(4)),'TypeError');
      reject(()=>encoder.encodeInto('A'),'TypeError');
      const decoder=new TextDecoder(' UTF8 ');
      const first=new Uint8Array([20,239,187,191,240,159,20]);
      check(decoder.decode(new DataView(first.buffer,1,5),{stream:true})==='','skip BOM and buffer prefix');
      check(decoder.decode(new Uint8Array([152,128]),{stream:true})==='😀' && decoder.decode()==='','finish non-BMP');
      check(decoder.decode(new Uint8Array([239]),{stream:true})==='' &&
            decoder.decode(new Uint8Array([187,191,65]))==='A','BOM split across chunks');
      check(new TextDecoder('utf-8',{ignoreBOM:true}).decode(new Uint8Array([239,187,191]))==='\uFEFF','BOM preserved');
      const fatal=new TextDecoder('utf-8',{fatal:true});
      check(fatal.decode(new Uint8Array([226]),{stream:true})==='','buffer incomplete sequence');
      reject(()=>fatal.decode(),'TypeError');
      check(fatal.decode(encoder.encode('works'))==='works','fatal decoder recovers');
      reject(()=>decoder.decode({}), 'TypeError');
      reject(()=>new TextDecoder('unsupported'),'RangeError');
    "#,
    );
}

#[test]
fn reflected_urls_use_only_the_admitted_base_and_preserve_raw_attributes() {
    let html = br#"<base href="/assets/"><a id="link" href="../next?q=1">Open</a><p id="result">Pending</p>
        <script>
        const base=document.querySelector('base'), link=document.getElementById('link');
        const approved=document.baseURI==='https://fixture.invalid/assets/';
        if(base.href!=='https://fixture.invalid/assets/' || link.getAttribute('href')!=='../next?q=1')
            throw Error('Raw attributes');
        const image=document.createElement('img');
        if(image.src!=='')throw Error('Absent attribute');
        image.src='pic.png';
        const directory=approved?'assets':'app';
        if(image.src!=='https://fixture.invalid/'+directory+'/pic.png' || image.getAttribute('src')!=='pic.png')
            throw Error('Incorrect source base');
        base.remove();
        if(image.baseURI!=='https://fixture.invalid/app/page' || image.src!=='https://fixture.invalid/app/pic.png')
            throw Error('Removed base');
        document.getElementById('result').textContent=approved?'Approved base':'Document fallback';
        </script>"#;
    for (headers, expected) in [
        (vec![], "Approved base"),
        (vec!["base-uri 'none'".into()], "Document fallback"),
    ] {
        let session = Session::new_policy(
            html,
            &Default::default(),
            "https://fixture.invalid/app/page",
            &headers,
            &Default::default(),
        )
        .unwrap();
        assert!(session.warnings.is_empty(), "{:?}", session.warnings);
        assert!(String::from_utf8(session.snapshot().unwrap())
            .unwrap()
            .contains(expected));
    }
}

#[test]
fn javascript_url_resolves_relative_inputs_and_keeps_a_live_query_view() {
    verify(
        "",
        r#"
      check(!Object.hasOwn(globalThis,'__metisURLMappingTable'),'private URL mapping data');
      const host=text=>new URL('http://'+text+'/').host;
      check(host('Example.COM')==='example.com' && host('a--b.x_y')==='a--b.x_y','plain domains');
      check(host('Bücher.Example')==='xn--bcher-kva.example' && host('ＡＢＣ.vn')==='abc.vn' && host('XN--bcher-KVA.example')==='xn--bcher-kva.example','international domains');
      check(!URL.canParse('http://a b/') && !URL.canParse('http://xn--a/') && !URL.canParse('http://a%00b/'),'invalid domains');
      const url=new URL('../watch?v=1#top','https://BÜCHER.example:443/a/b/');
      check(url.href==='https://xn--bcher-kva.example/a/watch?v=1#top','relative IDNA URL');
      check(url.origin==='https://xn--bcher-kva.example' && url.port==='' && url.pathname==='/a/watch','components');
      const params=url.searchParams;
      params.append('title','a b+');
      check(url.search==='?v=1&title=a+b%2B','query edits serialize');
      url.search='??q=2';
      check(params===url.searchParams && params.get('?q')==='2','live query on search assignment');
      url.href='https://[::1]:8443/?p=3';
      check(params.get('p')==='3' && url.host==='[::1]:8443','live query on href assignment');
      url.pathname='/two words';
      url.hash='anchor';
      check(url.toJSON()==='https://[::1]:8443/two%20words?p=3#anchor','component setters');
      reject(()=>{url.href='https://[';},'TypeError');
      check(params.get('p')==='3' && URL.canParse('/x',url) && !URL.canParse('https://['),'invalid input leaves state');
      check(typeof __metisURLParserFactory==='undefined','private bootstrap');
    "#,
    );
}

#[test]
fn visibility_identifies_the_active_view_and_inert_documents() {
    verify(
        "",
        r#"
      const inert=document.implementation.createHTMLDocument();
      check(document.visibilityState==='visible' && document.hidden===false,'active view');
      check(inert.visibilityState==='hidden' && inert.hidden===true,'inert document');
      check(document.onvisibilitychange===null,'document event handler slot');
      const getter=Object.getOwnPropertyDescriptor(Document.prototype,'visibilityState').get;
      reject(()=>getter.call(document.body),'TypeError');
    "#,
    );
}

#[test]
fn url_search_params_preserve_order_and_decode_malformed_utf8() {
    verify(
        "",
        r#"
      const params=new URLSearchParams('?v=a+b&v=c%2B&bad=%E2%82&bom=%EF%BB%BF&literal=%G0');
      check(params.size===5 && params.getAll('v').join('|')==='a b|c+','duplicates and plus');
      check(params.get('bad')==='\uFFFD' && params.get('bom')==='\uFEFF' && params.get('literal')==='%G0','decoding');
      params.append('v','日本~!*');params.delete('v','c+');params.sort();
      check(String(params)==='bad=%EF%BF%BD&bom=%EF%BB%BF&literal=%25G0&v=a+b&v=%E6%97%A5%E6%9C%AC%7E%21*','encoding and sort');
      const clone=new URLSearchParams(params);clone.set('v','one');
      check([...clone.keys()].join(',')==='bad,bom,literal,v' && params.getAll('v').length===2,'copy and set');
      check(new URLSearchParams({q:'café'}).toString()==='q=caf%C3%A9','record');
      reject(()=>new URLSearchParams([['one']]),'TypeError');
      reject(()=>params.append('one'),'TypeError');
      reject(()=>new URLSearchParams('q'.repeat(262145)),'RangeError');
    "#,
    );
}

#[test]
fn current_script_survives_synchronous_error_reporting_and_is_cleared_before_load() {
    let (html, warnings) = execute(
        br#"<p id="result">Pending</p><script id="running">
        'use strict';
        const own=document.currentScript, trace=[];
        if(own!==document.getElementById('running') ||
           document.implementation.createHTMLDocument().currentScript!==null)
            throw Error('Incorrect currentScript');
        try { document.currentScript=null; throw Error('Writable currentScript'); }
        catch(error) { if(!(error instanceof TypeError))throw error; }
        own.remove();
        if(document.currentScript!==own)throw Error('Lost removed script');
        const check=(label,expected)=>{
            if(document.currentScript!==expected)throw Error('Incorrect script in '+label);
            trace.push(label);
            document.getElementById('result').textContent=trace.join(' ');
        };
        window.addEventListener('error',event=>{check('error',own);event.preventDefault();});
        Promise.resolve().then(()=>check('microtask',own));
        window.addEventListener('load',()=>check('load',null));
        throw Error('Expected script failure');
        </script>"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(String::from_utf8(html)
        .unwrap()
        .contains("error microtask load"));
}

#[test]
fn document_lifecycle_exposes_readiness_and_trusted_events_in_order() {
    let (html, warnings) = execute(
        br#"<p id="result">Pending</p><script>
        'use strict';
        const trace=[];
        const inert=document.implementation.createHTMLDocument();
        if(document.readyState!=='loading' || inert.readyState!=='complete')
            throw new Error('Initial readiness');
        try { document.readyState='complete'; throw new Error('Writable readiness'); }
        catch(error) { if(!(error instanceof TypeError))throw error; }
        for(const type of ['readystatechange','DOMContentLoaded','load']) {
            (type==='load'?window:document).addEventListener(type,event=>{
                if(type==='load' && event.target!==window ||
                   type!=='load' && event.target!==document || !event.isTrusted ||
                   event.bubbles!==(type==='DOMContentLoaded'))throw new Error('Lifecycle event flags');
                trace.push(type+':'+document.readyState);
                if(document.readyState==='interactive'){
                    Promise.resolve().then(()=>trace.push('job:'+type+':'+document.readyState));
                }
                document.getElementById('result').textContent=trace.join(' ');
            });
        }
        </script>"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(String::from_utf8(html).unwrap().contains(
        "readystatechange:interactive job:readystatechange:interactive DOMContentLoaded:interactive job:DOMContentLoaded:interactive readystatechange:complete load:complete"
    ));
}

#[test]
fn document_content_loaded_microtasks_still_obey_the_startup_deadline() {
    let error = execute(
        br#"<script>
          document.addEventListener('DOMContentLoaded',()=>{
            Promise.resolve().then(()=>{while(true){}});
          });
        </script>"#,
    )
    .expect_err("looping startup microtask must fail");
    assert!(
        format!("{error:#}").contains("DOMContentLoaded microtask deadline"),
        "{error:#}"
    );
}

fn verify(fixture: &str, script: &str) {
    let source = format!(
        "<!doctype html>{fixture}<p id='document-result'>pending</p><script>\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};\
         {script}\
         document.getElementById('document-result').textContent='Document behavior verified';\
         </script>"
    );
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Document behavior verified"));
}

#[test]
fn parsed_and_created_nodes_use_distinct_document_and_namespace_interfaces() {
    verify(
        r#"<div id='html-node'>HTML text</div><svg id='svg-node'><linearGradient id='gradient'></linearGradient><foreignObject><p id='integration'>foreign HTML</p></foreignObject></svg><math id='math-node'><mi>x</mi></math>"#,
        r#"
        const html=document.getElementById('html-node'),svg=document.getElementById('svg-node'),math=document.getElementById('math-node');
        check(document instanceof Document && document instanceof Node && document instanceof EventTarget && !(document instanceof Element),'document hierarchy');
        check(document.defaultView===window && document.ownerDocument===null && document.nodeType===9,'active document identity');
        check(html instanceof HTMLElement && html instanceof Element && html instanceof Node && !(html instanceof SVGElement) && !(html instanceof MathMLElement),'HTML hierarchy');
        check(svg instanceof SVGElement && svg instanceof Element && !(svg instanceof HTMLElement) && !(svg instanceof MathMLElement),'SVG hierarchy');
        check(document.getElementById('gradient') instanceof SVGElement && document.getElementById('integration') instanceof HTMLElement,'foreign integration interfaces');
        check(math instanceof MathMLElement && math instanceof Element && !(math instanceof HTMLElement) && !(math instanceof SVGElement),'MathML hierarchy');
        check(document.createElement('section') instanceof HTMLElement,'created HTML interface');
        check(document.createElementNS('http://www.w3.org/2000/svg','g') instanceof SVGElement,'created SVG interface');
        check(document.createElementNS('http://www.w3.org/1998/Math/MathML','mi') instanceof MathMLElement,'created MathML interface');
        const drawn=name=>document.createElementNS('http://www.w3.org/2000/svg',name);
        check(svg instanceof SVGSVGElement && svg instanceof SVGGraphicsElement && String(svg)==='[object SVGSVGElement]','svg interface');
        check(drawn('path') instanceof SVGGeometryElement && drawn('path') instanceof SVGPathElement && !(drawn('path') instanceof SVGSVGElement),'shape interfaces');
        check(drawn('tspan') instanceof SVGTSpanElement && drawn('tspan') instanceof SVGTextContentElement && drawn('unknown').constructor===SVGElement,'text and unknown interfaces');
        check(document.getElementById('gradient') instanceof SVGGradientElement && svg.cloneNode() instanceof SVGSVGElement,'gradient and copied interfaces');
        reject(()=>new SVGSVGElement(),'TypeError');
        const other=document.createElementNS('urn:example','Card');
        check(other instanceof Element && !(other instanceof HTMLElement) && !(other instanceof SVGElement) && !(other instanceof MathMLElement),'other namespace generic Element');
        check(document.implementation instanceof DOMImplementation,'implementation interface');
        for(const constructor of [Node,Element,HTMLElement,SVGElement,MathMLElement,DOMImplementation])reject(()=>new constructor(),'TypeError');
        "#,
    );
}

#[test]
fn document_methods_are_prototype_methods_with_receiver_specific_behavior() {
    verify(
        "<p id='active-only'>Active lookup</p>",
        r#"
        const inert=document.implementation.createHTMLDocument('Separate title');
        for(const name of ['createElement','createElementNS','createTextNode','createComment','createDocumentFragment','getElementById','getElementsByTagName','getElementsByClassName','importNode','adoptNode']){
          check(typeof Document.prototype[name]==='function' && !Object.hasOwn(document,name) && !Object.hasOwn(inert,name),'prototype method '+name);
        }
        const element=Document.prototype.createElement.call(inert,'SECTION');
        element.id='active-only';element.className='isolated';element.textContent='Inert lookup';inert.body.append(element);
        check(element.ownerDocument===inert && element.localName==='section','creation uses receiver');
        check(Document.prototype.getElementById.call(inert,'active-only')===element,'lookup uses receiver');
        check(document.getElementById('active-only')!==element && document.getElementById('active-only').textContent==='Active lookup','active index remains isolated');
        check(inert.getElementsByTagName('SECTION')[0]===element && inert.getElementsByClassName('isolated')[0]===element,'receiver collections');
        inert.title='Updated inert title';check(inert.title==='Updated inert title' && document.title!=='Updated inert title','title uses receiver');
        "#,
    );
}

#[test]
fn public_document_constructor_creates_empty_inert_xml_document() {
    verify(
        "",
        r#"
        const xml=new Document();
        check(xml instanceof Document && xml.ownerDocument===null && xml.childNodes.length===0 && xml.documentElement===null,'empty XML document');
        check(xml.contentType==='application/xml' && xml.URL==='about:blank' && xml.documentURI==='about:blank' && xml.defaultView===null && xml.location===null,'inert XML metadata');
        check(xml.head===null && xml.body===null && xml.title==='','no implicit HTML tree');
        const root=xml.createElement('Root'),child=xml.createElement('Child');root.append(child);xml.append(root);
        check(root.namespaceURI===null && root.localName==='Root' && root.tagName==='Root' && root.ownerDocument===xml && child.ownerDocument===xml,'XML creation preserves names and ownership');
        check(!(root instanceof HTMLElement) && root instanceof Element,'XML elements are generic');
        root.setAttribute('DATA','upper');root.setAttribute('data','lower');
        check(root.getAttribute('DATA')==='upper' && root.getAttribute('data')==='lower','XML attribute case preserved');
        check(xml.documentElement===root && xml.getElementsByTagName('Root')[0]===root && xml.getElementsByTagName('root').length===0,'XML tree and literal lookup');
        check(root.isConnected && child.isConnected && root.getRootNode()===xml,'connection to XML document');
        child.remove();check(child.ownerDocument===xml && !child.isConnected,'removal retains document owner');
        "#,
    );
}

#[test]
fn html_document_creation_constructs_an_isolated_tree_without_parsing_title_or_loading() {
    verify(
        "",
        r#"
        const inert=document.implementation.createHTMLDocument('<a href="/not-markup">多言語</a>');
        check(inert instanceof Document && inert.contentType==='text/html' && inert.URL==='about:blank' && inert.documentURI==='about:blank','inert HTML metadata');
        check(inert.defaultView===null && inert.location===null && inert.ownerDocument===null,'no browsing context');
        check(inert.childNodes.length===2 && inert.firstChild.nodeType===10 && inert.firstChild.nodeName==='html' && inert.firstChild.ownerDocument===inert,'HTML doctype');
        check(inert.documentElement.localName==='html' && inert.head.localName==='head' && inert.body.localName==='body','constructed HTML skeleton');
        check(inert.documentElement.ownerDocument===inert && inert.head.ownerDocument===inert && inert.body.ownerDocument===inert,'skeleton ownership');
        check(inert.title==='<a href="/not-markup">多言語</a>' && inert.querySelector('title').firstChild instanceof Text && inert.querySelectorAll('a').length===0,'title is literal text');
        check(document.implementation.createHTMLDocument().querySelector('title')===null,'omitted title does not create title element');
        check(document.implementation.createHTMLDocument(null).title==='null','explicit null title DOMString conversion');
        const marker=inert.createElement('p');marker.id='inert-only';marker.textContent='Inert data';inert.body.append(marker);
        check(inert.getElementById('inert-only')===marker && document.getElementById('inert-only')===null,'inert IDs do not leak');
        let loads=0;inert.addEventListener('load',()=>loads++);inert.addEventListener('DOMContentLoaded',()=>loads++);
        check(loads===0,'document construction does not synthesize load lifecycle');
        "#,
    );
}

#[test]
fn insertion_adopts_entire_subtrees_and_fragments_without_losing_identity_or_listeners() {
    verify(
        "",
        r#"
        const inert=document.implementation.createHTMLDocument('owner'),fragment=inert.createDocumentFragment();
        const parent=inert.createElement('section'),child=inert.createElement('p'),text=inert.createTextNode('Cross-document text'),comment=inert.createComment('comment');
        parent.id='adopted-parent';child.id='adopted-child';child.append(text,comment);parent.append(child);fragment.append(parent);
        const sameChildren=child.childNodes;let calls=0;child.addEventListener('probe',()=>calls++);
        check(fragment.ownerDocument===inert && parent.ownerDocument===inert && child.ownerDocument===inert && text.ownerDocument===inert && comment.ownerDocument===inert,'creation owners');
        document.body.append(fragment);
        check(fragment.ownerDocument===inert && fragment.childNodes.length===0,'insertion empties fragment without adopting the fragment itself');
        for(const node of [parent,child,text,comment])check(node.ownerDocument===document && node.isConnected,'recursive insertion adoption');
        check(child.childNodes===sameChildren && child.firstChild===text && child.lastChild===comment,'identity and collection retained');
        check(document.getElementById('adopted-parent')===parent && document.getElementById('adopted-child')===child && inert.getElementById('adopted-child')===null,'lookup after adoption');
        child.dispatchEvent(new Event('probe'));check(calls===1,'listeners retained on moved node');
        const empty=inert.createDocumentFragment();document.body.append(empty);check(empty.ownerDocument===inert,'empty fragment insertion preserves owner');
        const replacement=inert.createDocumentFragment(),replacementChild=inert.createElement('strong'),placeholder=document.createElement('em');replacement.append(replacementChild);document.body.append(placeholder);
        document.body.replaceChild(replacement,placeholder);check(replacement.ownerDocument===document && replacementChild.ownerDocument===document && replacement.childNodes.length===0,'replaceChild explicitly adopts its fragment argument');

        child.remove();check(child.ownerDocument===document && text.ownerDocument===document && !child.isConnected,'detachment retains new owner');
        inert.body.append(child);check(child.ownerDocument===inert && text.ownerDocument===inert && comment.ownerDocument===inert && child.isConnected,'second insertion recursively changes owner');
        check(document.getElementById('adopted-child')===null && inert.getElementById('adopted-child')===child,'indexes update both directions');
        "#,
    );
}

#[test]
fn clone_and_import_copy_names_attributes_and_data_without_copying_registered_listeners() {
    verify(
        "",
        r#"
        const inert=document.implementation.createHTMLDocument('copies'),source=inert.createElement('section');
        source.id='source';source.setAttribute('data-state','original');
        const svg=inert.createElementNS('http://www.w3.org/2000/svg','linearGradient');svg.setAttribute('viewBox','0 0 2 2');
        const text=inert.createTextNode('多言語 cloned data'),comment=inert.createComment('original comment');source.append(svg,text,comment);inert.body.append(source);
        let calls=0;source.addEventListener('probe',()=>calls++);source.onchange=()=>calls++;
        const shallow=source.cloneNode();check(shallow!==source && shallow.ownerDocument===inert && shallow.parentNode===null && !shallow.isConnected && shallow.childNodes.length===0,'shallow detached clone');
        check(shallow instanceof HTMLElement && shallow.id==='source' && shallow.getAttribute('data-state')==='original','shallow attrs/interface');
        const deep=source.cloneNode(true);check(deep.ownerDocument===inert && deep.childNodes.length===3 && deep.firstChild!==svg && deep.firstChild instanceof SVGElement,'deep clone tree/interface');
        check(deep.firstChild.namespaceURI===svg.namespaceURI && deep.firstChild.localName==='linearGradient' && deep.firstChild.getAttribute('viewBox')==='0 0 2 2','foreign clone identity/attrs');
        check(deep.childNodes[1] instanceof Text && deep.childNodes[1].data==='多言語 cloned data' && deep.lastChild instanceof Comment && deep.lastChild.data==='original comment','character-data clone types/content');
        deep.setAttribute('data-state','changed');deep.childNodes[1].data='changed clone';check(source.getAttribute('data-state')==='original' && text.data==='多言語 cloned data','clone data independence');
        shallow.dispatchEvent(new Event('probe'));deep.dispatchEvent(new Event('probe'));deep.dispatchEvent(new Event('change'));check(calls===0,'clones do not copy JS listeners or handler properties');
        const imported=document.importNode(source,true);check(imported!==source && imported.ownerDocument===document && imported.parentNode===null && !imported.isConnected,'import creates target-owned detached copy');
        for(const child of imported.childNodes)check(child.ownerDocument===document,'import recursively sets target document');
        check(source.parentNode===inert.body && source.ownerDocument===inert,'import does not move source');
        imported.dispatchEvent(new Event('probe'));check(calls===0,'import does not copy listeners');
        document.body.append(imported);check(imported.isConnected && document.getElementById('source')===imported && inert.getElementById('source')===source,'import can be inserted independently');
        const doctype=document.importNode(inert.firstChild);check(doctype.nodeType===10 && doctype.nodeName==='html' && doctype.ownerDocument===document && doctype.parentNode===null,'doctype import');
        "#,
    );
}

#[test]
fn explicit_adoption_detaches_and_retains_listeners_while_rejecting_documents() {
    verify(
        "",
        r#"
        const inert=document.implementation.createHTMLDocument('adopt'),parent=inert.createElement('section'),child=inert.createElement('p');
        child.id='moved-id';child.append(inert.createTextNode('adopted'));parent.append(child);inert.body.append(parent);
        check(inert.getElementById('moved-id')===child,'source index populated');
        let calls=0;child.addEventListener('probe',()=>calls++);
        check(document.adoptNode(parent)===parent && parent.parentNode===null && !parent.isConnected,'adoption detaches and returns original');
        check(parent.ownerDocument===document && child.ownerDocument===document && child.firstChild.ownerDocument===document,'adoption updates descendants');
        check(inert.getElementById('moved-id')===null && document.getElementById('moved-id')===null,'detached adoption is absent from both indexes');
        child.dispatchEvent(new Event('probe'));check(calls===1,'adoption preserves listener');
        document.body.append(parent);check(document.getElementById('moved-id')===child,'adopted tree inserted');
        reject(()=>document.adoptNode(inert),'NotSupportedError');reject(()=>document.importNode(inert,true),'NotSupportedError');
        check(inert.body!==null && parent.ownerDocument===document && parent.parentNode===document.body,'document rejection leaves trees unchanged');
        "#,
    );
}

#[test]
fn inert_document_event_paths_and_invalid_receivers_cannot_impersonate_active_document() {
    verify(
        "",
        r#"
        const inert=document.implementation.createHTMLDocument('events'),child=inert.createElement('p');inert.body.append(child);
        let activeCalls=0,inertCalls=0;window.addEventListener('inert-probe',()=>activeCalls++);inert.addEventListener('inert-probe',()=>inertCalls++);
        child.dispatchEvent(new Event('inert-probe',{bubbles:true}));check(inertCalls===1 && activeCalls===0,'inert document has no active window event parent');
        const fake=Object.create(Document.prototype);
        for(const receiver of [{},fake,null]){
          reject(()=>Document.prototype.createElement.call(receiver,'p'),'TypeError');
          reject(()=>Document.prototype.createTextNode.call(receiver,'text'),'TypeError');
          reject(()=>Document.prototype.getElementById.call(receiver,'id'),'TypeError');
          reject(()=>Document.prototype.importNode.call(receiver,child),'TypeError');
          reject(()=>Document.prototype.adoptNode.call(receiver,child),'TypeError');
        }
        reject(()=>DOMImplementation.prototype.createHTMLDocument.call({}),'TypeError');
        reject(()=>document.importNode({}),'TypeError');reject(()=>document.adoptNode({}),'TypeError');
        reject(()=>document.importNode(),'TypeError');reject(()=>document.adoptNode(),'TypeError');
        reject(()=>document.createElement(),'TypeError');reject(()=>document.createTextNode(),'TypeError');reject(()=>document.createComment(),'TypeError');
        check(child.ownerDocument===inert && child.parentNode===inert.body,'invalid operations preserve owner/tree');
        "#,
    );
}

#[test]
fn html_name_and_attribute_folding_follow_document_adoption() {
    verify(
        "",
        r#"
        const htmlNS='http://www.w3.org/1999/xhtml',xml=new Document();
        const root=xml.createElement('root');xml.append(root);
        const child=xml.createElementNS(htmlNS,'MiXeD');child.setAttribute('DATA','upper');child.setAttribute('data','lower');root.append(child);
        check(child instanceof HTMLElement && child.tagName==='MiXeD' && child.getAttribute('DATA')==='upper' && child.getAttribute('data')==='lower','HTML namespace in XML keeps case');
        check(xml.getElementsByTagName('MiXeD')[0]===child && xml.getElementsByTagName('mixed').length===0,'XML document literal lookup');
        document.body.append(child);check(child.ownerDocument===document && child.tagName==='MIXED' && child.getAttribute('DATA')==='lower','adoption changes HTML folding behavior');
        check([...document.getElementsByTagName('mixed')].includes(child),'HTML document tag folding');
        root.append(child);check(child.ownerDocument===xml && child.tagName==='MiXeD' && child.getAttribute('DATA')==='upper','XML re-adoption preserves stored names');
        const prefixed=document.createElementNS(htmlNS,'sample:div');document.body.append(prefixed);
        check([...document.getElementsByTagName('sample:div')].includes(prefixed) && ![...document.getElementsByTagName('div')].includes(prefixed),'qualified HTML lookup uses full name');
        const imported=document.importNode(root,{selfOnly:false});check(imported.childNodes.length===1 && imported.ownerDocument===document && imported.firstChild.ownerDocument===document,'dictionary import clones descendants');
        check(document.importNode(root,{selfOnly:true}).childNodes.length===0,'dictionary import selfOnly');
        reject(()=>document.importNode(root,{customElementRegistry:{}}),'NotSupportedError');
        const options=function(){};options.is='custom';reject(()=>document.createElementNS(htmlNS,'div',options),'NotSupportedError');
        "#,
    );
}

#[test]
fn cloning_preserves_approved_inline_attribute_handlers_without_string_compilation() {
    let source = br#"<p id='result'>pending</p><button id='original' onclick="document.getElementById('result').textContent='CSP clone handler';return false">clone action</button><script nonce='safe'>
        const original=document.getElementById('original');
        original.onclick=()=>{throw new Error('JavaScript handler property must not be copied');};
        const copy=original.cloneNode(true);copy.id='copy';document.body.append(copy);
        if(copy.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true})))throw new Error('Cloned attribute handler did not cancel');
        if(document.getElementById('result').textContent!=='CSP clone handler')throw new Error('Cloned inline attribute was lost');
        let blocked=false;try{copy.constructor.constructor('return 1')();}catch(error){blocked=error instanceof EvalError;}
        if(!blocked)throw new Error('Clone relaxed string compilation policy');
        </script>"#;
    let session = Session::new_policy(
        source,
        &Default::default(),
        "https://fixture.invalid/",
        &["script-src 'nonce-safe'; script-src-attr 'unsafe-inline'".into()],
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
    assert!(page.text().contains("CSP clone handler"));
}

#[test]
fn private_dom_allocation_ignores_mutable_constructor_super_chains() {
    verify(
        "",
        r#"
        const constructors=[Node,Element,HTMLElement,SVGElement,MathMLElement,Document,DocumentFragment,DocumentType,DOMImplementation],originals=constructors.map(Type=>Object.getPrototypeOf(Type));
        let intercepted=0;const argumentsSeen=[];
        try{
          for(const Type of constructors)Object.setPrototypeOf(Type,function(...args){intercepted++;argumentsSeen.push(args);throw new Error('Public super chain invoked');});
          const inert=new Document(),html=document.implementation.createHTMLDocument('safe');
          const element=document.createElement('p'),svg=document.createElementNS('http://www.w3.org/2000/svg','g'),math=document.createElementNS('http://www.w3.org/1998/Math/MathML','mi');
          const fragment=new DocumentFragment();fragment.append(element,svg,math);document.body.append(fragment);
          const copy=document.importNode(html.body,true);check(copy instanceof HTMLElement && copy.ownerDocument===document,'internal import allocation');
          check(inert instanceof Document && html instanceof Document && element instanceof HTMLElement && svg instanceof SVGElement && math instanceof MathMLElement,'internal typed allocation');
          for(const Type of [Node,Element,HTMLElement,SVGElement,MathMLElement,DocumentType,DOMImplementation])reject(()=>new Type(),'TypeError');
          check(intercepted===0 && argumentsSeen.length===0,'no private initialization through public super');
        }finally{for(let index=0;index<constructors.length;index++)Object.setPrototypeOf(constructors[index],originals[index]);}
        class SubDocument extends Document{};const derived=new SubDocument();check(derived instanceof SubDocument && derived instanceof Document && derived.ownerDocument===null,'public Document subclass prototype');
        "#,
    );
}

#[test]
fn private_dom_brands_survive_weakmap_prototype_interception() {
    verify(
        "",
        r#"
        const prototype=WeakMap.prototype,originalGet=prototype.get,originalSet=prototype.set,originalHas=prototype.has;
        const seen=[];let invalid=false;
        try{
          prototype.get=function(...args){seen.push(this);return Reflect.apply(originalGet,this,args);};
          prototype.set=function(...args){seen.push(this);return Reflect.apply(originalSet,this,args);};
          prototype.has=function(...args){seen.push(this);return Reflect.apply(originalHas,this,args);};
          const inert=new Document(),child=document.createElement('p'),text=new Text('data');
          child.append(text);inert.append(child);
          check(child.ownerDocument===inert && text.ownerDocument===inert && document.defaultView===window && document.body.namespaceURI==='http://www.w3.org/1999/xhtml','private metadata reads');
          const fake=Object.create(Document.prototype);try{Document.prototype.createElement.call(fake,'p');}catch(error){invalid=error instanceof TypeError;}
        }finally{prototype.get=originalGet;prototype.set=originalSet;prototype.has=originalHas;}
        check(invalid && seen.length===0,'private DOM maps never reach mutable WeakMap methods');
        const originalMapGet=Map.prototype.get,originalMapSet=Map.prototype.set,captured=[];
        try{
          Map.prototype.get=function(...args){captured.push(this);return Reflect.apply(originalMapGet,this,args);};
          Map.prototype.set=function(...args){captured.push(this);return Reflect.apply(originalMapSet,this,args);};
          // Metadata lookup/creation and ID indexing must not expose private maps.
          const node=document.createElement('p');node.id='private-index';document.body.append(node);
          check(document.getElementById('private-index')===node && node.ownerDocument===document,'private index behavior');
        }finally{Map.prototype.get=originalMapGet;Map.prototype.set=originalMapSet;}
        check(captured.length===0,'DOM identity/index maps never reach mutable Map methods');
        "#,
    );
}

#[test]
fn internal_detachment_during_adoption_does_not_invoke_overridden_public_methods() {
    verify(
        "",
        r#"
        const inert=document.implementation.createHTMLDocument('source'),parent=inert.body,child=inert.createElement('p');
        child.append(inert.createTextNode('owned'));parent.append(child);let called=0;
        parent.removeChild=()=>{called++;throw new Error('Overridden removeChild invoked');};
        document.body.appendChild(child);
        check(called===0 && child.parentNode===document.body && child.ownerDocument===document && child.firstChild.ownerDocument===document,'insertion performs internal detach and recursive adoption');
        parent.append(child);check(child.ownerDocument===inert,'return to source');
        document.adoptNode(child);check(called===0 && child.parentNode===null && child.ownerDocument===document && child.firstChild.ownerDocument===document,'explicit adoption uses internal detach');
        const target=document.createElement('section');target.insertBefore=()=>{called++;throw new Error('Overridden insertBefore invoked');};
        target.appendChild(child);check(called===0 && child.parentNode===target,'appendChild uses internal insertion');
        "#,
    );
}

#[test]
fn document_all_is_a_stable_live_collection_distinct_from_undefined() {
    verify(
        "<main><p>one</p></main>",
        r#"
        const all=document.all;
        check(all!==undefined && all!==null && typeof all==='object','document.all is an object');
        check(document.all===all,'document.all is stable');
        check(all.length===document.getElementsByTagName('*').length && all[0]===document.documentElement,'all lists elements in document order');
        const before=all.length;document.body.append(document.createElement('section'));
        check(all.length===before+1,'document.all is live');
        // Sanitizer pattern used by Polymer Resin: undefined must not match document.all.
        const filter=value=>value||value===document.all?'sanitized':value;
        check(filter(undefined)===undefined && filter(null)===null && filter(false)===false && filter(0)===0,'falsy values pass through');
        check(filter('x')==='sanitized','truthy values reach the sanitizer');
        check(new Document().all===undefined,'XML documents have no all collection');
        "#,
    );
}

#[test]
fn parent_node_getters_survive_polyfill_wrappers() {
    verify(
        "<main><p>First</p><!-- gap --><aside>Last</aside></main>",
        r#"
        const root=document.documentElement, head=document.head, body=document.body;
        const fragment=document.createDocumentFragment();
        const main=document.querySelector('main');
        fragment.append('text',document.createElement('div'));
        for(const [type,node,first,last,count] of [
          [Document,document,root,root,1],
          [Element,main,main.querySelector('p'),main.querySelector('aside'),2],
          [DocumentFragment,fragment,fragment.lastChild,fragment.lastChild,1]
        ]){
          const expected={children:count,firstElementChild:first,lastElementChild:last,childElementCount:count};
          for(const [name,value] of Object.entries(expected)){
            const descriptor=Object.getOwnPropertyDescriptor(type.prototype,name);
            check(descriptor.configurable && descriptor.enumerable,'interface descriptor '+name);
            const native=descriptor.get;
            Object.defineProperty(type.prototype,name,{...descriptor,get(){return native.call(this);}});
            check((name==='children'?node[name].length:node[name])===value,'wrapped getter '+name);
            reject(()=>native.call(Object.create(type.prototype)),'TypeError');
            reject(()=>native.call(document.createTextNode('text')),'TypeError');
          }
        }
        for(const node of [document,root,main])Object.defineProperty(node,'children',{get(){throw Error('public children');}});
        Object.defineProperty(document,'firstElementChild',{get(){throw Error('public firstElementChild');}});
        check(document.documentElement===root && document.head===head && document.body===body,'document metadata ignores patched accessors');
        check(main.childElementCount===2 && main.firstElementChild.localName==='p','related getters ignore public children');
        fragment.lastChild.remove();
        check(fragment.children.length===0 && fragment.lastElementChild===null,'mutation updates getters');
        "#,
    );
}

#[test]
fn live_ranges_compare_select_and_follow_dom_mutations() {
    verify(
        "<div id='host'>alpha<b>bravo</b><!--gap--><em>charlie</em></div>",
        r#"
        const host=document.getElementById('host'), first=host.firstChild;
        const bold=host.children[0], last=host.children[1], text=last.firstChild;
        const range=document.createRange();
        check(range instanceof Range && range.collapsed && range.startContainer===document,'initial state');
        range.setStart(first,2);range.setEnd(text,3);
        check(String(range)==='phabravocha' && range.commonAncestorContainer===host,'cross-node text');
        check(range.intersectsNode(bold) && !range.intersectsNode(document.head),'node intersections');
        check(range.comparePoint(first,1)===-1 && range.isPointInRange(text,3) && range.comparePoint(text,4)===1,'point ordering');
        const copy=range.cloneRange();
        check(copy!==range && copy.compareBoundaryPoints(Range.START_TO_START,range)===0,'range cloning');
        check(copy.compareBoundaryPoints(Range.START_TO_END,range)===1 && copy.compareBoundaryPoints(Range.END_TO_START,range)===-1,'mixed comparisons');
        reject(()=>range.setStart(first,99),'IndexSizeError');
        reject(()=>range.selectNodeContents(document.firstChild),'InvalidNodeTypeError');
        reject(()=>range.comparePoint(document.createTextNode('detached'),0),'WrongDocumentError');
        reject(()=>Range.prototype.collapse.call({}),'TypeError');
        check(String(range)==='phabravocha','failure preserves boundaries');
        first.insertData(0,'X');check(range.startOffset===3 && String(range)==='phabravocha','text insertion');
        first.replaceData(2,2,'z');check(range.startOffset===2,'replacement moves endpoints inside replaced data');
        const split=text.splitText(1);
        check(range.endContainer===split && range.endOffset===2,'split moves live end');
        last.remove();
        check(range.endContainer===host && range.endOffset===3 && String(range)==='zhabravo','detach retargets to index');
        const selected=new Range();selected.selectNode(bold);
        host.prepend(document.createElement('i'));
        check(String(selected)==='bravo' && selected.startOffset===2,'insert before selected child');
        host.replaceChildren(document.createTextNode('new'));
        check(range.collapsed && selected.collapsed && selected.startContainer===host && selected.startOffset===0,'bulk replacement');
        const table=document.createElement('tbody'), context=new Range();
        context.selectNodeContents(table);
        const fragment=context.createContextualFragment('<tr><td>Cell</td></tr>');
        check(fragment instanceof DocumentFragment && fragment.firstChild instanceof HTMLTableRowElement && fragment.firstChild.textContent==='Cell','table context');
        const scriptRange=document.createRange();
        const scriptFragment=scriptRange.createContextualFragment('<script>globalThis.rangeScriptRan=true</scr'+'ipt><button onclick="globalThis.rangeHandlerRan=true">Test</button>');
        document.body.append(scriptFragment);
        document.querySelector('button').dispatchEvent(new MouseEvent('click'));
        check(!globalThis.rangeScriptRan && !globalThis.rangeHandlerRan,'fragment code stays inert');
        const other=document.implementation.createHTMLDocument(),inert=other.createRange();
        check(inert.startContainer===other && !inert.isPointInRange(host,0),'inert document receiver');
        reject(()=>range.compareBoundaryPoints(Range.START_TO_START,inert),'WrongDocumentError');
        "#,
    );
}

#[test]
fn snapshot_preserves_deep_live_documents_within_dom_budget() {
    let source = br#"<main id="root"></main><script>
      let node=document.getElementById('root');
      for(let i=0;i<180;i++){
        const child=document.createElement('div');
        node.appendChild(child);
        node=child;
      }
      node.textContent='Deep live snapshot';
      Node.prototype.toJSON=()=>{throw new Error('page JSON hook');};
    </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = crate::engine::render(&html, 80).unwrap();
    assert!(page.text().contains("Deep live snapshot"));
}

#[test]
fn snapshot_reuses_depth_across_siblings_and_batch_boundaries() {
    let source = br#"<main id="root"></main><script>
      const root=document.getElementById('root');
      for(let i=0;i<140;i++){
        const child=document.createElement('div');
        child.textContent='Sibling '+i;
        root.appendChild(child);
      }
    </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    let snapshot = session.snapshot().unwrap();
    assert_eq!(session.snapshot().unwrap(), snapshot);
    let page = crate::engine::render(&snapshot, 80).unwrap();
    let expected: Vec<_> = (0..140).map(|index| format!("Sibling {index}")).collect();
    assert_eq!(page.lines, expected);
}

#[test]
fn snapshot_rejects_dom_deeper_than_the_worker_limit() {
    let source = br#"<main id="root"></main><script>
      let node=document.getElementById('root');
      for(let i=0;i<270;i++){
        const child=document.createElement('div');
        node.appendChild(child);
        node=child;
      }
    </script>"#;
    assert!(execute(source).is_err());
}

#[test]
fn terminal_node_index_does_not_retain_detached_dom() {
    let source = br#"<button id="target">Original</button><script>
      const deref=WeakRef.prototype.deref, button=document.getElementById('target');
      const discarded=(()=>{
        const parent=document.createElement('div'), child=document.createElement('span');
        child.id='discarded';
        parent.appendChild(child);
        document.body.appendChild(parent);
        if(document.getElementById('discarded')!==child)throw Error('ID cache did not warm');
        parent.remove();
        return new WeakRef(child);
      })();
      const startupScript=new WeakRef(document.currentScript);
      document.currentScript.remove();
      button.addEventListener('click',()=>{button.textContent='Still clickable';});
      WeakRef.prototype.deref=()=>{throw Error('page WeakRef hook');};
      setTimeout(()=>{
        if(deref.call(discarded)!==undefined || deref.call(startupScript)!==undefined)throw Error('Detached DOM retained');
        document.title='Detached DOM collected';
      },1);
    </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    session._runtime.run_gc();
    session.tick(10).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "Detached DOM collected");
    let html = Html::parse_document(std::str::from_utf8(&session.snapshot().unwrap()).unwrap());
    let id = html
        .select(&Selector::parse("#target").unwrap())
        .next()
        .unwrap()
        .value()
        .attr("data-metis-node-id")
        .unwrap()
        .parse()
        .unwrap();
    session.event(id, "click", None).unwrap();
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert!(page.text().contains("Still clickable"));
}

#[test]
fn snapshot_restarts_after_a_low_memory_exception_between_batches() {
    let source = format!(
        "<main>{}<p id='tail'>Still rendered</p></main>",
        "<span>x</span>".repeat(80)
    );
    let session = Session::new(source.as_bytes(), &Default::default()).unwrap();
    session.context.with(|ctx| {
        let bridge = session.bridge.clone().restore(&ctx).unwrap();
        let original: rquickjs::Function = bridge.get("serialize").unwrap();
        let wrap: rquickjs::Function = ctx
            .eval(
                r#"serialize=>{
                    let batches=0, expected=128;
                    return (restart,batchSize)=>{
                        if(batchSize!==expected)throw Error('retry must use smaller batches');
                        if(restart)batches=0;
                        const chunk=serialize(restart,batchSize);
                        if(++batches===2 && batchSize>1){
                            expected=batchSize===128?16:1;
                            throw new InternalError('out of memory');
                        }
                        return chunk;
                    };
                }"#,
            )
            .unwrap();
        let wrapped: rquickjs::Function = wrap.call((original,)).unwrap();
        bridge.set("serialize", wrapped).unwrap();
    });
    let html = session.snapshot().unwrap();
    let tree = Html::parse_document(std::str::from_utf8(&html).unwrap());
    assert_eq!(tree.select(&Selector::parse("span").unwrap()).count(), 80);
    assert_eq!(tree.select(&Selector::parse("#tail").unwrap()).count(), 1);
}

#[test]
fn document_id_cache_tracks_fragment_insertion_and_cross_document_moves() {
    verify(
        "<main id='host'></main>",
        r#"
      const host=document.getElementById('host'), other=document.implementation.createHTMLDocument('');
      const fragment=document.createDocumentFragment(), target=document.createElement('span');
      check(other.getElementById('shared')===null,'warm other cache');
      target.id='shared';fragment.append(target);
      check(document.getElementById('shared')===null,'detached fragment not indexed');
      host.appendChild(fragment);
      check(document.getElementById('shared')===target,'fragment insertion invalidates cache');
      other.body.appendChild(target);
      check(document.getElementById('shared')===null && other.getElementById('shared')===target,'move invalidates both caches');
      target.id='renamed';
      check(other.getElementById('shared')===null && other.getElementById('renamed')===target,'attribute mutation invalidates owner');
      const named=other.createElement('span');
      named.setAttributeNS('urn:fixture','id','qualified');
      other.body.append(named);
      check(other.getElementById('qualified')===null,'namespaced id excluded');
      other.body.replaceChildren();
      check(other.getElementById('renamed')===null && document.getElementById('host')===host,'bulk removal invalidates owner');
    "#,
    );
}

#[test]
fn descendant_queries_skip_non_elements_without_losing_tree_order() {
    verify(
        "<main id='root'>before<!--ignored--><div id='first'><b id='second'></b>after</div><template><i id='inert'></i></template><div id='third'></div></main>",
        r#"
      const root=document.getElementById('root');
      check(root.querySelector('div,b')===document.getElementById('first'),'first match');
      check([...root.querySelectorAll('div,b')].map(node=>node.id).join(',')==='first,second,third','preorder');
      check(root.getElementsByTagName('*').length===4,'all active elements');
      check(document.getElementById('inert')===null && root.querySelector('#inert')===null,'template isolation');
    "#,
    );
}

#[test]
fn empty_dynamic_script_completions_run_handlers_and_report_deadlines() {
    let source = br#"<script>
      const script = document.createElement('script');
      script.src = '/empty.js';
      script.onload = () => { document.title = 'loaded'; };
      script.onerror = () => { while (true) {} };
      document.head.appendChild(script);
    </script>"#;
    for status in [200, 404] {
        let mut session = Session::new_policy(
            source,
            &Default::default(),
            "https://metis.invalid/",
            &[],
            &crate::limits::Limits::expanded(),
        )
        .unwrap();
        let request = session.take_script_http().unwrap().unwrap();
        assert!(request.script.is_some());
        let result = crate::protocol::ScriptHttpResult {
            id: request.id,
            status,
            url: "https://metis.invalid/empty.js".into(),
            ..Default::default()
        };
        if status == 200 {
            let started = Instant::now();
            session.complete_script_http(&result).unwrap();
            assert!(session.deadline.get() >= started + session.large_script_budget);
            let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
            assert_eq!(page.title, "loaded");
        } else {
            // Exercise the real interrupt path without spending the full expanded budget.
            session.budget = Duration::from_millis(20);
            session.large_script_budget = session.budget;
            let error = session.complete_script_http(&result).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!(
                    "JavaScript execution deadline exceeded (0 byte script, request {})",
                    request.id
                )
            );
        }
    }
}

#[test]
fn script_http_handoff_retries_without_skipping_or_repeating_a_request() {
    let source = br#"<script>
      fetch('/first').catch(()=>{});
      fetch('/second').catch(()=>{});
    </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    session.context.with(|ctx| {
        let bridge = session.bridge.clone().restore(&ctx).unwrap();
        let original: rquickjs::Function = bridge.get("takeScriptHttp").unwrap();
        let wrap: rquickjs::Function = ctx
            .eval(
                r#"take=>{
                    let first=true;
                    return ()=>{
                        const encoded=take();
                        if(first){first=false;throw null;}
                        return encoded;
                    };
                }"#,
            )
            .unwrap();
        let wrapped: rquickjs::Function = wrap.call((original,)).unwrap();
        bridge.set("takeScriptHttp", wrapped).unwrap();
    });
    let first = session.take_script_http().unwrap().unwrap();
    let second = session.take_script_http().unwrap().unwrap();
    assert_eq!(
        (first.id, first.target.as_str()),
        (1, "https://metis.invalid/first")
    );
    assert_eq!(
        (second.id, second.target.as_str()),
        (2, "https://metis.invalid/second")
    );
    assert!(session.take_script_http().unwrap().is_none());
}

#[test]
fn toggle_attribute_preserves_values_and_queues_only_real_changes() {
    verify(
        "<div id='host' hidden='original'></div>",
        r#"
      const host=document.getElementById('host'), native=Element.prototype.toggleAttribute;
      const read=Element.prototype.getAttribute;
      const observer=new MutationObserver(()=>{});
      observer.observe(host,{attributes:true,attributeOldValue:true});
      host.removeAttribute=()=>{throw Error('polyfill must not be called');};
      host.setAttribute=()=>{throw Error('polyfill must not be called');};
      check(native.call(host,'HIDDEN',true)===true && read.call(host,'hidden')==='original','true retains value');
      check(native.call(host,'missing',false)===false,'false absent');
      check(native.call(host,'HIDDEN')===false && read.call(host,'hidden')===null,'toggle removes');
      check(native.call(host,'HIDDEN',undefined)===true && read.call(host,'hidden')==='','toggle adds');
      reject(()=>native.call(host,'bad name',false),'InvalidCharacterError');
      reject(()=>native.call(host),'TypeError');
      reject(()=>native.call({},'hidden'),'TypeError');
      const records=observer.takeRecords();
      check(records.length===2 && records[0].oldValue==='original' &&
            records[1].oldValue===null && records.every(record=>record.attributeName==='hidden'),'actual mutations');
    "#,
    );
}

#[test]
fn document_scripts_images_forms_and_embeds_list_the_current_elements() {
    verify(
        r#"<script id="first">1</script><img id="logo" src="/a.png"><form id="f"></form><embed id="e">"#,
        r#"
      check(Array.from(document.scripts).some(node=>node.id==='first'),'Array.from(document.scripts)');
      check(document.scripts.length===document.getElementsByTagName('script').length,'matches getElementsByTagName');
      check(document.images[0].id==='logo' && document.forms.length===1 && document.embeds.length===1,'members');
      const before=document.scripts.length;
      const added=document.createElement('script');added.id='late';document.body.appendChild(added);
      check(document.scripts.length===before+1 && Array.from(document.scripts).includes(added),'sees new elements');
      added.remove();
      check(document.scripts.length===before,'sees removal');
      check(document.implementation.createHTMLDocument('x').scripts.length===0,'fresh document');
    "#,
    );
}

#[test]
fn web_storage_is_per_document_memory_with_quota_and_property_access() {
    verify(
        "",
        r#"
      check(localStorage!==sessionStorage && localStorage===window.localStorage,'two stable stores');
      check(localStorage.length===0 && localStorage.getItem('a')===null && localStorage.key(0)===null,'starts empty');
      localStorage.setItem('a',1);localStorage.b='two';
      check(localStorage.getItem('a')==='1' && localStorage.b==='two' && localStorage.length===2,'set and property access');
      check(localStorage.key(0)==='a' && localStorage.key(1)==='b' && localStorage.key(2)===null,'insertion order');
      check(Object.keys(localStorage).join()==='a,b' && 'a' in localStorage && !('zzz' in localStorage),'enumeration');
      delete localStorage.a;
      check(localStorage.getItem('a')===null && localStorage.length===1,'delete');
      localStorage.length;
      check(sessionStorage.length===0,'stores are independent');
      localStorage.clear();
      check(localStorage.length===0,'clear');
      reject(()=>{for(let n=0;n<2000;n++)localStorage.setItem('k'+n,'v');},'QuotaExceededError');
      localStorage.clear();
      reject(()=>localStorage.setItem('big','x'.repeat(1048577)),'QuotaExceededError');
      reject(()=>new Storage(),'TypeError');
      reject(()=>Storage.prototype.getItem.call({},'a'),'TypeError');
      check(String(localStorage)==='[object Storage]','tag');
    "#,
    );
}

#[test]
fn collection_constructors_screen_and_observers_exist_for_pages_that_probe_them() {
    verify(
        r#"<p id="a">one</p><p id="b">two</p>"#,
        r#"
      check(document.querySelectorAll('p') instanceof NodeList && document.getElementsByTagName('p') instanceof HTMLCollection,'instanceof');
      check(!({} instanceof NodeList),'plain objects are not collections');
      NodeList.prototype.forEach=Array.prototype.forEach;
      reject(()=>new NodeList(),'TypeError');
      check(screen.width===innerWidth && screen.colorDepth===24 && screen.availWidth===screen.width,'screen');
      reject(()=>new IntersectionObserver(),'TypeError');
      const ro=new ResizeObserver(()=>{throw new Error('never fires');});ro.observe(document.body);ro.disconnect();
    "#,
    );
}

#[test]
fn intersection_observer_reports_every_target_visible_once_and_asynchronously() {
    let source = "<!doctype html><p id='a'>one</p><p id='b'>two</p><p id='out'>pending</p><script>\
        const seen=[];let sync=null;\
        const io=new IntersectionObserver((entries,observer)=>{for(const e of entries)seen.push(e.target.id+':'+e.isIntersecting+':'+e.intersectionRatio);seen.push(observer===io?'same':'other');});\
        io.observe(document.getElementById('a'));io.observe(document.getElementById('b'));io.observe(document.getElementById('a'));\
        sync=seen.length;\
        try{io.observe({});}catch(error){seen.push('rejected:'+error.name);}\
        setTimeout(()=>{document.getElementById('out').textContent='RESULT sync='+sync+' '+seen.join('|');},0);\
        </script>";
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = crate::engine::render(&html, 120).unwrap().text();
    assert!(
        text.contains("RESULT sync=0 rejected:TypeError|a:true:1|b:true:1|same"),
        "{text}"
    );
}

#[test]
fn observer_entries_have_their_fields_on_the_prototype_and_an_area_when_seen() {
    // Pages replace an observer whose entries lack them there, and fetch pictures only for
    // targets that cover some of the view.
    let source = "<!doctype html><img id='a'><img id='gone' style='display:none'><p id='out'>pending</p><script>\
        const has=(type,...names)=>names.every(name=>name in type.prototype);\
        let text=[has(IntersectionObserverEntry,'intersectionRatio','isIntersecting','target'),has(ResizeObserverEntry,'contentRect','borderBoxSize')].join();\
        try{IntersectionObserverEntry.prototype.intersectionRatio;}catch(error){text+=' '+error.name;}\
        new IntersectionObserver(entries=>{for(const e of entries)text+=' '+e.target.id+(e.intersectionRect.height>0 && e.intersectionRect.width>0);}).observe(a);\
        new IntersectionObserver(entries=>{for(const e of entries)text+=' '+e.target.id+e.intersectionRect.height;}).observe(gone);\
        setTimeout(()=>{out.textContent=text;},0);\
        </script>";
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = crate::engine::render(&html, 120).unwrap().text();
    assert!(text.contains("true,true TypeError atrue gone0"), "{text}");
}

#[test]
fn nodes_compare_by_value_with_isequalnode_and_by_identity_with_issamenode() {
    verify(
        r#"<div id="a" class="x" data-k="1"><p>text<!--note--></p><span>two</span></div>
           <div id="b" data-k="1" class="x"><p>text<!--note--></p><span>two</span></div>"#,
        r#"
      const a=document.getElementById('a'),b=document.getElementById('b');
      check(a.isSameNode(a) && !a.isSameNode(b) && !a.isSameNode(null),'isSameNode');
      check(!a.isEqualNode(b),'ids differ');
      const left=a.cloneNode(true),right=a.cloneNode(true);
      check(left.isEqualNode(right) && left.isEqualNode(a) && a.isEqualNode(a),'deep clones are equal');
      right.setAttribute('data-k','2');
      check(!left.isEqualNode(right),'attribute value differs');
      right.setAttribute('data-k','1');right.setAttribute('extra','');
      check(!left.isEqualNode(right),'attribute count differs');
      right.removeAttribute('extra');
      check(left.isEqualNode(right),'back to equal');
      right.querySelector('span').textContent='three';
      check(!left.isEqualNode(right),'descendant text differs');
      right.querySelector('span').textContent='two';
      right.appendChild(document.createElement('i'));
      check(!left.isEqualNode(right),'child count differs');
      const ordered=document.createElement('div');ordered.setAttribute('class','x');ordered.setAttribute('id','o');
      const flipped=document.createElement('div');flipped.setAttribute('id','o');flipped.setAttribute('class','x');
      check(ordered.isEqualNode(flipped),'attribute order is irrelevant');
      check(document.createTextNode('t').isEqualNode(document.createTextNode('t')) && !document.createTextNode('t').isEqualNode(document.createComment('t')),'type and data');
      check(!a.isEqualNode(null) && !a.isEqualNode(undefined),'null is never equal');
      reject(()=>a.isEqualNode({}),'TypeError');
    "#,
    );
}

#[test]
fn expanded_fetch_and_late_small_scripts_keep_the_callback_budget() {
    for (script, ticks) in [
        ("fetch('/data').then(() => document.title = 'done')", 0),
        ("const s=document.createElement('script');s.src='/small.js';s.onload=()=>document.title='done';document.head.appendChild(s)", STARTUP_TICKS),
    ] {
        let mut session = Session::new_policy(
            format!("<script>{script}</script>").as_bytes(), &Default::default(),
            "https://metis.invalid/", &[], &crate::limits::Limits::expanded()
        ).unwrap();
        session.ticks_run = ticks;
        let request = session.take_script_http().unwrap().unwrap();
        let base = url::Url::parse("https://metis.invalid/").unwrap();
        session.complete_script_http(&crate::protocol::ScriptHttpResult {
            id: request.id, status: 200, url: base.join(&request.target).unwrap().to_string(),
            ..Default::default()
        }).unwrap();
        assert!(session.deadline.get() <= Instant::now() + session.budget);
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, "done");
    }
}

#[test]
fn repeated_document_scans_do_not_share_arrays_or_retain_detached_elements() {
    verify(
        "<div class='first' id='first'><span class='inside'></span></div><div id='second'></div>",
        r#"
        const scan=()=>[...document.getElementsByTagName('*')];
        const original=scan(),first=document.getElementById('first'),second=document.getElementById('second');
        const n=original.length;
        const tags=()=>[...document.getElementsByTagName('SPAN')];
        const exposed=tags();
        check(exposed.length===1 && exposed[0]===first.firstChild,'tag case');
        exposed.splice(0);
        check(tags().length===1,'tag result mutation does not corrupt cache');
        check(document.getElementsByTagName('data-trimline').length===0,'absent tag');
        original.splice(0);
        check(scan().length===n && scan().includes(first),'snapshot does not alias cache');
        Object.defineProperty(first,'getAttribute',{value(){throw new Error('overridden');}});
        check(first.className==='first' && first.id==='first','reflect underlying attributes');
        first.className='changed';first.id='moved';
        check(scan().find(el=>el.className==='changed')===first && document.getElementById('moved')===first,'rename');
        second.prepend(first);
        check(scan().indexOf(second)<scan().indexOf(first),'reorder');
        const other=document.implementation.createHTMLDocument('other');
        other.body.appendChild(first);
        check(!scan().includes(first) && scan().length===n-2 && tags().length===0,'detach subtree on adoption');
        check([...other.getElementsByTagName('*')].includes(first),'adopt');
        const fragment=document.createDocumentFragment();
        fragment.append(first);
        second.replaceChildren(fragment);
        check(scan().length===n && scan().includes(first) && tags().length===1,'reinsert via fragment');
        second.textContent='empty';
        check(scan().length===n-2 && !scan().includes(first),'text replacement');
        "#,
    );
}

#[test]
fn a_classic_script_can_be_written_into_its_own_address() {
    // `out.textContent+=' two'`
    let two = "b3V0LnRleHRDb250ZW50Kz0nIHR3byc=";
    let digest = {
        use base64::Engine as _;
        use sha2::Digest as _;
        let sum = sha2::Sha256::digest(b"out.textContent+=' three'");
        base64::engine::general_purpose::STANDARD.encode(sum)
    };
    let html = format!(
        "<p id=out>one</p>\
         <script src=\"data:application/x-javascript; charset=utf-8;base64,{two}\" crossorigin></script>\
         <script src=\"data:text/javascript,out.textContent%2B=' three'\" integrity='sha256-{digest}'></script>\
         <script src=\"data:text/javascript,out.textContent%2B=' forged'\" integrity='sha256-{digest}'></script>\
         <script src=\"data:text/html,out.textContent%2B=' markup'\"></script>\
         <script nonce=n src=\"data:text/javascript,out.textContent%2B=' four'\"></script>\
         <script src=\"data:text/javascript,/*{}*/out.textContent%2B=' huge'\"></script>",
        "x".repeat(300 * 1024)
    );
    let run = |policy: &[&str]| {
        let headers: Vec<String> = policy.iter().map(|value| value.to_string()).collect();
        let session = Session::new_policy(
            html.as_bytes(),
            &Default::default(),
            "https://a.test/",
            &headers,
            &Default::default(),
        )
        .unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
        (page.text(), session.warnings.len())
    };
    let (text, warnings) = run(&[]);
    assert_eq!(text.trim(), "one two three four");
    assert_eq!(warnings, 3);
    // The page's policy decides about them as about any other file.
    assert_eq!(run(&["script-src 'self'"]).0.trim(), "one");
    assert_eq!(run(&["script-src 'nonce-n'"]).0.trim(), "one four");
    // They are not files to fetch.
    let page = crate::engine::render(html.as_bytes(), 100).unwrap();
    assert!(page.resources.is_empty(), "{:?}", page.resources.len());
}

#[test]
fn an_added_script_can_be_written_into_its_own_address() {
    let html = br#"<p id=out></p><script>
        const say=text=>{out.textContent+=text+' ';};
        function add(src,set){
            const s=document.createElement('script');s.src=src;Object.assign(s,set);
            s.onload=()=>say('load');s.onerror=()=>say('error');document.head.append(s);
        }
        add("data:application/x-javascript; charset=utf-8;base64,c2F5KCdvbmUnKQ==",{crossOrigin:'anonymous'});
        add("data:text/javascript,say('two')",{nonce:'n'});
        add("data:text/html,say('markup')");
        add("data:text/javascript,say('forged')",{integrity:'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA='});
        add("/file.js");
    </script>"#;
    let run = |headers: &[String]| {
        let mut session = Session::new_policy(
            html,
            &Default::default(),
            "https://a.test/",
            headers,
            &Default::default(),
        )
        .unwrap();
        let mut asked = Vec::new();
        for step in 0..5 {
            session.tick(step * 100).unwrap();
            while let Some(request) = session.take_script_http().unwrap() {
                asked.push(request.target);
            }
        }
        let page = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
        (page.text().trim().to_owned(), asked)
    };
    let (text, asked) = run(&[]);
    assert_eq!(text, "one load two load error error");
    // Only the real file is asked of the network.
    assert_eq!(asked, ["/file.js"]);
    let policy = ["script-src 'unsafe-inline'".to_owned()];
    assert_eq!(run(&policy).0, "error error error error");
}

#[test]
fn scripts_that_keep_adding_scripts_leave_the_turn_and_end() {
    let html = br#"<p id=out>0</p><script>
        let n=0;
        function more(){
            out.textContent=++n;
            const s=document.createElement('script');s.src='data:text/javascript,more()';
            document.head.append(s);
        }
        more();
    </script>"#;
    let mut session = Session::new(html, &Default::default()).unwrap();
    let count = |session: &Session| -> usize {
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        page.text().trim().parse().unwrap()
    };
    assert!(session.take_script_http().unwrap().is_none());
    assert!((2..=9).contains(&count(&session)), "{}", count(&session));
    for step in 0..60 {
        session.tick(step * 10).unwrap();
        assert!(session.take_script_http().unwrap().is_none());
    }
    // The page's share of requests bounds them all.
    assert!(count(&session) <= 65, "{}", count(&session));
}

#[test]
fn attributes_are_nodes_beside_the_tree() {
    verify(
        "<p id='held' title='first'>Text</p>",
        r#"
        const held=document.getElementById('held'),title=held.getAttributeNode('title');
        check(title instanceof Attr && title instanceof Node && title instanceof EventTarget,'hierarchy');
        check(title.nodeType===Node.ATTRIBUTE_NODE && title.nodeName==='title' && title.textContent==='first','what it says');
        title.textContent='second';check(held.title==='second' && title.nodeValue==='second','written through');
        check(title.parentNode===null && title.firstChild===null && title.nextSibling===null && title.childNodes.length===0 && !title.isConnected && !title.hasChildNodes(),'outside the tree');
        check(title.ownerDocument===document && title.getRootNode()===title && title.contains(title) && !title.contains(held),'its document');
        const copy=title.cloneNode();copy.value='third';
        check(copy!==title && copy.ownerElement===null && copy.name==='title' && held.title==='second','a copy stands alone');
        let heard=0;title.addEventListener('ping',()=>heard++);title.dispatchEvent(new Event('ping'));check(heard===1,'events');
        for(const place of [()=>held.appendChild(title),()=>held.insertBefore(copy,held.firstChild),()=>document.body.replaceChild(copy,held)]){
          let refused='';try{place();}catch(error){refused=error.name;}
          check(refused==='HierarchyRequestError' || refused==='TypeError','not a child: '+refused);
        }
        check(held.isConnected && held.childNodes.length===1,'the tree is as it was');
        reject(()=>new Attr(),'TypeError');
        check(new XMLHttpRequest() instanceof XMLHttpRequestEventTarget && new XMLHttpRequest().upload instanceof XMLHttpRequestEventTarget,'requests');
        check('onload' in XMLHttpRequestEventTarget.prototype && !('onreadystatechange' in XMLHttpRequestEventTarget.prototype),'their handlers');
        reject(()=>new XMLHttpRequestEventTarget(),'TypeError');
        "#,
    );
}
