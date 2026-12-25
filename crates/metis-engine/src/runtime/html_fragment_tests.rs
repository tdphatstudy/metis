use super::*;

fn verify(script: &str) {
    let html = format!("<p id='result'>Pending fragment</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};const reject=(callback,name)=>{{try{{callback();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}</script>");
    let (html, warnings) = execute(html.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Fragment behavior verified"));
}

#[test]
fn inner_html_builds_live_multilingual_nodes_decodes_entities_and_serializes_edits() {
    verify(
        r#"
      const host=document.createElement('div');document.body.append(host);
      host.innerHTML='<p data-title="&quot;&amp;">Tiếng Việt &amp; 日本語 &NotEqualTilde; &#x1F642;</p><!-- note --><b>bold<i>mixed</b>tail</i>';
      check(host.firstChild.textContent==='Tiếng Việt & 日本語 ≂̸ 🙂','decoded Unicode/entity text');
      check(host.firstChild.getAttribute('data-title')==='"&' && host.childNodes[1] instanceof Comment,'attributes and comment identity');
      check(host.children.length===3 && host.children[1].textContent==='boldmixed' && host.lastChild.textContent==='tail','formatting reconstruction');
      check(host.firstChild.ownerDocument===document && host.firstChild.isConnected,'real owned/connected nodes');
      host.firstChild.textContent='<Live & edits>';host.firstChild.setAttribute('title','"&');
      const encoded=host.innerHTML;check(encoded.includes('&lt;Live &amp; edits&gt;') && encoded.includes('title="&quot;&amp;"'),'getter uses current DOM and escapes');
      host.innerHTML=encoded;check(host.firstChild.textContent==='<Live & edits>','serialized content round trips');
      host.innerHTML=null;check(host.childNodes.length===0 && host.innerHTML==='','null empties');
      host.innerHTML=undefined;check(host.textContent==='undefined','undefined conversion');
      document.getElementById('result').textContent='Fragment behavior verified';
    "#,
    );
}

#[test]
fn fragment_parsing_uses_table_select_rcdata_and_foreign_contexts() {
    verify(
        r#"
      const table=document.createElement('table');table.innerHTML='<tr><td>Cell &amp; text</td></tr>';
      check(table.firstChild && table.firstChild.localName==='tbody' && table.querySelector('td').textContent==='Cell & text','table insertion mode');
      const select=document.createElement('select');select.innerHTML='<div>ignored tag</div><option value=a>Alpha<option value=b>Beta';
      check(select.children.length===2 && select.children[0].localName==='option' && select.children[1].textContent==='Beta','select insertion mode');
      const textarea=document.createElement('textarea');textarea.innerHTML='<b>&amp; plain</b>';
      check(textarea.childNodes.length===1 && textarea.firstChild instanceof Text && textarea.textContent==='<b>& plain</b>','RCDATA context');
      const host=document.createElement('div');host.innerHTML='<svg><linearGradient id="gradient"></linearGradient><foreignObject><p>HTML integration</p></foreignObject></svg><math><mi>x</mi></math>';
      check(host.firstChild instanceof SVGElement && host.firstChild.firstChild.localName==='linearGradient','SVG name adjustment');
      check(host.querySelector('linearGradient')===host.firstChild.firstChild && host.querySelector('lineargradient')===null,'foreign selector names stay case sensitive');
      check(host.querySelector('p') instanceof HTMLElement && host.lastChild instanceof MathMLElement,'foreign integration namespace');
      const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');svg.innerHTML='<circle cx="4"/><text>SVG text</text>';
      check(svg.children.length===2 && svg.firstChild instanceof SVGElement,'SVG fragment context');
      const form=document.createElement('form'),inside=document.createElement('div');form.append(inside);inside.innerHTML='<form><input name=q></form>';
      check(inside.querySelector('form')===null && inside.querySelector('input')!==null,'form ancestor affects parsing');
      document.getElementById('result').textContent='Fragment behavior verified';
    "#,
    );
}

#[test]
fn template_inner_html_creates_inert_nested_content_with_real_activation_and_clone() {
    verify(
        r#"
      const template=document.createElement('template');document.body.append(template);
      template.innerHTML='<section><h2>Tiếng Việt</h2><button>Count 0</button><template><i>Nested</i></template></section>';
      const content=template.content,section=content.firstChild,button=section.querySelector('button');
      check(template.childNodes.length===0 && template.textContent==='' && template.querySelector('button')===null,'associated content stays inert');
      check(section.ownerDocument===content.ownerDocument && !section.isConnected && content.ownerDocument.defaultView===null,'inert ownership');
      const inner=section.querySelector('template');check(inner.content.firstChild.textContent==='Nested' && inner.content.ownerDocument===content.ownerDocument,'nested associated content');
      check(template.innerHTML.includes('<template><i>Nested</i></template>'),'getter includes nested associated content');
      button.textContent='Count 1';const copy=template.cloneNode(true);check(copy.content.querySelector('button').textContent==='Count 1','clone sees parsed live nodes');
      let clicks=0;button.addEventListener('click',()=>{button.textContent='Count '+(++clicks+1);});
      document.body.append(content);button.dispatchEvent(new Event('click'));
      check(button.isConnected && button.ownerDocument===document && button.textContent==='Count 2' && content.childNodes.length===0,'actual nodes activated with retained listeners');
      check(template.innerHTML==='' && inner.content.ownerDocument!==document,'content drained, nested template remains inert');
      document.getElementById('result').textContent='Fragment behavior verified';
    "#,
    );
}

#[test]
fn fragment_replacement_batches_observation_and_failed_admission_preserves_old_children() {
    verify(
        r#"
      const host=document.createElement('div'),old=document.createElement('button');host.append(old);let calls=0;old.addEventListener('click',()=>calls++);
      const records=[],observer=new MutationObserver(batch=>records.push(...batch));observer.observe(host,{childList:true});
      host.innerHTML='<p>First</p><p>Second</p>';const added=host.childNodes.slice(),batch=observer.takeRecords();
      check(batch.length===1 && batch[0].removedNodes[0]===old && batch[0].addedNodes.length===2 && batch[0].addedNodes[0]===added[0],'one replacement mutation with actual nodes');
      check(old.parentNode===null,'old children detached');old.dispatchEvent(new Event('click'));check(calls===1,'detached listener retained');
      reject(()=>{host.innerHTML='x'.repeat(1048577);},'QuotaExceededError');
      reject(()=>{host.innerHTML='<b>'.repeat(270);},'QuotaExceededError');
      reject(()=>{host.innerHTML='<tag_name>unsupported snapshot name</tag_name>';},'NotSupportedError');
      reject(()=>{host.innerHTML=Symbol();},'TypeError');
      reject(()=>{host.innerHTML={toString(){throw new RangeError('conversion');}};},'RangeError');
      check(host.childNodes.length===2 && host.firstChild===added[0] && observer.takeRecords().length===0,'failed admission leaves old DOM and observer state intact');
      const descriptor=Object.getOwnPropertyDescriptor(Element.prototype,'innerHTML');
      reject(()=>descriptor.get.call({}),'TypeError');reject(()=>descriptor.set.call(document,'x'),'TypeError');
      const xml=new Document(),element=xml.createElement('root');reject(()=>{element.innerHTML='<a/>';},'NotSupportedError');
      check(typeof __metisHTMLParser==='undefined' && typeof __metisHTMLFragmentFactory==='undefined','private bootstrap removed');
      document.getElementById('result').textContent='Fragment behavior verified';
    "#,
    );
}

#[test]
fn fragment_scripts_and_event_attributes_never_compile_or_execute_during_insertion_or_clone() {
    verify(
        r#"
      const host=document.createElement('div');document.body.append(host);globalThis.unexpected=0;
      host.innerHTML='<script>unexpected=1<'+'/script><button onclick="unexpected=2">Safe button</button><img onerror="unexpected=3">';
      const button=host.querySelector('button');button.dispatchEvent(new Event('click'));
      const copy=host.cloneNode(true);copy.querySelector('button').dispatchEvent(new Event('click'));document.body.append(copy);
      check(unexpected===0 && host.querySelector('script')!==null && host.querySelector('button').onclick===null,'scripts remain DOM nodes but never execute; handlers fail closed');
      document.getElementById('result').textContent='Fragment behavior verified';
    "#,
    );
}

#[test]
fn embedded_parser_does_not_install_file_or_network_module_loading() {
    let html = br#"<p id="result">pending</p><script>
      const check=(ok,msg)=>{if(!ok)throw new Error(msg)};
      // An absolute path is an HTTPS request to the document origin. The
      // simulated broker refuses it. No filesystem load is permitted,
      // nor a data address that is not a script.
      Promise.all(['file:///etc/passwd','data:text/plain,1','/etc/passwd'].map(name=>import(name).then(()=>{throw new Error('External module was loaded');},()=>true))).then(values=>{
        check(values.every(Boolean),'external module imports denied');
        const element=document.createElement('div');element.innerHTML='<p>Still usable</p>';
        check(element.firstChild.textContent==='Still usable','parser survives failed imports');
        document.getElementById('result').textContent='Fragment behavior verified';
      });
    </script>"#;
    let (out, warnings, requests) =
        super::tests::execute_with_broker(html, &BTreeMap::new(), &BTreeMap::new());
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].target, "https://metis.invalid/etc/passwd");
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(out.as_bytes(), 100)
        .unwrap()
        .text()
        .contains("Fragment behavior verified"));
}

