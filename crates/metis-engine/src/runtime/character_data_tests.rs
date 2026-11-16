use super::*;

fn verify(fixture: &str, script: &str) {
    let source = format!(
        "<!doctype html>{fixture}<p id='character-result'>pending</p><script>\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};\
         {script}\
         document.getElementById('character-result').textContent='Character data behavior verified';\
         </script>"
    );
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Character data behavior verified"));
}

#[test]
fn character_data_interfaces_preserve_parsed_nodes_and_live_data_properties() {
    verify(
        "<div id='host'>initial<!--note--><b>element</b></div>",
        r#"
        const host=document.getElementById('host'),text=host.firstChild,comment=text.nextSibling;
        check(text instanceof Text && text instanceof CharacterData && text instanceof Node && !(text instanceof Element),'parsed Text inheritance');
        check(comment instanceof Comment && comment instanceof CharacterData && !(comment instanceof Text),'parsed Comment inheritance');
        check(text.data==='initial' && text.length===7 && text.nodeValue==='initial' && text.textContent==='initial','parsed data views');
        text.data='changed';check(text.nodeValue==='changed' && text.textContent==='changed' && host.textContent==='changedelement','data reaches Node views');
        text.nodeValue='value';check(text.data==='value','nodeValue reaches data');
        text.textContent='content';check(text.data==='content','textContent reaches data');
        text.data=null;check(text.data==='' && text.length===0,'data null becomes empty');
        text.data=undefined;check(text.data==='undefined','data undefined remains DOMString');
        text.data='a';text.appendData(null);text.appendData(undefined);check(text.data==='anullundefined','method DOMString conversion');
        const constructed=new Text('日本語'),made=document.createTextNode('Tiếng Việt'),empty=new Text(),nil=new Text(null),newComment=new Comment('comment');
        check(constructed.data==='日本語' && constructed.ownerDocument===document && made instanceof Text && made.data==='Tiếng Việt' && made.ownerDocument===document,'Text construction/creation/ownership');
        check(empty.data==='' && nil.data==='null' && newComment instanceof CharacterData && newComment.data==='comment' && newComment.ownerDocument===document,'public constructor defaults');
        check(Object.prototype.toString.call(text)==='[object Text]' && Object.prototype.toString.call(comment)==='[object Comment]','interface tags');
        reject(()=>{'use strict';text.length=1;},'TypeError');
        const pi=document.createProcessingInstruction('target','payload');
        check(pi instanceof ProcessingInstruction && pi instanceof CharacterData && !(pi instanceof Text) && pi.target==='target' && pi.data==='payload' && pi.nodeName==='target' && pi.ownerDocument===document,'processing instruction identity');
        pi.appendData(' amended');check(pi.data==='payload amended' && pi.target==='target','PI data operations');
        reject(()=>{'use strict';pi.target='forged';},'TypeError');
        "#,
    );
}

#[test]
fn character_data_edits_use_utf16_offsets_webidl_counts_and_clamped_ranges() {
    verify(
        "",
        r#"
        const text=new Text('A😀B');
        check(text.length===4 && text.substringData(1,2)==='😀','UTF16 length and substring');
        check(text.substringData(1,1).charCodeAt(0)===0xD83D && text.substringData(2,1).charCodeAt(0)===0xDE00,'UTF16 surrogate offsets');
        text.insertData(1,'中');check(text.data==='A中😀B','insert at code-unit offset');
        text.deleteData(2,2);check(text.data==='A中B','delete UTF16 span');
        text.replaceData(1,1,'é');check(text.data==='AéB','replace data');
        text.insertData(4294967297,'!');check(text.data==='A!éB','unsigned32 offset conversion');
        text.deleteData(3,-1);check(text.data==='A!é','unsigned32 negative count clamps to remaining data');
        text.replaceData(Infinity,1,'Z');check(text.data==='Z!é','nonfinite unsigned offset converts to zero');
        text.appendData('!');check(text.substringData(2,999999)==='é!' && text.substringData(text.length,10)==='','counts clamp and end offset allowed');
        text.data='whole';text.deleteData(0,4294967296);check(text.data==='whole','unsigned32 count wrap');
        text.insertData({valueOf(){return 1;}},{toString(){return 'X';}});check(text.data==='wXhole','argument conversion');
        const before=text.data;
        for(const action of [()=>text.substringData(99,1),()=>text.substringData(-1,1),()=>text.insertData(99,'x'),()=>text.deleteData(99,0),()=>text.replaceData(99,1,'x')])reject(action,'IndexSizeError');
        check(text.data===before,'range errors preserve existing data');
        "#,
    );
}

