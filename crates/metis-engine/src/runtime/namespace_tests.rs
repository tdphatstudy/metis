use super::*;

fn verify(fixture: &str, script: &str) {
    let source = format!(
        "<!doctype html>{fixture}<p id='namespace-result'>pending</p><script>\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};\
         {script}\
         document.getElementById('namespace-result').textContent='Namespace behavior verified';\
         </script>"
    );
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Namespace behavior verified"));
}

#[test]
fn parsed_namespace_identity_and_foreign_case_survive_input_construction() {
    verify(
        r#"<svg id='svg' viewBox='0 0 2 2'><linearGradient id='gradient'></linearGradient><foreignObject><div id='html-child'></div></foreignObject></svg><math id='math'><mi id='math-child'>x</mi></math>"#,
        r#"
        const html='http://www.w3.org/1999/xhtml',svg='http://www.w3.org/2000/svg',math='http://www.w3.org/1998/Math/MathML';
        check(document.documentElement.namespaceURI===html && document.body.localName==='body' && document.body.tagName==='BODY','HTML identity');
        const root=document.getElementById('svg'),gradient=document.getElementById('gradient');
        check(root.namespaceURI===svg && root.localName==='svg' && root.tagName==='svg' && root.prefix===null,'SVG namespace');
        check(gradient.localName==='linearGradient' && gradient.nodeName==='linearGradient','foreign mixed-case element');
        check(root.getAttribute('viewBox')==='0 0 2 2' && root.getAttribute('viewbox')===null,'foreign attribute sensitivity');
        check(document.getElementsByTagName('linearGradient')[0]===gradient && document.getElementsByTagName('lineargradient').length===0,'foreign tag matching');
        check(document.getElementById('html-child').namespaceURI===html,'foreign integration point');
        check(document.getElementById('math').namespaceURI===math && document.getElementById('math-child').namespaceURI===math,'MathML metadata');
        document.body.setAttribute('DATA-UPPER','yes');check(document.body.getAttribute('data-upper')==='yes','HTML attr folding retained');
        reject(()=>Object.getOwnPropertyDescriptor(Element.prototype,'namespaceURI').get.call({}),'TypeError');
        reject(()=>{'use strict';root.namespaceURI=html;},'TypeError');
        "#,
    );
}

#[test]
fn namespaced_creation_keeps_metadata_case_attributes_and_real_dom_behavior() {
    verify(
        "",
        r#"
        const html='http://www.w3.org/1999/xhtml',svg='http://www.w3.org/2000/svg';
        const div=document.createElementNS(html,'div');div.id='created';div.textContent='多言語 namespace text';document.body.append(div);
        check(div.namespaceURI===html && div.localName==='div' && div.tagName==='DIV' && div.prefix===null && div.ownerDocument===document && div.isConnected,'HTML namespace creation');
        let called=0;div.addEventListener('test',()=>called++);div.dispatchEvent(new Event('test'));check(called===1 && document.getElementById('created')===div,'actual node events/index');
        const gradient=document.createElementNS(svg,'linearGradient');
        check(gradient.namespaceURI===svg && gradient.localName==='linearGradient' && gradient.tagName==='linearGradient','SVG case preserved');
        gradient.setAttribute('viewBox','first');gradient.setAttribute('viewbox','second');gradient.removeAttribute('viewbox');
        check(gradient.getAttribute('viewBox')==='first' && gradient.getAttribute('viewbox')===null,'foreign attr case on creation');
        const prefixed=document.createElementNS('urn:example','sample:Card');
        check(prefixed.prefix==='sample' && prefixed.localName==='Card' && prefixed.tagName==='sample:Card' && prefixed.namespaceURI==='urn:example','qualified name split');
        const empty=document.createElementNS('','Card'),nil=document.createElementNS(null,'Card');
        check(empty.namespaceURI===null && nil.namespaceURI===null && empty.tagName==='Card','null namespace normalization');
        check(document.createElement('DIV').namespaceURI===html && document.createElement('DIV').localName==='div','legacy createElement HTML default');
        const serialized=prefixed.toJSON();check(serialized.namespace==='urn:example' && serialized.prefix==='sample' && serialized.tag==='Card','snapshot carries metadata');
        "#,
    );
}