#[test]
fn adjacent_markup_and_outer_html_use_the_parent_context_and_atomic_changes() {
    verify(
        r#"
      const host=document.createElement('div'),item=document.createElement('p');
      document.body.append(host);host.append(item);
      item.setAttribute('title','a&"');item.textContent='middle';
      item.insertAdjacentHTML('afterBegin','<b>first</b>');
      item.insertAdjacentHTML('beforeend','&amp;last');
      item.insertAdjacentHTML('beforebegin','<i>left</i>');
      item.insertAdjacentHTML('AFTEREND','<i>right</i>');
      check(item.outerHTML==='<p title="a&amp;&quot;"><b>first</b>middle&amp;last</p>','outer serialization');
      check(host.textContent==='leftfirstmiddle&lastright','four insertion positions');
      const old=host.innerHTML;
      reject(()=>item.insertAdjacentHTML('bad','x'),'SyntaxError');
      reject(()=>item.insertAdjacentHTML('beforeend'),'TypeError');
      reject(()=>item.outerHTML='x'.repeat(1048577),'QuotaExceededError');
      reject(()=>document.documentElement.outerHTML='<html></html>','NoModificationAllowedError');
      check(host.innerHTML===old,'atomic failures');
      const log=[];new MutationObserver(rows=>log.push(...rows)).observe(host,{childList:true});
      item.outerHTML='<em>new</em><br>';
      check(!item.isConnected && host.children.length===4 && host.textContent==='leftnewright','replace fragment');
      item.outerHTML='ignored';
      reject(()=>item.insertAdjacentHTML('beforebegin','x'),'NoModificationAllowedError');
      const table=document.createElement('table');
      table.insertAdjacentHTML('beforeend','<tr><td>A</td></tr>');
      table.querySelector('td').outerHTML='<td>B</td><td>C</td>';
      check(table.outerHTML==='<table><tbody><tr><td>B</td><td>C</td></tr></tbody></table>','table context');
      const template=document.createElement('template');template.innerHTML='<input>';
      check(template.outerHTML==='<template><input></template>','template serialization');
      const fragment=document.createDocumentFragment();fragment.append(item);
      item.outerHTML='<a>detached</a>';check(fragment.firstChild.localName==='a','fragment parent');
      host.insertAdjacentHTML('afterbegin','<script>throw 1</scr'+'ipt><button onclick="throw 2">OK</button>');
      host.querySelector('button').click();
      Promise.resolve().then(()=>{
        check(log[0].removedNodes[0]===item && log[0].addedNodes.length===2,'one replacement mutation');
        document.getElementById('result').textContent='Fragment behavior verified';
      });
    "#,
    );
}