#[test]
fn text_splitting_maintains_sibling_order_contiguous_text_and_document_ownership() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'),left=new Text('left'),text=new Text('A😀B'),right=new Text('right'),barrier=new Comment('barrier'),after=new Text('after');
        host.append(left,text,right,barrier,after);
        check(text.wholeText==='leftA😀Bright' && left.wholeText===text.wholeText && after.wholeText==='after','wholeText stops at non-Text siblings');
        const tail=text.splitText(3);
        check(text.data==='A😀' && tail.data==='B' && tail instanceof Text && tail.ownerDocument===document && tail.parentNode===host && text.nextSibling===tail && tail.nextSibling===right,'split node data/order/owner');
        check(tail.wholeText==='leftA😀Bright','split preserves wholeText');
        const empty=tail.splitText(1);check(empty.data==='' && empty.previousSibling===tail && empty.nextSibling===right,'split at end inserts empty Text');
        const detached=new Text('detached'),second=detached.splitText(3);check(detached.data==='det' && second.data==='ached' && second.parentNode===null && second.ownerDocument===document && second.wholeText==='ached','detached split');
        const original=text.data;reject(()=>text.splitText(99),'IndexSizeError');check(text.data===original && text.nextSibling===tail,'invalid split preserves node/tree');
        const surrogate=new Text('A😀B'),half=surrogate.splitText(2);check(surrogate.length===2 && half.length===2 && surrogate.data.charCodeAt(1)===0xD83D && half.data.charCodeAt(0)===0xDE00,'split counts UTF16 units');
        // Recombine before the JSON snapshot: this test checks JS string/DOM
        // behavior without asserting lone-surrogate HTML serialization support.
        surrogate.appendData(half.data);half.data='';check(surrogate.data==='A😀B','split halves can be rejoined');
        const inert=document.implementation.createHTMLDocument('inert'),foreign=inert.createTextNode('foreign');inert.body.append(foreign);
        const foreignTail=foreign.splitText(3);check(foreignTail.ownerDocument===inert && foreignTail.parentNode===inert.body && foreign.data==='for' && foreignTail.data==='eign','split retains inert-document ownership');
        "#,
    );
}

