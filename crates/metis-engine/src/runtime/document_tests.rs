use super::*;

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
        check(document.getElementsByTagName('mixed').includes(child),'HTML document tag folding');
        root.append(child);check(child.ownerDocument===xml && child.tagName==='MiXeD' && child.getAttribute('DATA')==='upper','XML re-adoption preserves stored names');
        const prefixed=document.createElementNS(htmlNS,'sample:div');document.body.append(prefixed);
        check(document.getElementsByTagName('sample:div').includes(prefixed) && !document.getElementsByTagName('div').includes(prefixed),'qualified HTML lookup uses full name');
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