#[test]
fn dom_parser_produces_inert_html_documents_and_allows_explicit_imports() {
    let html=br#"<p id=result>waiting</p>
    <script>
        const ok=(v,msg)=>{if(!v)throw Error(msg);};
        const parser=new DOMParser();
        const markup='<!doctype html><!--start--><title>Another &amp; new</title><base href="https://other.invalid/">'
          +'<table><tr><td>Cell</table><a id=jump href="./path">Imported</a>'
          +'<noscript><em>Visible fallback</em></noscript><template><b>Template</b></template>'
          +'<button onclick="window.failed=true">Test</button>'
          +'<script src="/must-not-load.js"></scr'+'ipt><script>window.failed=true</scr'+'ipt>';
        const parsed=parser.parseFromString(markup,'text/html');
        ok(parsed!==document && parsed instanceof Document && parsed.ownerDocument===null,'separate document');
        ok(parsed.defaultView===null && parsed.location===null && parsed.readyState==='complete','inert document');
        ok(parsed.contentType==='text/html' && parsed.URL===document.URL,'source URL');
        ok(parsed.doctype.name==='html' && parsed.childNodes[1].nodeType===8 && parsed.title==='Another & new','doctype');
        ok(parsed.querySelector('table > tbody > tr > td').textContent==='Cell','HTML insertion modes');
        ok(parsed.querySelector('noscript em').textContent==='Visible fallback','scripting disabled');
        ok(parsed.querySelector('template').content.firstChild.ownerDocument!==document,'template');
        ok(parsed.getElementById('jump').href==='https://other.invalid/path','inert document base');
        const copy=document.importNode(parsed.getElementById('jump'),true);
        document.body.append(copy);
        ok(copy.ownerDocument===document && parsed.getElementById('jump')!==copy && copy.isConnected,'copy');
        ok(copy.href!==parsed.getElementById('jump').href,'import uses active document base');
        const button=document.adoptNode(parsed.querySelector('button'));
        document.body.append(button);button.click();
        document.body.append(document.adoptNode(parsed.scripts[0]));
        ok(!window.failed && !document.querySelector('table') && !document.querySelector('base'),'no inline execution');
        document.getElementById('result').textContent='Inert document verified';
    </script>"#;
    let mut session = Session::new(html, &Default::default()).unwrap();
    session.tick(100).unwrap();
    assert!(session.take_script_http().unwrap().is_none());
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let rendered = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
    assert!(rendered.text().contains("Inert document verified"));
    assert!(rendered.text().contains("Imported"));
    assert!(!rendered.text().contains("Visible fallback"));
}

#[test]
fn dom_parser_rejects_unknown_types_and_excessive_depth_without_partial_insertions() {
    verify(
        r#"
        const parser=new DOMParser();
        reject(()=>DOMParser(),'TypeError');
        reject(()=>parser.parseFromString('a'),'TypeError');
        reject(()=>parser.parseFromString.call({},'a','text/html'),'TypeError');
        reject(()=>parser.parseFromString('a','bogus'),'TypeError');
        reject(()=>parser.parseFromString('<x/>','text/xml'),'NotSupportedError');
        reject(()=>parser.parseFromString('<div>'.repeat(260),'text/html'),'QuotaExceededError');
        reject(()=>parser.parseFromString('x'.repeat(1048577),'text/html'),'QuotaExceededError');
        check(!document.querySelector('div') && typeof __metisHTMLParser==='undefined','unchanged document');
        const parsed=parser.parseFromString('<p id=t>Tiếng Việt &amp; 日本語','text/html');
        check(parsed.body.firstChild.textContent==='Tiếng Việt & 日本語','parser recovers');
        document.getElementById('result').textContent='Fragment behavior verified';
    "#,
    );
}