#[test]
fn character_data_rejects_invalid_receivers_arguments_and_failed_coercions() {
    verify(
        "",
        r#"
        const text=new Text('unchanged');
        reject(()=>new CharacterData(),'TypeError');reject(()=>new ProcessingInstruction(),'TypeError');
        reject(()=>Text('x'),'TypeError');reject(()=>Comment('x'),'TypeError');
        reject(()=>new Text(Symbol()),'TypeError');reject(()=>new Comment(Symbol()),'TypeError');
        const data=Object.getOwnPropertyDescriptor(CharacterData.prototype,'data'),length=Object.getOwnPropertyDescriptor(CharacterData.prototype,'length');
        reject(()=>data.get.call({}),'TypeError');reject(()=>data.set.call({},'x'),'TypeError');reject(()=>length.get.call({}),'TypeError');
        reject(()=>CharacterData.prototype.appendData.call(document.createElement('p'),'x'),'TypeError');
        reject(()=>Text.prototype.splitText.call(new Comment('x'),0),'TypeError');
        reject(()=>Object.getOwnPropertyDescriptor(Text.prototype,'wholeText').get.call(new Comment('x')),'TypeError');
        reject(()=>Object.getOwnPropertyDescriptor(ProcessingInstruction.prototype,'target').get.call(text),'TypeError');
        for(const action of [()=>text.substringData(),()=>text.substringData(0),()=>text.appendData(),()=>text.insertData(0),()=>text.deleteData(0),()=>text.replaceData(0,1),()=>text.splitText()])reject(action,'TypeError');
        for(const action of [()=>text.data=Symbol(),()=>text.appendData(Symbol()),()=>text.insertData(Symbol(),'x'),()=>text.deleteData(0,1n),()=>text.substringData(1n,1),()=>text.replaceData(0,1,Symbol()),()=>text.splitText(1n)])reject(action,'TypeError');
        let failed=false;try{text.replaceData(0,1,{toString(){throw new Error('conversion failure');}});}catch(error){failed=error.message==='conversion failure';}check(failed && text.data==='unchanged','coercion failure propagates without data mutation');
        "#,
    );
}

#[test]
fn character_data_edits_and_comments_cannot_inject_snapshot_markup() {
    let (html, warnings) = execute(
        br#"<div id='host'></div><script>
        const host=document.getElementById('host'),text=document.createTextNode('plain '),comment=new Comment('note');
        text.appendData('<a href="/injected">literal link</a>');comment.replaceData(0,4,'--><a href="/comment">comment injection</a><!--');
        host.append(text,comment);const tail=text.splitText(6);tail.insertData(0,'safe ');
        </script>"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = crate::engine::render(&html, 100).unwrap();
    assert!(page.links.is_empty());
    assert!(page.text().contains("literal link"));
    assert!(!page.text().contains("comment injection"));
    let parsed = Html::parse_document(std::str::from_utf8(&html).unwrap());
    assert_eq!(parsed.select(&Selector::parse("a").unwrap()).count(), 0);
}

#[test]
fn character_data_allocation_does_not_call_mutable_public_super_constructors() {
    verify(
        "",
        r#"
        const types=[CharacterData,Text,Comment,ProcessingInstruction],parents=types.map(type=>Object.getPrototypeOf(type));
        let intercepted=0,keys=[];
        function trap(...args){intercepted++;keys.push(...args);return {};}
        try{
          for(const type of types)Object.setPrototypeOf(type,trap);
          const text=new Text('safe text'),comment=new Comment('safe comment');
          check(text instanceof Text && text instanceof CharacterData && text instanceof Node && text.data==='safe text' && text.ownerDocument===document,'Text remains genuine after constructor chain mutation');
          check(comment instanceof Comment && comment instanceof CharacterData && comment.data==='safe comment','Comment remains genuine after constructor chain mutation');
          const created=document.createTextNode('factory'),madeComment=document.createComment('factory comment'),pi=document.createProcessingInstruction('target','factory instruction');
          check(created instanceof Text && madeComment instanceof Comment && pi instanceof ProcessingInstruction && pi.target==='target','document factories bypass public constructors');
          const tail=text.splitText(4);check(text.data==='safe' && tail.data===' text' && tail instanceof Text && tail.ownerDocument===document,'split bypasses public constructors');
          class SubText extends Text{constructor(){super('subclass');}}
          const subclass=new SubText();check(subclass instanceof SubText && subclass instanceof Text && subclass.data==='subclass','public subclass construction retains new.target prototype');
          reject(()=>new CharacterData(),'TypeError');reject(()=>new ProcessingInstruction(),'TypeError');
          check(intercepted===0 && keys.length===0,'no public super interception or internal initialization leak');
        }finally{for(let index=0;index<types.length;index++)Object.setPrototypeOf(types[index],parents[index]);}
        "#,
    );
}