#[test]
fn invalid_namespace_calls_fail_without_allocating_or_mutating_the_document() {
    verify(
        "",
        r#"
        const before=document.body.childNodes.length,xml='http://www.w3.org/XML/1998/namespace',xmlns='http://www.w3.org/2000/xmlns/';
        reject(()=>document.createElementNS(),'TypeError');
        reject(()=>document.createElementNS.call({},null,'div'),'TypeError');
        reject(()=>document.createElementNS(Symbol(), 'div'),'TypeError');
        reject(()=>document.createElementNS(null, Symbol()),'TypeError');
        for(const name of ['', 'a b','a/b','a>b',':div','a:'])reject(()=>document.createElementNS('urn:example',name),'InvalidCharacterError');
        for(const ns of [null,''])reject(()=>document.createElementNS(ns,'sample:div'),'NamespaceError');
        reject(()=>document.createElementNS('urn:example','xml:lang'),'NamespaceError');
        reject(()=>document.createElementNS('urn:example','xmlns'),'NamespaceError');
        reject(()=>document.createElementNS(xmlns,'div'),'NamespaceError');
        check(document.createElementNS(xml,'xml:lang').prefix==='xml' && document.createElementNS(xmlns,'xmlns').namespaceURI===xmlns,'reserved namespaces accepted correctly');
        reject(()=>document.createElementNS('urn:example','a'.repeat(1025)),'QuotaExceededError');
        reject(()=>document.createElementNS('x'.repeat(4097),'div'),'QuotaExceededError');
        reject(()=>document.createElementNS(null,'div',{is:'fancy-div'}),'NotSupportedError');
        reject(()=>document.createElementNS(null,'div',{customElementRegistry:{}}),'NotSupportedError');
        const dotted=document.createElementNS(null,'name.with.dots');reject(()=>document.body.append(dotted),'NotSupportedError');
        check(document.body.childNodes.length===before,'failures leave document intact');
        const recovered=document.createElementNS('http://www.w3.org/1999/xhtml','p');recovered.textContent='Recovered';document.body.append(recovered);
        "#,
    );
}

#[test]
fn qualified_name_snapshot_preserves_prefix_and_rejects_markup_breakout() {
    let mut node = DomNode {
        tag: "Card".into(),
        namespace: Some("urn:example".into()),
        prefix: Some("sample".into()),
        ..Default::default()
    };
    let mut output = String::new();
    to_html(&node, &mut output, 0, &mut 0, crate::engine::MAX_INPUT).unwrap();
    assert_eq!(output, "<sample:Card></sample:Card>");
    node.prefix = Some("sample><script".into());
    assert!(to_html(
        &node,
        &mut String::new(),
        0,
        &mut 0,
        crate::engine::MAX_INPUT
    )
    .is_err());
}

#[test]
fn prefixed_style_text_is_not_rawtext_and_prefixed_void_tags_are_closed() {
    let source = br#"<p>Before</p><script>
        const style=document.createElementNS('urn:example','sample:style');
        style.textContent='<a href="/injected">Injected</a><img src="/hidden.png">';
        document.body.append(style);
        const br=document.createElementNS('urn:example','sample:br');br.textContent='Inside prefixed br';document.body.append(br);
        const after=document.createElement('p');after.textContent='After';document.body.append(after);
    </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let source = std::str::from_utf8(&html).unwrap();
    assert!(source.contains("<sample:style"));
    assert!(source.contains("&lt;a href="));
    assert!(source.contains("Inside prefixed br</sample:br>"));
    let page = crate::engine::render(&html, 100).unwrap();
    assert!(page.links.is_empty());
    let reparsed = Html::parse_document(source);
    assert_eq!(
        reparsed.select(&Selector::parse("a,img").unwrap()).count(),
        0
    );
    assert!(page.text().contains("Inside prefixed br"));
    assert!(page.text().contains("After"));
}

