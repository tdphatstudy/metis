use super::*;

fn verify(fixture: &str, script: &str) {
    let source=format!("<!doctype html>{fixture}<p id='template-result'>pending</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}document.getElementById('template-result').textContent='Template behavior verified';</script>");
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Template behavior verified"));
}

#[test]
fn parsed_template_contents_are_separate_typed_inert_trees() {
    verify("<template id='sample'><p id='hidden'>Hidden</p><template id='nested'><b>Nested</b></template></template>",r#"
        const template=document.getElementById('sample'),content=template.content,hidden=content.getElementById('hidden'),nested=content.getElementById('nested');
        check(template instanceof HTMLTemplateElement && template instanceof HTMLElement && template instanceof Element && Object.prototype.toString.call(template)==='[object HTMLTemplateElement]','template interface');
        check(content instanceof DocumentFragment && content===template.content && content.parentNode===null && content.getRootNode()===content && !content.isConnected,'stable detached content');
        check(template.childNodes.length===0 && template.textContent==='' && template.querySelector('p')===null && document.getElementById('hidden')===null,'content excluded from document descendants');
        const inert=content.ownerDocument;check(inert!==document && inert instanceof Document && inert.defaultView===null && inert.contentType==='text/html' && inert.documentElement===null,'appropriate inert owner document');
        check(hidden.parentNode===content && hidden.ownerDocument===inert && !hidden.isConnected && hidden.textContent==='Hidden','content child identity');
        check(nested instanceof HTMLTemplateElement && nested.ownerDocument===inert && nested.content.ownerDocument===inert && nested.content.firstChild.textContent==='Nested','nested content reuses inert owner');
        const another=document.createElement('template');check(another.content!==content && another.content.ownerDocument===inert,'one inert document per owner, separate fragments');
        const walker=document.createTreeWalker(template);check(walker.nextNode()===null,'walker does not enter associated content');
        const contentWalker=document.createTreeWalker(content,NodeFilter.SHOW_ELEMENT);check(contentWalker.nextNode()===hidden && contentWalker.nextNode()===nested && contentWalker.nextNode()===null,'explicit content walk excludes nested content');
    "#);
}

#[test]
fn template_creation_and_content_getter_validate_interfaces_and_namespaces() {
    verify(
        "",
        r#"
        const template=document.createElement('TEMPLATE');check(template instanceof HTMLTemplateElement && template.content.childNodes.length===0,'HTML creation folds name');
        reject(()=>new HTMLTemplateElement(),'TypeError');reject(()=>HTMLTemplateElement(),'TypeError');
        const getter=Object.getOwnPropertyDescriptor(HTMLTemplateElement.prototype,'content').get;
        for(const value of [null,{},document.createElement('div'),Object.create(HTMLTemplateElement.prototype)])reject(()=>getter.call(value),'TypeError');
        reject(()=>{'use strict';template.content=document.createDocumentFragment();},'TypeError');
        const xml=new Document(),foreign=xml.createElement('template'),html=xml.createElementNS('http://www.w3.org/1999/xhtml','template'),svg=xml.createElementNS('http://www.w3.org/2000/svg','template');
        check(!(foreign instanceof HTMLTemplateElement) && !(svg instanceof HTMLTemplateElement) && foreign.content===undefined && svg.content===undefined,'foreign template is ordinary element');
        check(html instanceof HTMLTemplateElement && html.content.ownerDocument!==xml && html.content.ownerDocument.contentType==='application/xml' && html.content.ownerDocument.defaultView===null,'HTML namespace template in XML has inert XML owner');
        const parent=Object.getPrototypeOf(HTMLTemplateElement);let intercepted=0;
        try{Object.setPrototypeOf(HTMLTemplateElement,()=>{intercepted++;throw new Error('public constructor invoked');});check(document.createElement('template').content instanceof DocumentFragment && template.cloneNode() instanceof HTMLTemplateElement,'private factory and clone');}finally{Object.setPrototypeOf(HTMLTemplateElement,parent);}
        check(intercepted===0,'no public constructor interception');
    "#,
    );
}

#[test]
fn template_clone_import_and_adoption_preserve_nested_content_without_copying_listeners() {
    verify("<template id='sample'><button id='action'>Action</button><template id='nested'><i>Inner</i></template></template>",r#"
        const sample=document.getElementById('sample'),action=sample.content.firstChild;let calls=0;action.addEventListener('click',()=>calls++);
        const shallow=sample.cloneNode(),deep=sample.cloneNode(true);
        check(shallow instanceof HTMLTemplateElement && shallow.content.childNodes.length===0,'shallow clone has empty content');
        check(deep.content!==sample.content && deep.content.ownerDocument===sample.content.ownerDocument && deep.content.firstChild!==action && deep.content.firstChild.textContent==='Action','deep clone separate content');
        const inner=deep.content.querySelector('template');check(inner.content.firstChild.textContent==='Inner' && inner.content.ownerDocument===deep.content.ownerDocument,'nested deep clone');
        deep.content.firstChild.dispatchEvent(new Event('click'));check(calls===0,'content listeners not cloned');
        const other=document.implementation.createHTMLDocument('other'),imported=other.importNode(sample,true),inert=imported.content.ownerDocument;
        check(imported.ownerDocument===other && inert!==sample.content.ownerDocument && inert!==other && inert.defaultView===null && imported.content.firstChild.ownerDocument===inert,'import creates target owner content');
        other.body.append(imported);check(imported.isConnected && !imported.content.firstChild.isConnected && imported.content.ownerDocument===inert,'connected template leaves content inert');
        const retained=sample.content;other.adoptNode(sample);check(sample.ownerDocument===other && sample.content===retained && retained.ownerDocument===inert && retained.firstChild.ownerDocument===inert && retained.querySelector('template').content.ownerDocument===inert,'adoption recursively rehomes associated content');
        document.body.append(deep.content);check(deep.content.childNodes.length===0 && document.getElementById('action').ownerDocument===document && document.getElementById('nested').content.ownerDocument!==document,'content fragment transfers actual nodes');
    "#);
}

#[test]
fn ordinary_template_children_and_host_including_cycles_follow_tree_rules() {
    verify(
        "<template id='sample'><b>Content</b></template>",
        r#"
        const template=document.getElementById('sample'),content=template.content,originalParent=template.parentNode,ordinary=document.createElement('i');ordinary.textContent='Ordinary';template.append(ordinary);
        check(template.firstChild===ordinary && template.textContent==='Ordinary' && template.querySelector('i')===ordinary && content.firstChild.textContent==='Content','append targets ordinary children, not content');
        reject(()=>content.append(template),'HierarchyRequestError');check(content.childNodes.length===1 && template.parentNode===originalParent,'host-including cycle rejected without mutation');
        const container=document.createElement('div');container.append(template);reject(()=>content.append(container),'HierarchyRequestError');check(container.firstChild===template && content.firstChild.textContent==='Content','ancestor host cycle rejected');
        template.textContent='Replacement';check(template.textContent==='Replacement' && content.firstChild.textContent==='Content','textContent does not replace associated content');
        const copy=template.cloneNode(true);check(copy.textContent==='Replacement' && copy.content.firstChild.textContent==='Content','clone preserves both trees');
    "#,
    );
}

#[test]
fn template_observation_does_not_cross_the_content_boundary_and_activation_is_observable() {
    verify(
        "<template id='sample'><p>Initial</p></template><section id='destination'></section>",
        r#"
        const template=document.getElementById('sample'),content=template.content,text=content.firstChild.firstChild,destination=document.getElementById('destination');
        const outside=new MutationObserver(()=>{}),inside=new MutationObserver(()=>{});outside.observe(template,{childList:true,characterData:true,subtree:true});inside.observe(content,{childList:true,characterData:true,characterDataOldValue:true,subtree:true});
        text.data='Changed';let records=inside.takeRecords();check(outside.takeRecords().length===0 && records.length===1 && records[0].target===text && records[0].oldValue==='Initial','associated contents are a separate observer subtree');
        outside.disconnect();outside.observe(destination,{childList:true,subtree:true,characterData:true});destination.append(content);
        records=outside.takeRecords();check(records.length===1 && records[0].addedNodes[0]===destination.firstChild && destination.firstChild.ownerDocument===document && content.ownerDocument!==document,'fragment activation and ownership');
        records=inside.takeRecords();check(records.length===1 && records[0].removedNodes[0]===destination.firstChild,'content removal batch observed');
        inside.disconnect();outside.disconnect();
    "#,
    );
}

#[test]
fn associated_content_clone_depth_is_bounded_and_style_applies_after_activation() {
    verify(
        "",
        r#"
        const root=document.createElement('template');let cursor=root;
        for(let index=0;index<270;index++){const nested=document.createElement('template');cursor.content.append(nested);cursor=nested;}
        reject(()=>root.cloneNode(true),'RangeError');check(root.content.firstChild instanceof HTMLTemplateElement,'failed deep clone preserves source');
    "#,
    );
    let source=br#"<template id='sample'><style>#activated{color:lime}</style><p id='activated'>Activated style</p></template><script>document.body.append(document.getElementById('sample').content);</script>"#;
    let before = crate::engine::render(source, 100).unwrap();
    assert!(!before.text().contains("Activated style"));
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let after = crate::engine::render(&html, 100).unwrap();
    assert!(after.text().contains("Activated style"));
    assert!(after
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("lime")));
}

#[test]
fn inert_template_scripts_styles_metadata_and_resource_references_do_not_activate() {
    let source=br#"<template id='sample'><title>Wrong title</title><base href='https://blocked.invalid/'><meta http-equiv='Content-Security-Policy' content="script-src 'none'; style-src 'none'"><style>p{display:none}</style><link rel='stylesheet' href='/inert.css'><script>throw new Error('Inert inline script executed');</script><script src='/inert.js'></script><p id='hidden'>Hidden text</p></template><title>Actual title</title><p id='result'>Visible result</p><script>document.getElementById('result').textContent='Active script executed';</script>"#;
    let resources = BTreeMap::from([
        (
            "/inert.js".into(),
            "throw new Error('Inert external script executed');".into(),
        ),
        ("/inert.css".into(), "p{display:none}".into()),
    ]);
    let (html, warnings) = execute_resources(source, &resources).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    for bytes in [source.as_slice(), html.as_slice()] {
        let page = crate::engine::render_resources(bytes, 100, &resources).unwrap();
        assert_eq!(page.title, "Actual title");
        assert_eq!(page.base_url, "https://metis.invalid/");
        assert!(page.resources.is_empty(), "{:?}", page.resources);
        assert!(page.text().contains(if bytes == source {
            "Visible result"
        } else {
            "Active script executed"
        }));
        assert!(!page.text().contains("Hidden text"));
    }
}

#[test]
fn inert_snapshot_content_still_spends_the_tree_complexity_budget() {
    let source = br#"<p>Bounded inert snapshot</p><template id="inert"></template><script>
      let parent=document.getElementById('inert').content;
      for(let i=0;i<260;i++){
        const child=document.createElement('div');
        parent.appendChild(child);
        parent=child;
      }
    </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(session.snapshot().is_err());
}

#[test]
fn inert_contents_cannot_activate_when_template_namespace_context_changes() {
    let source=br#"<p id='result'>Visible namespace result</p><script>
      const html='http://www.w3.org/1999/xhtml',svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
      for(const name of ['template','h:template']){
        const template=document.createElementNS(html,name),style=document.createElement('style'),link=document.createElement('link'),base=document.createElement('base');
        style.textContent='p{display:none}';link.setAttribute('rel','stylesheet');link.setAttribute('href','/must-not-load.css');base.setAttribute('href','https://must-not-use.invalid/');
        template.content.append(style,link,base);svg.append(template);
        if(template.content.childNodes.length!==3 || template.content.ownerDocument===document)throw new Error('Content ownership lost');
      }
      document.body.append(svg);
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = crate::engine::render(&html, 100).unwrap();
    assert!(page.text().contains("Visible namespace result"));
    assert!(page.resources.is_empty(), "{:?}", page.resources);
    assert_eq!(page.base_url, "https://metis.invalid/");
}

#[test]
fn template_rows_and_controls_do_not_leak_into_active_tables_or_forms() {
    let source=br#"<table><tbody><template><tr><td>Hidden template row</td></tr></template><tr><td>Visible row<template>Hidden intrinsic text</template></td></tr></tbody></table><form action='/submit'><input name='actual' value='one'><template><input name='inert' value='bad'></template><select name='pick'><template><option selected value='bad'>Hidden option</option></template><option value='good'>Good option</option></select></form>"#;
    let page = crate::engine::render(source, 100).unwrap();
    let text = page.text();
    assert!(text.contains("Visible row"));
    assert!(
        !text.contains("Hidden template row")
            && !text.contains("Hidden intrinsic text")
            && !text.contains("Hidden option"),
        "{text}"
    );
    assert_eq!(page.forms.len(), 1);
    assert_eq!(
        page.forms[0].params(page.forms[0].button(None)),
        vec![
            ("actual".into(), "one".into()),
            ("pick".into(), "good".into())
        ]
    );
}

#[test]
fn large_inert_payload_stays_in_the_vm_without_consuming_snapshot_bytes() {
    let source = br#"<template id="inert"></template><p id="result"></p><script>
      const template=document.getElementById('inert'), payload='x'.repeat(4200000);
      for(let i=0;i<2;i++){
        const element=document.createElement('section');
        element.setAttribute('data-hidden',payload);
        template.content.appendChild(element);
      }
      document.getElementById('result').textContent=template.content.lastChild.getAttribute('data-hidden').length===payload.length?'Inert payload retained':'Payload lost';
    </script>"#;
    let session = Session::new_policy(
        source,
        &Default::default(),
        "https://fixture.invalid/",
        &[],
        &crate::limits::Limits::expanded(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let snapshot = session.snapshot().unwrap();
    assert!(snapshot.len() < 1024);
    let page = crate::engine::render(&snapshot, 80).unwrap();
    assert!(page.text().contains("Inert payload retained"));
}

#[test]
fn cloning_large_inert_subtrees_keeps_order_ownership_and_observation() {
    verify(
        "<template id='list'></template>",
        r#"
      const template=document.getElementById('list'), original=template.content;
      for(let i=0;i<500;i++){
        const row=document.createElement('span');
        row.textContent=String(i);
        original.appendChild(row);
      }
      const observer=new MutationObserver(()=>{});
      observer.observe(original,{childList:true,subtree:true});
      const other=document.implementation.createHTMLDocument('');
      const copy=other.importNode(template,true), content=copy.content;
      check(observer.takeRecords().length===0,'detached clone does not mutate the source');
      check(content.childNodes.length===500 && content.firstChild.textContent==='0' &&
            content.lastChild.textContent==='499','preserved order');
      check(content.firstChild.parentNode===content && content.firstChild.ownerDocument===content.ownerDocument &&
            content.ownerDocument!==original.ownerDocument,'target inert owner');
      "#,
    );
}