#[test]
fn foreign_style_and_html_style_moved_into_svg_cannot_create_markup() {
    for html_namespace in [false, true] {
        let namespace = if html_namespace {
            "http://www.w3.org/1999/xhtml"
        } else {
            "http://www.w3.org/2000/svg"
        };
        let source = format!(
            r#"<p id="before">Before</p><svg id="foreign"></svg><script>
            const style=document.createElementNS('{namespace}','style');
            style.appendChild(document.createTextNode('/* <a href="/injected">Injected</a><img src="/hidden.png"> </sty'));
            style.appendChild(document.createTextNode('LE><a href="/second">Second injection</a> */ #before {{color:lime}}'));
            document.getElementById('foreign').append(style);
            </script>"#
        );
        let (html, warnings) = execute(source.as_bytes()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let output = std::str::from_utf8(&html).unwrap();
        assert!(output.contains("\\3c a href="));
        assert!(output.contains("\\3c /styLE>"));
        let reparsed = Html::parse_document(output);
        assert_eq!(
            reparsed.select(&Selector::parse("a,img").unwrap()).count(),
            0
        );
        assert_eq!(
            reparsed
                .select(&Selector::parse("svg style").unwrap())
                .count(),
            1
        );
        let page = crate::engine::render(&html, 100).unwrap();
        assert!(page.links.is_empty());
        assert!(page.text().contains("Before"));
    }
}

#[test]
fn snapshot_text_expansion_stops_at_the_output_budget() {
    let mut output = String::new();
    push_escaped(&mut output, "a<&\"日本語>", 64).unwrap();
    assert_eq!(output, "a&lt;&amp;&quot;日本語&gt;");
    let limit = output.len() + 5;
    assert!(push_escaped(&mut output, "&&", limit).is_err());
    assert_eq!(output.len(), limit);
}

#[test]
fn expanded_html_snapshot_can_exceed_the_standard_document_ceiling() {
    let source = format!("<div>{}</div>", "x".repeat(2_100_000));
    let standard = Session::new(source.as_bytes(), &Default::default());
    assert!(standard.is_err());
    let expanded = Session::new_policy(
        source.as_bytes(),
        &Default::default(),
        "https://fixture.invalid/",
        &[],
        &crate::limits::Limits::expanded(),
    )
    .unwrap();
    let html = expanded.snapshot().unwrap();
    assert!(html.len() > crate::engine::MAX_INPUT);
    assert!(html.len() < 4_000_000);
}

#[test]
fn namespaced_attributes_survive_parsing_and_cloning() {
    verify(
        "<svg id='image'><use id='icon' xlink:href='#one'></use></svg><a id='link'>Plain</a>",
        r#"
        const xlink='http://www.w3.org/1999/xlink', icon=document.getElementById('icon');
        check(icon.getAttributeNS(xlink,'href')==='#one','parsed xlink');
        check(icon.getAttributeNS(null,'href')===null,'namespace isolation');
        icon.setAttributeNS(xlink,'xlink:href','#two');
        check(icon.getAttribute('xlink:href')==='#two' && icon.cloneNode().getAttributeNS(xlink,'href')==='#two','write and clone');
        icon.removeAttributeNS(xlink,'href');
        check(!icon.hasAttributeNS(xlink,'href') && !icon.hasAttribute('xlink:href'),'remove live attribute');
        icon.setAttributeNS(null,'data-Test','exact');
        check(icon.getAttributeNS(null,'data-Test')==='exact','null namespace case');
        reject(()=>icon.setAttributeNS(null,'xlink:href','#invalid'),'NamespaceError');
        reject(()=>icon.setAttributeNS('urn:other','xml:lang','en'),'NamespaceError');
        const link=document.getElementById('link');
        link.setAttributeNS('urn:other','href','/namespace-only');
        check(link.getAttributeNS('urn:other','href')==='/namespace-only','unprefixed namespaced attribute');
        "#,
    );
    let (snapshot, warnings) = execute(
        b"<a id='link'>Plain</a><script>document.getElementById('link').setAttributeNS('urn:other','href','/namespace-only')</script>",
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&snapshot, 80)
        .unwrap()
        .links
        .is_empty());
}

#[test]
fn element_properties_do_not_throw_during_non_element_ancestor_walks() {
    verify(
        r#"<main id="container"><span id="start" class="part">text</span></main><svg id="icon"></svg>"#,
        r#"
        const start=document.getElementById('start'),text=start.firstChild;
        const names=[];
        for(let node=text;node;node=node.parentNode)if(node.id)names.push(node.id);
        check(names.join(',')==='start,container','read through document boundary');
        for(const node of [document,document.createDocumentFragment(),text,document.createComment('')]){
          for(const key of ['id','className','tagName','style','innerText']){
            check(!(key in node) && node[key]===undefined,key+' is absent on '+node.nodeName);
          }
        }
        for(const key of ['id','className','tagName','style']){
          const descriptor=Object.getOwnPropertyDescriptor((key==='style'?HTMLElement:Element).prototype,key);
          reject(()=>descriptor.get.call(document),'TypeError');
          if(descriptor.set)reject(()=>descriptor.set.call(text,'ignored'),'TypeError');
        }
        const icon=document.getElementById('icon');
        check(start.innerText==='text' && start.className==='part' && start.tagName==='SPAN','HTML properties');
        icon.className.baseVal='glyph';icon.style.color='red';
        check(icon.className.baseVal==='glyph' && icon.tagName==='svg' && icon.style.color==='red','SVG properties');
        start.id='changed';start.className='updated';start.innerText='new';
        check(document.getElementById('changed')===start && start.classList.contains('updated') && start.textContent==='new','reflected properties');
        "#,
    );
}
