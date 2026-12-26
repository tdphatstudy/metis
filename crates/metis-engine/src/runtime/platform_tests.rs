use super::*;

/// Runs a script that stores its result in `#result`; failed checks become warnings.
fn run(body: &str) -> String {
    let html = format!(
        "<p id='result'>pending</p><script>
        const check=(actual,expected)=>{{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));}};
        const fails=(name,run)=>{{try{{run();}}catch(error){{if(error.name===name)return;throw error;}}throw new Error('accepted, expected '+name);}};
        {body}</script>"
    );
    let mut session = Session::new(html.as_bytes(), &Default::default()).unwrap();
    for step in 1..=3 {
        session.tick(step * 100).unwrap();
    }
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
}
const DONE: &str = "document.getElementById('result').textContent='verified';";

#[test]
fn intl_segments_text_into_letters_words_and_sentences() {
    let text = run(&format!(
        r#"
        const split=(value,granularity)=>[...new Intl.Segmenter('en',{{granularity}}).segment(value)];
        const texts=(value,granularity)=>split(value,granularity).map(part=>part.segment).join('|');
        check(texts('Tie\u0302\u0301ng'),'T|i|e\u0302\u0301|n|g');
        check(split('\u{{1F468}}\u200D\u{{1F469}}\u200D\u{{1F467}}\u{{1F44D}}\u{{1F3FD}}\u{{1F1FB}}\u{{1F1F3}}\u{{1F1FB}}\u{{1F1F3}}\u2764\uFE0F').length,5);
        check(split('한국어').length,3);
        check(texts("Don't pay 3.50, bạn!",'word'),"Don't| |pay| |3.50|,| |bạn|!");
        check(split('Hi, you','word').filter(part=>part.isWordLike).map(part=>part.index).join(),'0,4');
        check(texts('One. Two? v1.2 is out!\nEnd','sentence'),'One. |Two? |v1.2 is out!\n|End');
        const segments=new Intl.Segmenter().segment('ab\u0301c');
        check(segments.containing(2).index,1);check(segments.containing(4),undefined);
        check(split('').length,0);check(split('\ud800x').length,2);
        check(split('a'.repeat(20000)).length,20000);check(split('a'.repeat(200000),'word').length,1);
        check(new Intl.Segmenter('vi').resolvedOptions().granularity,'grapheme');
        fails('RangeError',()=>new Intl.Segmenter('en',{{granularity:'line'}}));
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn intl_formats_numbers_for_the_claimed_locales() {
    let text = run(&format!(
        r#"
        const n=(value,locale,options)=>new Intl.NumberFormat(locale,options).format(value).replace(/ /g,' ');
        check(n(1234567.891,'en-US'),'1,234,567.891');
        check(n(1234567.891,'vi-VN'),'1.234.567,891');
        check(n(33300000,'vi',{{style:'currency',currency:'VND'}}),'33.300.000 ₫');
        check(n(1.005,'en-US',{{style:'currency',currency:'USD'}}),'$1.01');
        check(n(-0.5,'en-US',{{style:'percent'}}),'-50%');
        check(n(1234567,'en-US',{{notation:'compact'}}),'1.2M');
        check(n(999999,'en-US',{{notation:'compact'}}),'1M');
        check(n(0.00012345,'en-US',{{maximumSignificantDigits:3}}),'0.000123');
        check(n(1234.5,'en-US',{{maximumSignificantDigits:3}}),'1,230');
        check(n(12345678901234567890n,'en-US'),'12,345,678,901,234,567,890');
        check(n(NaN),'NaN');check(n(-Infinity),'-∞');
        check((1234.5).toLocaleString(),'1,234.5');
        check(Intl.NumberFormat('xx').resolvedOptions().locale,'en-US');
        check(Intl.NumberFormat.supportedLocalesOf(['fr','vi-VN']).join(),'vi-VN');
        fails('TypeError',()=>new Intl.NumberFormat('en',{{style:'currency'}}));
        fails('RangeError',()=>new Intl.NumberFormat('en',{{maximumFractionDigits:101}}));
        fails('RangeError',()=>new Intl.NumberFormat('not a locale'));
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn intl_formats_dates_lists_and_relative_times() {
    let text = run(&format!(
        r#"
        const at=Date.UTC(2026,11,5,15,4,9),d=(locale,options)=>new Intl.DateTimeFormat(locale,options).format(at);
        check(d('en-US'),'12/5/2026');check(d('en-GB'),'05/12/2026');
        check(d('en-CA'),'2026-12-05');
        check(d('vi',{{dateStyle:'short'}}),'5/12/26');
        check(d('en-CA',{{month:'long',day:'numeric'}}),'December 5');
        check(d('en-CA',{{dateStyle:'medium',timeStyle:'short'}}),'Dec 5, 2026, 3:04 p.m.');
        const localDate=new Intl.DateTimeFormat('en-CA',{{timeZone:'America/New_York',year:'numeric',month:'2-digit',day:'2-digit'}});
        check(localDate.format(Date.UTC(2026,0,1,2)),'2025-12-31');
        check(localDate.formatToParts(at).map(p=>p.type).join(','),'year,literal,month,literal,day');
        check(d('en-US',{{dateStyle:'medium',timeStyle:'short'}}),'Dec 5, 2026, 3:04 PM');
        check(d('vi',{{dateStyle:'medium',timeStyle:'short',timeZone:'Asia/Bangkok'}}),'22:04 5 thg 12, 2026');
        check(new Date(at).toLocaleDateString('en-US',{{month:'long',year:'numeric'}}),'December 2026');
        check(new Date(NaN).toLocaleString(),'Invalid Date');
        check(Intl.DateTimeFormat().resolvedOptions().timeZone,'UTC');
        check(d('en-US',{{timeZone:'America/New_York',timeStyle:'short'}}),'10:04 AM');
        fails('RangeError',()=>d('en',{{timeZone:'America/Nowhere'}}));
        fails('TypeError',()=>d('en',{{dateStyle:'short',day:'numeric'}}));
        check(new Intl.RelativeTimeFormat('en',{{numeric:'auto'}}).format(-1,'day'),'yesterday');
        check(new Intl.RelativeTimeFormat('vi').format(-3,'weeks'),'3 tuần trước');
        check(new Intl.ListFormat('en').format(['a','b','c']),'a, b, and c');
        check(new Intl.PluralRules('en',{{type:'ordinal'}}).select(22),'two');
        check(['b10','á','b2','a'].sort(new Intl.Collator('vi',{{numeric:true}}).compare).join(),'a,á,b2,b10');
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn intl_uses_utc_transitions_for_named_zones_and_repeated_hours() {
    let text = run(&format!(
        r#"
        const clock=timeZone=>new Intl.DateTimeFormat('en-US',{{timeZone,hourCycle:'h23',
            hour:'2-digit',minute:'2-digit',timeZoneName:'short'}});
        const east=clock('america/new_york');
        check(east.resolvedOptions().timeZone,'America/New_York');
        const spring=Date.UTC(2025,2,9,7),fall=Date.UTC(2025,10,2,6);
        check(east.format(spring-1),'01:59 EST');
        check(east.format(spring),'03:00 EDT');
        check(east.format(fall-1),'01:59 EDT');
        check(east.format(fall),'01:00 EST');
        check(clock('US/Eastern').format(fall),east.format(fall));
        check(clock('Australia/Sydney').format(Date.UTC(2026,0,1)),'11:00 AEDT');
        check(clock('Australia/Sydney').format(Date.UTC(2026,6,1)),'10:00 AEST');
        check(clock('Europe/London').format(Date.UTC(2026,6,1)),'01:00 BST');
        check(clock('Asia/Kathmandu').format(Date.UTC(2026,0,1)),'05:45 GMT+5:45');
        check(clock('-03:30').format(Date.UTC(2026,0,1)),'20:30 GMT-3:30');
        check(Intl.supportedValuesOf('timeZone').includes('Europe/Paris'),true);
        fails('RangeError',()=>clock('toString'));
        fails('RangeError',()=>clock('__proto__'));
        fails('RangeError',()=>clock('+24:00'));
        fails('RangeError',()=>Intl.supportedValuesOf('constructor'));
        fails('RangeError',()=>east.format(Date.UTC(2100,0,1)));
        fails('RangeError',()=>east.format(Date.UTC(1900,0,1)-1));
        check(clock('UTC').format(Date.UTC(2100,0,1)),'00:00 UTC');
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn crypto_random_values_are_fresh_bounded_and_checked() {
    let text = run(&format!(
        r#"
        const one=crypto.getRandomValues(new Uint8Array(64)),two=crypto.getRandomValues(new Uint8Array(64));
        if(one.join()===two.join() || one.every(byte=>byte===0))throw new Error('not random');
        if(!/^[0-9a-f]{{8}}-[0-9a-f]{{4}}-4[0-9a-f]{{3}}-[89ab][0-9a-f]{{3}}-[0-9a-f]{{12}}$/.test(crypto.randomUUID()))throw new Error('uuid');
        fails('QuotaExceededError',()=>crypto.getRandomValues(new Uint8Array(65537)));
        fails('TypeMismatchError',()=>crypto.getRandomValues(new Float32Array(4)));
        fails('TypeError',()=>new Crypto());
        check(typeof crypto.subtle.digest,'function');
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
    // Two documents never share a sequence.
    let read = || run("document.getElementById('result').textContent=crypto.randomUUID();");
    assert_ne!(read(), read());
}

#[test]
fn chacha20_matches_the_rfc_8439_zero_key_vector() {
    let runtime = rquickjs::Runtime::new().unwrap();
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        let install: rquickjs::Function = ctx.eval(include_str!("crypto.js")).unwrap();
        install.call::<_, ()>(("0".repeat(64),)).unwrap();
        let bytes: Vec<u8> = ctx
            .eval("Array.from(crypto.getRandomValues(new Uint8Array(16)))")
            .unwrap();
        assert_eq!(
            bytes,
            [
                0x76, 0xb8, 0xe0, 0xad, 0xa0, 0xf1, 0x3d, 0x90, 0x40, 0x5d, 0x6a, 0xe5, 0x53, 0x86,
                0xbd, 0x28
            ]
        );
    });
}

#[test]
fn blobs_files_readers_and_structured_clone_work_in_memory() {
    let text = run(&format!(
        r#"
        const blob=new Blob(['xin ',new Uint8Array([99,104]),new Blob(['ào'])],{{type:'Text/Plain'}});
        check(blob.size,9);check(blob.type,'text/plain');check(blob.slice(0,3).size,3);
        const file=new File(['x'],'a.txt',{{lastModified:5}});
        check(file.name+file.lastModified+(file instanceof Blob),'a.txt5true');
        fails('TypeError',()=>new Blob('text'));
        const copy=structuredClone({{list:[1,new Date(5)]}});check(copy.list[1].getTime(),5);
        fails('DataCloneError',()=>structuredClone(()=>1));
        check(window.top,window);check(window.parent,window);
        const reader=new FileReader();
        reader.onload=async()=>{{
          check(reader.result,'data:text/plain;base64,eGluIGNow6Bv');check(await blob.text(),'xin chào');
          {DONE}
        }};
        reader.readAsDataURL(blob);
        fails('InvalidStateError',()=>reader.readAsText(blob));"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn rules_inserted_through_a_style_sheet_reach_the_layout() {
    let run = |script: &str| {
        let html = format!(
            "<style id='s'>.kept{{font-weight:bold}}</style><p class='gone'>secret</p><p class='kept'>shown</p><script>{script}</script>"
        );
        let (html, warnings) = execute(html.as_bytes()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        crate::engine::render(&html, 80).unwrap().text()
    };
    let insert = "const sheet=document.getElementById('s').sheet;
        if(sheet.cssRules.length!==1 || document.styleSheets[0]!==sheet)throw new Error('sheet');
        sheet.insertRule('.gone{display:none}',1);
        if(sheet.cssRules[1].selectorText!=='.gone' || document.getElementById('s').textContent.includes('gone'))throw new Error('rule');";
    let text = run(insert);
    assert!(!text.contains("secret") && text.contains("shown"), "{text}");
    let text = run(&format!("{insert}sheet.deleteRule(1);"));
    assert!(text.contains("secret"), "{text}");
    // New text replaces the sheet, inserted rules included.
    let text = run(&format!(
        "{insert}document.getElementById('s').textContent='.kept{{display:none}}';"
    ));
    assert!(text.contains("secret") && !text.contains("shown"), "{text}");
    let text = run(
        "const sheet=document.getElementById('s').sheet;let refused=0;
        for(const [rule,index] of [['a{} b{}',0],['plain text',0],['',0],['a{}',9]])
          try{sheet.insertRule(rule,index);}catch(error){if(error instanceof DOMException)refused++;}
        if(refused!==4 || sheet.cssRules.length!==1 || document.createElement('style').sheet!==null)throw new Error('refused '+refused);",
    );
    assert!(text.contains("secret"), "{text}");
}

#[test]
fn compare_document_position_orders_nodes_like_a_browser() {
    let text = run(&format!(
        r#"
        document.getElementById('result').insertAdjacentHTML('afterend','<div id=a><p id=b><span id=c></span></p><p id=d></p></div><div id=e></div>');
        const $=id=>document.getElementById(id);
        const [P,F,C,CB,D]=[2,4,8,16,1];
        check(Node.DOCUMENT_POSITION_PRECEDING,P);check(Node.DOCUMENT_POSITION_FOLLOWING,F);
        check(Node.DOCUMENT_POSITION_CONTAINS,C);check(Node.DOCUMENT_POSITION_CONTAINED_BY,CB);
        check(Node.DOCUMENT_POSITION_DISCONNECTED,D);
        check($('a').compareDocumentPosition($('a')),0);
        check($('a').compareDocumentPosition($('c')),F|CB);
        check($('c').compareDocumentPosition($('a')),P|C);
        check($('b').compareDocumentPosition($('d')),F);
        check($('d').compareDocumentPosition($('b')),P);
        check($('c').compareDocumentPosition($('d')),F);
        check($('d').compareDocumentPosition($('c')),P);
        check($('a').compareDocumentPosition($('e')),F);
        check($('e').compareDocumentPosition($('c')),P);
        const loose=document.createElement('div'),other=document.createElement('div');
        const one=loose.compareDocumentPosition(other),two=other.compareDocumentPosition(loose);
        check((one&D)!==0&&(one&32)!==0,true);
        check((one&(P|F))!==0&&(one&(P|F))!==(two&(P|F)),true);
        check(loose.compareDocumentPosition(other),one);
        check(document.compareDocumentPosition($('c')),F|CB);
        const list=[$('e'),$('c'),$('d'),$('a')].sort((x,y)=>x.compareDocumentPosition(y)&F?-1:1).map(n=>n.id);
        check(list.join(),'a,c,d,e');
        fails('TypeError',()=>$('a').compareDocumentPosition({{}}));
        fails('TypeError',()=>$('a').compareDocumentPosition(null));
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn file_inputs_expose_an_empty_file_list() {
    let text = run(&format!(
        r#"
        document.getElementById('result').insertAdjacentHTML('afterend','<input id=f type=file><input id=t type=text>');
        const f=document.getElementById('f'),t=document.getElementById('t');
        check(typeof FileList,'function');
        check(f.files instanceof FileList,true);
        check(f.files.length,0);check(f.files.item(0),null);check([...f.files].length,0);
        check(f.files,f.files);
        check(Object.prototype.toString.call(f.files),'[object FileList]');
        check(t.files,null);
        fails('TypeError',()=>new FileList());
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn element_animate_finishes_at_once_and_reports_it() {
    let text = run(&format!(
        r#"
        document.getElementById('result').insertAdjacentHTML('afterend','<div id=x></div>');
        const x=document.getElementById('x');
        check(typeof Animation,'function');check(typeof KeyframeEffect,'function');
        const seen=[];
        const animation=x.animate([{{opacity:0}},{{opacity:1}}],{{duration:300,easing:'ease-out'}});
        check(animation instanceof Animation,true);
        check(animation.effect instanceof KeyframeEffect,true);
        check(animation.effect.target,x);
        const spare=x.animate([],10);spare.cancel();spare.effect=null;check(spare.effect,null);
        try{{spare.effect={{}};check('accepted','refused');}}catch(error){{check(error.name,'TypeError');}}
        check(animation.effect.getKeyframes().length,2);
        check(animation.effect.getTiming().duration,300);
        check(animation.effect.getTiming().easing,'ease-out');
        check(animation.playState,'finished');
        animation.addEventListener('finish',()=>seen.push('event'));
        animation.onfinish=()=>seen.push('handler');
        animation.finished.then(a=>{{seen.push(a===animation?'promise':'wrong');}});
        // Property-indexed keyframes and a bare duration.
        check(x.animate({{opacity:[0,1],color:'red'}},120).effect.getKeyframes().length,2);
        check(x.animate(null).effect.getKeyframes().length,0);
        check(x.getAnimations().length,0);check(document.getAnimations().length,0);
        fails('TypeError',()=>x.animate(5));
        fails('TypeError',()=>x.animate([],-1));
        fails('TypeError',()=>Animation.prototype.play.call({{}}));
        let cancelled=0;
        const second=x.animate([],10);second.oncancel=()=>cancelled++;second.cancel();
        check(second.playState,'idle');check(cancelled,1);
        setTimeout(()=>{{
          check(seen.includes('promise'),true);check(seen.includes('handler'),true);
          {DONE}
        }},0);"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn element_from_point_finds_nothing_because_the_worker_has_no_pixels() {
    let source = br#"<div id='host'></div><p id='result'>pending</p><script>
      const check=(actual,expected)=>{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
      check(document.elementFromPoint(10,10),null);
      check(document.elementsFromPoint(10,10).length,0);
      const root=document.getElementById('host').attachShadow({mode:'open'});
      check(root.elementFromPoint(1,2),null);check(root.elementsFromPoint(1,2).length,0);
      let missing='';try{document.elementFromPoint(1);}catch(error){missing=error.name;}
      check(missing,'TypeError');
      let illegal='';try{Document.prototype.elementFromPoint.call({},1,2);}catch(error){illegal=error.name;}
      check(illegal,'TypeError');
      document.getElementById('result').textContent='Point lookup verified';
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Point lookup verified"));
}

#[test]
fn navigator_reports_the_capabilities_the_worker_really_has() {
    let source = br#"<p id='result'>pending</p><script>
      const check=(actual,expected)=>{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
      check(navigator.javaEnabled(),false);
      check(navigator.cookieEnabled,true);
      check(navigator.onLine,true);
      check(navigator.webdriver,false);
      check(navigator.maxTouchPoints,0);
      check(navigator.hardwareConcurrency,1);
      check(navigator.doNotTrack,null);
      check(navigator.pdfViewerEnabled,false);
      check(navigator.plugins.length,0);check(navigator.mimeTypes.length,0);
      check(navigator.plugins.item(0),null);check(navigator.plugins.namedItem('x'),null);
      let illegal='';try{Object.getOwnPropertyDescriptor(Navigator.prototype,'onLine').get.call({});}catch(error){illegal=error.name;}
      check(illegal,'TypeError');
      document.getElementById('result').textContent='Navigator capabilities verified';
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Navigator capabilities verified"));
}

#[test]
fn elements_with_names_the_snapshot_cannot_carry_stay_detached() {
    let source = br#"<div id='host'><p id='keep'>keep</p></div><p id='result'>pending</p><script>
      const check=(actual,expected)=>{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
      // Feature tests create and inspect such elements, as classList polyfills do with "_".
      const odd=document.createElement('_');
      check(odd.localName,'_');check('classList' in odd,true);
      odd.setAttribute('a','b');check(odd.getAttribute('a'),'b');
      check(document.createElementNS('urn:x','x:y').prefix,'x');
      const host=document.getElementById('host'),keep=document.getElementById('keep');
      const refused=action=>{let name='';try{action();}catch(error){name=error.name+': '+error.message+' '+action;}if(!name.startsWith('NotSupportedError'))throw new Error('got '+name+' for '+action);};
      refused(()=>host.appendChild(document.createElement('_')));
      refused(()=>host.insertBefore(document.createElement('_'),keep));
      refused(()=>host.append(document.createElement('_')));
      refused(()=>host.prepend(document.createElement('_')));
      refused(()=>keep.before(document.createElement('_')));
      refused(()=>keep.after(document.createElement('_')));
      refused(()=>keep.replaceWith(document.createElement('_')));
      refused(()=>host.replaceChild(document.createElement('_'),keep));
      refused(()=>host.replaceChildren(document.createElement('_')));
      refused(()=>host.insertAdjacentElement('beforeend',document.createElement('_')));
      refused(()=>document.body.appendChild(document.createElementNS('urn:x','x:_y')));
      check(host.children.length,1);check(host.firstElementChild,keep);
      // Detached trees may nest them, and a clone stays usable.
      const outer=document.createElement('_'),inner=document.createElement('_');
      outer.appendChild(inner);inner.appendChild(document.createElement('span'));
      check(outer.cloneNode(true).firstChild.firstChild.localName,'span');
      check(odd.isConnected,false);
      document.getElementById('result').textContent='Detached names verified';
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Detached names verified"));
}

#[test]
fn child_node_and_adjacent_insertion_methods_follow_the_dom_standard() {
    let source = br#"<ul id='list'><li id='a'>a</li><li id='b'>b</li><li id='c'>c</li></ul><p id='result'>pending</p><script>
      const check=(actual,expected)=>{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
      const list=document.getElementById('list'),a=document.getElementById('a'),b=document.getElementById('b'),c=document.getElementById('c');
      const order=()=>Array.from(list.childNodes).map(n=>n.nodeType===3?'"'+n.data+'"':n.id||n.localName).join(' ');
      const li=id=>{const e=document.createElement('li');e.id=id;return e;};
      b.before(li('x'),'t');check(order(),'a x "t" b c');
      b.after('u',li('y'));check(order(),'a x "t" b "u" y c');
      // The nodes being inserted are skipped when looking for the reference sibling.
      a.after(b,a);check(order(),'b a x "t" "u" y c');
      c.replaceWith(li('z'),'end');check(order(),'b a x "t" "u" y z "end"');
      a.replaceWith();check(order(),'b x "t" "u" y z "end"');
      document.getElementById('x').replaceWith(document.getElementById('y'));check(order(),'b y "t" "u" z "end"');
      // A node without a parent ignores all three.
      const lone=document.createElement('li');lone.before('x');lone.after('x');lone.replaceWith('x');check(lone.parentNode,null);
      // insertAdjacentElement and insertAdjacentText.
      const box=document.createElement('div');list.after(box);
      const p1=document.createElement('i');p1.id='p1';check(box.insertAdjacentElement('afterbegin',p1),p1);
      const p2=document.createElement('i');p2.id='p2';check(box.insertAdjacentElement('BeforeEnd',p2),p2);
      const p3=document.createElement('i');p3.id='p3';box.insertAdjacentElement('beforebegin',p3);
      const p4=document.createElement('i');p4.id='p4';box.insertAdjacentElement('afterend',p4);
      box.insertAdjacentText('beforeend','tail');box.insertAdjacentText('afterbegin','head');
      check(Array.from(box.childNodes).map(n=>n.nodeType===3?n.data:n.id).join(),'head,p1,p2,tail');
      check(box.previousSibling.id,'p3');check(box.nextSibling.id,'p4');
      const orphan=document.createElement('div');
      check(orphan.insertAdjacentElement('beforebegin',document.createElement('i')),null);
      check(orphan.insertAdjacentElement('afterend',document.createElement('i')),null);
      orphan.insertAdjacentText('afterend','ignored');
      const bad=action=>{let name='';try{action();}catch(error){name=error.name;}return name;};
      check(bad(()=>box.insertAdjacentElement('inside',p1)),'SyntaxError');
      check(bad(()=>box.insertAdjacentText('middle','x')),'SyntaxError');
      check(bad(()=>box.insertAdjacentElement('beforeend',{})),'TypeError');
      check(bad(()=>box.insertAdjacentElement('beforeend')),'TypeError');
      check(bad(()=>box.insertAdjacentText('beforeend')),'TypeError');
      document.getElementById('result').textContent='Child node methods verified';
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Child node methods verified"));
}

#[test]
fn document_and_window_expose_the_properties_trackers_read() {
    let source = br#"<!DOCTYPE html><html><body><p id='result'>pending</p><script>
      const check=(actual,expected)=>{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
      check(document.referrer,'');
      check(document.domain,'metis.invalid');
      check(document.compatMode,'CSS1Compat');
      check(/^\d\d\/\d\d\/\d{4} \d\d:\d\d:\d\d$/.test(document.lastModified),true);
      check(document.dir,'');document.dir='rtl';check(document.documentElement.getAttribute('dir'),'rtl');check(document.dir,'rtl');
      check(devicePixelRatio,1);
      check(name,'');window.name='frame';check(name,'frame');check(window.name,'frame');
      const fonts=document.fonts;
      check(fonts===document.fonts,true);check(fonts.status,'loaded');check(fonts.check('12px serif'),true);check(fonts.size,0);
      check(fonts instanceof EventTarget,true);
      let calls=0;fonts.addEventListener('loadingdone',()=>calls++);
      check(Array.from(fonts).length,0);
      let illegal='';try{new FontFaceSet();}catch(error){illegal=error.name;}check(illegal,'TypeError');
      fonts.ready.then(value=>{check(value,fonts);document.getElementById('result').textContent='Document properties verified';}).catch(error=>{document.getElementById('result').textContent='failed '+error.message;});
      fonts.load('12px serif').then(list=>{if(list.length!==0)document.getElementById('result').textContent='bad load';});
      </script></body></html>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = crate::engine::render(&html, 100).unwrap().text();
    assert!(text.contains("Document properties verified"), "{text}");
}

#[test]
fn option_lists_and_form_controls_follow_the_current_dom() {
    let text = run(&format!(
        r#"
        const form=document.createElement('form');form.id='test';document.body.append(form);
        const select=document.createElement('select');select.name='language';form.append(select);
        const controls=form.elements, options=select.options, selected=select.selectedOptions;
        check(controls instanceof HTMLFormControlsCollection,true);
        check(options instanceof HTMLOptionsCollection,true);
        check(options instanceof HTMLCollection,true);
        check(controls.language,select);check(select.form,form);check(controls.item(1),null);
        const vi=new Option('Tiếng Việt','vi'),en=document.createElement('option');
        const defaultOnly=new Option('Default','',true);
        check(defaultOnly.defaultSelected,true);check(defaultOnly.selected,false);
        const currentOnly=new Option('Current','',false,true);
        check(currentOnly.defaultSelected,false);check(currentOnly.selected,true);
        en.text='English';en.id='english';en.value='en';
        select.add(vi);options.add(en,0);
        check(select.options,options);check(options.length,2);check(options[0],en);
        check(select.namedItem('english'),en);check(selected.item(0),en);check(select.value,'en');
        options.selectedIndex=1;check(vi.selected,true);check(selected[0],vi);check(vi.form,form);
        check(new FormData(form).get('language'),'vi');
        const group=document.createElement('optgroup');select.add(group);group.append(vi);
        select.add(new Option('Français','fr'),vi);check(vi.index,2);
        select.remove(0);check(select.selectedIndex,1);check(select.isConnected,true);
        options.remove(0);check([...options].length,1);check(select.value,'vi');
        const extra=document.createElement('input');extra.setAttribute('form','test');document.body.append(extra);
        check(controls[1],extra);extra.remove();check(form.length,1);
        select.selectedIndex=-1;check(selected.length,0);check(select.value,'');
        select.selectedIndex=0;
        fails('NotFoundError',()=>select.add(new Option(),new Option()));
        fails('TypeError',()=>select.add(document.createElement('div')));
        fails('IndexSizeError',()=>{{select.length=10001;}});
        check(select.length,1);check(typeof __metisFormControlsFactory,'undefined');
        {DONE}
    "#
    ));
    assert!(
        text.contains("Tiếng Việt") && text.contains("verified"),
        "{text}"
    );
}

#[test]
fn removing_select_without_an_index_removes_the_control_itself() {
    let text = run(&format!(
        r#"
        const s=document.createElement('select');document.body.append(s);
        s.options.length=2;check(s.length,2);
        s.remove(-1);check(s.length,2);s.length=1;check(s.options.length,1);
        s.remove();check(s.isConnected,false);check(s.length,1);
        {DONE}
    "#
    ));
    assert!(text.contains("verified"));
}

#[test]
fn svg_animated_strings_reflect_live_attributes_without_animation() {
    let text = run(r#"
      const svg=name=>document.createElementNS('http://www.w3.org/2000/svg',name);
      const root=svg('svg'),use=svg('use'),group=svg('g');
      root.appendChild(group);group.appendChild(use);document.body.appendChild(root);
      check(group.ownerSVGElement,root);check(root.ownerSVGElement,null);
      const value=group.className;
      check(value instanceof SVGAnimatedString,true);
      check(value,group.className);check(value.baseVal,'');
      group.classList.add('expanded');check(value.animVal,'expanded');
      value.baseVal='open';check(group.classList.contains('open'),true);
      check(root.querySelector('.open'),group);
      group.removeAttribute('class');check(value.animVal,'');
      use.setAttribute('xlink:href','#a');const href=use.href;
      check(href.baseVal,'#a');href.baseVal='#b';check(href.animVal,'#b');
      check(use.getAttribute('href'),'#b');
      check(document.body.className,'');
      check(document.body.dir,'');document.body.dir='RTL';check(document.body.dir,'rtl');
      document.body.dir='other';check(document.body.dir,'');check(document.body.getAttribute('dir'),'other');
      fails('TypeError',()=>new SVGAnimatedString());
      fails('TypeError',()=>Object.getOwnPropertyDescriptor(SVGAnimatedString.prototype,'baseVal').get.call({}));
      fails('TypeError',()=>{'use strict';value.animVal='write'});
      check(typeof __metisSVGFactory,'undefined');
      document.getElementById('result').textContent='verified';
    "#);
    assert!(text.contains("verified"));
}

#[test]
fn intl_display_names_supply_labels_for_server_rendered_locale_switchers() {
    let text = run(r#"
      const languages=new Intl.DisplayNames(['en-US'],{type:'language'});
      check(languages.of('en'), 'English');
      check(languages.of('vi'), 'Vietnamese');
      check(languages.of('en-gb'), 'British English');
      check(new Intl.DisplayNames('en',{type:'language',languageDisplay:'standard'}).of('en-US'),'English (United States)');
      check(new Intl.DisplayNames('vi-VN',{type:'language'}).of('en'),'Tiếng Anh');
      const region=new Intl.DisplayNames('vi',{type:'region',fallback:'none'});
      check(region.of('vn'),'Việt Nam');check(region.of('QQ'),undefined);
      check(region.resolvedOptions().locale,'vi');
      check(new Intl.DisplayNames('en',{type:'region'}).of('qq'),'QQ');
      check(new Intl.DisplayNames('en',{type:'script'}).of('latn'),'Latin');
      check(new Intl.DisplayNames('en',{type:'currency'}).of('vnd'),'Vietnamese Dong');
      check(new Intl.DisplayNames('vi',{type:'dateTimeField'}).of('year'),'năm');
      check(new Intl.DisplayNames('en',{type:'calendar'}).of('gregory'),'Gregorian Calendar');
      check(Intl.DisplayNames.supportedLocalesOf(['vi','en-GB','ja']).join(','),'vi,en-GB');
      check(Object.prototype.toString.call(region),'[object Intl.DisplayNames]');
      const locale=tag=>new Intl.Locale(tag),direction=tag=>locale(tag).getTextInfo().direction;
      check(String(locale('en').maximize()),'en-Latn-US');check(String(locale('zh-TW').maximize()),'zh-Hant-TW');
      check(String(locale('zh-Hant-TW').minimize()),'zh-TW');check(String(locale('vi-Latn-VN').minimize()),'vi');
      check(String(locale('qq').maximize()),'qq');check(String(locale('en-GB').maximize()),'en-Latn-GB');
      check([direction('ar'),direction('he-IL'),direction('vi'),direction('qq'),locale('fa').textInfo.direction].join(),'rtl,rtl,ltr,ltr,rtl');
      fails('TypeError',()=>new Intl.DisplayNames('en'));
      fails('TypeError',()=>Intl.DisplayNames.prototype.of.call({},'us'));
      fails('RangeError',()=>new Intl.DisplayNames('en',{type:'bad'}));
      fails('RangeError',()=>region.of('US-test'));
      fails('RangeError',()=>languages.of('en-xx-123'));
      document.getElementById('result').textContent=languages.of('en');
    "#);
    assert!(text.contains("English"));
}

#[test]
fn composed_signals_use_internal_abort_steps_and_document_time() {
    let text = run(r#"
      const a=new AbortController(),b=new AbortController(),why={cause:'cancel'};
      const both=AbortSignal.any([a.signal,a.signal,b.signal]);
      let events=0;
      both.onabort=e=>{check(e.isTrusted,true);events++};
      a.signal.dispatchEvent(new Event('abort'));
      check(both.aborted,false);
      b.abort(why);a.abort();
      check(events,1);check(both.reason,why);
      check(AbortSignal.any([b.signal,a.signal]).reason,why);
      check(AbortSignal.any([]).aborted,false);
      fails('TypeError',()=>AbortSignal.any([a.signal,{}]));
      fails('RangeError',()=>AbortSignal.any(Array(129).fill(b.signal)));
      for(const bad of [NaN,-1,Infinity,4294967296])fails('TypeError',()=>AbortSignal.timeout(bad));
      const timed=AbortSignal.timeout(150);
      const joined=AbortSignal.any([timed,new AbortController().signal]);
      check(timed.aborted,false);
      setTimeout(()=>check(joined.aborted,false),90);
      joined.onabort=()=>{
        check(joined.reason,timed.reason);check(timed.reason.name,'TimeoutError');
        document.getElementById('result').textContent='verified';
      };
    "#);
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn fetch_body_readers_lock_cancel_and_consume_independent_clones() {
    let text = run(r#"
      (async()=>{
        const rejects=promise=>promise.then(()=>false,e=>e instanceof TypeError);
        check(new Response().body,null);
        check(new Request('/').body,null);
        const req=new Request('/save',{method:'POST',body:'aé'});
        const copy=req.clone(), stream=req.body;
        check(req.body,stream);
        const first=stream.getReader();
        check(stream.locked,true);check(req.bodyUsed,false);
        fails('TypeError',()=>req.clone());
        fails('TypeError',()=>new Request(req));
        fails('TypeError',()=>stream.getReader());
        check(await rejects(req.text()),true);
        check(await rejects(stream.cancel()),true);
        first.releaseLock();
        check(await rejects(first.closed),true);
        check(await rejects(first.read()),true);
        check(stream.locked,false);
        const second=stream.getReader();
        check((await second.read()).value.join(','),'97,195,169');
        await second.closed;
        second.releaseLock();
        check(req.bodyUsed,true);
        check((await stream.getReader().read()).done,true);
        let count=0;
        for await(const chunk of copy.body){count++;check(chunk.join(','),'97,195,169');}
        check(count,1);check(copy.body.locked,false);
        const response=new Response('abc'), other=response.clone();
        const reader=response.body.getReader();
        fails('TypeError',()=>response.clone());
        await reader.cancel();await reader.closed;
        check((await reader.read()).done,true);
        reader.releaseLock();
        check(await rejects(response.text()),true);
        await other.body.cancel();check(other.bodyUsed,true);
        document.getElementById('result').textContent='verified';
      })();
    "#);
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn url_parse_and_fetch_helpers_keep_live_queries_and_body_ownership() {
    let text = run(r#"
      const url=URL.parse('../api?first=1','https://example.org/app/main');
      check(url instanceof URL,true);
      check(URL.parse('broken'),null);check(URL.parse('//a','bad'),null);
      fails('TypeError',()=>URL.parse());
      url.searchParams.set('text','a + b');
      check(url.href,'https://example.org/api?first=1&text=a+%2B+b');
      const request=new Request(url,{method:'POST',body:url.searchParams});
      url.searchParams.set('text','later');
      check(request.headers.get('Content-Type'),'application/x-www-form-urlencoded;charset=UTF-8');
      fails('TypeError',()=>new Request(url,{body:url.searchParams}));
      fails('TypeError',()=>Response.json(undefined));
      fails('TypeError',()=>Response.json(true,{status:204}));
      const response=Response.json({ok:true},{status:201});
      check(response.status,201);check(response.headers.get('content-type'),'application/json');
      check(Response.json(false,{headers:{'Content-Type':'x/json'}}).headers.get('content-type'),'x/json');
      (async()=>{
        const blob=await request.clone().blob();
        check(blob.type,'application/x-www-form-urlencoded;charset=utf-8');
        check(await blob.text(),'first=1&text=a+%2B+b');
        check(new TextDecoder().decode(await request.bytes()),'first=1&text=a+%2B+b');
        check((await response.clone().json()).ok,true);
        check((await response.blob()).type,'application/json');
        check(await response.bytes().then(()=>false,e=>e instanceof TypeError),true);
        document.getElementById('result').textContent='verified';
      })();
    "#);
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn elements_with_an_id_are_window_properties_until_something_hides_them() {
    let text = run(&format!(
        r#"
        document.body.insertAdjacentHTML('beforeend','<p id=menu>a</p><form name=search></form><i id=setTimeout></i><i id=addEventListener></i><i id="two words"></i>');
        check(menu===document.getElementById('menu') && window.menu===menu && 'menu' in window,true);
        check(window.search===document.forms[0],true);
        check(typeof setTimeout,'function');check(typeof addEventListener,'function');
        check(typeof window['two words'],'undefined');
        check(Object.keys(window).includes('menu') || Object.hasOwn(window,'menu'),false);
        menu.id='other';check(window.menu,undefined);check(other.textContent,'a');
        other='mine';check(other,'mine');check(document.getElementById('other').textContent,'a');
        window.search=5;check(search,5);
        fails('ReferenceError',()=>never_defined);
        {{const result='shadow';check(result,'shadow');}}
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn performance_marks_measures_and_observers_share_the_document_clock() {
    let text = run(&format!(
        r#"
        const seen=[];
        check(PerformanceObserver.supportedEntryTypes.join(),'mark,measure,navigation');
        performance.mark('early',{{startTime:5,detail:{{a:1}}}});
        const late=new PerformanceObserver((list,self)=>{{seen.push('late '+list.getEntriesByType('mark').map(e=>e.name));self.disconnect();}});
        late.observe({{type:'mark',buffered:true}});
        const observer=new PerformanceObserver(list=>{{for(const e of list.getEntries())seen.push(e.entryType+' '+e.name);}});
        observer.observe({{entryTypes:['measure','longtask']}});
        fails('InvalidModificationError',()=>observer.observe({{type:'mark'}}));
        fails('TypeError',()=>observer.observe({{}}));
        new PerformanceObserver(()=>{{}}).observe({{type:'largest-contentful-paint',buffered:true}});
        performance.mark('later',{{startTime:9}});
        const span=performance.measure('span','early','later');
        check([span.startTime,span.duration,span instanceof PerformanceMeasure].join(),'5,4,true');
        check(performance.measure('sized',{{start:2,duration:3}}).duration,3);
        fails('SyntaxError',()=>performance.measure('x','missing'));
        check(performance.getEntriesByName('early')[0].detail.a,1);
        check(seen.length,0);
        performance.clearMarks('early');check(performance.getEntriesByType('mark').length,1);
        for(let i=0;i<1500;i++)performance.mark('m');
        check(performance.getEntries().length,1000);
        setTimeout(()=>{{
          const marks=seen[0].slice(5).split(',');
          check(seen[0].startsWith('late ') && marks.includes('early') && marks.includes('later'),true);
          check(seen.slice(1).join(),'measure sized,measure span');{DONE}}},50);"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn the_selection_follows_ranges_direction_and_removals() {
    let text = run(&format!(
        r#"
        const box=document.createElement('div');box.innerHTML='<b>one</b><i>two</i><u>three</u>';document.body.append(box);
        const s=getSelection(),texts=[...box.children].map(node=>node.firstChild);let changes=0;
        document.addEventListener('selectionchange',()=>changes++);
        check(s===document.getSelection() && s.rangeCount===0 && s.type==='None' && s.anchorNode===null,true);
        fails('IndexSizeError',()=>s.getRangeAt(0));fails('InvalidStateError',()=>s.extend(box,0));
        s.setBaseAndExtent(texts[2],2,texts[0],1);
        check([s.toString(),s.direction,s.anchorNode===texts[2],s.focusOffset,s.type].join(),'netwoth,backward,true,1,Range');
        s.extend(texts[2],5);check([s.toString(),s.direction].join(),'ree,forward');
        s.selectAllChildren(box);check(s.containsNode(box.children[1]) && !s.containsNode(box) && s.containsNode(box,true),true);
        box.children[0].remove();check(s.toString(),'twothree');
        s.collapseToEnd();check([s.isCollapsed,s.type,s.focusNode===box].join(),'true,Caret,true');
        const range=document.createRange();range.selectNodeContents(box);
        s.addRange(range);check(s.isCollapsed,true);
        s.removeAllRanges();s.addRange(range);check(s.getRangeAt(0)===range,true);
        const loose=document.createElement('p');s.collapse(loose);check(s.getRangeAt(0)===range,true);
        fails('IndexSizeError',()=>s.collapse(texts[1],99));
        fails('TypeError',()=>new Selection());
        setTimeout(()=>{{check(changes,1);{DONE}}},1);"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn pointer_events_carry_their_own_and_mouse_fields() {
    let text = run(&format!(
        r#"
        const e=new PointerEvent('pointerdown',{{pointerId:7,pointerType:'mouse',isPrimary:true,clientX:3,button:0,bubbles:true}});
        check([e.pointerId,e.pointerType,e.isPrimary,e.clientX,e.width,e.pressure,e instanceof MouseEvent].join(),'7,mouse,true,3,1,0,true');
        fails('TypeError',()=>new PointerEvent('x',{{pressure:NaN}}));
        fails('TypeError',()=>PointerEvent.prototype.pointerId);
        {DONE}"#
    ));
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn dialogs_open_close_and_return_the_chosen_button() {
    let html = br#"<button id=opener>open</button><p id=result></p><dialog id=d><p>DIALOG BODY</p>
        <form method=dialog><input id=first name=a><button id=yes value=yes>Yes</button></form></dialog><script>
        const d=document.getElementById('d'),log=[];
        d.onclose=()=>{log.push('close '+d.returnValue+' '+document.activeElement.id);document.getElementById('result').textContent=log.join('|');};
        d.oncancel=event=>{log.push('cancel');event.preventDefault();};
        document.getElementById('opener').onclick=()=>{
          d.showModal();log.push(document.activeElement.id);
          try{d.show();}catch(e){log.push(e.name);}
          d.requestClose('no');log.push(String(d.open));
        };
        try{document.createElement('dialog').showModal();}catch(e){log.push(e.name);}
        </script>"#;
    let mut session = Session::new(html, &Default::default()).unwrap();
    let show = |session: &mut Session| {
        let page = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
        (page.text(), page.forms.clone())
    };
    assert!(!show(&mut session).0.contains("DIALOG BODY"));
    let id = |session: &mut Session, name: &str| {
        let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
        let document = scraper::Html::parse_document(&html);
        document
            .select(&scraper::Selector::parse(&format!("#{name}")).unwrap())
            .next()
            .and_then(|node| node.value().attr("data-metis-node-id")?.parse().ok())
            .unwrap()
    };
    let opener = id(&mut session, "opener");
    session.event(opener, "click", None).unwrap();
    let (text, forms) = show(&mut session);
    assert!(text.contains("DIALOG BODY"), "{text}");
    assert_eq!(forms[0].method, "DIALOG");
    assert!(forms[0].supported);
    let button = forms[0].buttons().next().unwrap().node_id.unwrap();
    // Reported as handled, so the broker sends nothing.
    assert!(session
        .event(
            forms[0].node_id.unwrap(),
            "submit",
            Some(&button.to_string())
        )
        .unwrap());
    session.tick(10).unwrap();
    let (text, _) = show(&mut session);
    assert!(!text.contains("DIALOG BODY"), "{text}");
    assert!(
        text.contains("InvalidStateError|first|InvalidStateError|cancel|true|close yes"),
        "{text}"
    );
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn page_prompts_are_dismissed_and_shown_as_notices() {
    let mut session = Session::new(
        b"<p id=r></p><script>document.getElementById('r').textContent=[alert('hi'),confirm('Delete\\u0007 it?'),prompt('Name','x')].map(String).join();</script>",
        &Default::default(),
    )
    .unwrap();
    session.tick(10).unwrap();
    let text = crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .text();
    assert!(text.contains("undefined,false,null"), "{text}");
    assert_eq!(
        session.warnings,
        [
            "Page alert: hi",
            "Page asked, answered No: Delete  it?",
            "Page asked for text, none given: Name"
        ]
    );
}

#[test]
fn document_cookie_shows_writes_at_once_and_reports_them() {
    let storage = crate::protocol::StoredData {
        cookies: "csrf=t; pair=a=b".into(),
        ..Default::default()
    };
    let mut session = Session::new_document_with_sources(
        br#"<p id=r></p><script>
        const seen=[document.cookie];
        const write=text=>{document.cookie=text;seen.push(document.cookie);};
        write('theme=dark; path=/');write('csrf=u');write('pair=; expires=Thu, 01-Jan-1970 00:00:01 GMT');
        write('hid=1; HttpOnly');write('deep=1; path=/elsewhere');write('other=1; domain=example.org');
        write('nameless');write('bad=1\u0000');write('big='+'x'.repeat(5000));
        const inert=new DOMParser().parseFromString('<p>','text/html');inert.cookie='q=1';seen.push('['+inert.cookie+']');
        document.getElementById('r').textContent=seen.join('|');</script>"#,
        DocumentSources {
            scripts: &Default::default(),
            styles: crate::css_import::Sources {
                raw: &Default::default(),
                expanded: &Default::default(),
            },
            storage: &storage,
        },
        "https://example.com/app/page",
        &[],
        &crate::limits::Limits::default(),
        400,
        None,
    )
    .unwrap();
    let show = |session: &mut Session| {
        crate::engine::render(&session.snapshot().unwrap(), 400)
            .unwrap()
            .text()
    };
    let text = show(&mut session);
    assert!(
        text.contains("csrf=t; pair=a=b|csrf=t; pair=a=b; theme=dark|csrf=u; pair=a=b; theme=dark|csrf=u; theme=dark|"),
        "{text}"
    );
    assert!(text.trim_end().ends_with("csrf=u; theme=dark|[]"), "{text}");
    let writes = session.take_storage().unwrap().cookies;
    assert_eq!(
        writes,
        [
            "theme=dark; path=/",
            "csrf=u",
            "pair=; expires=Thu, 01-Jan-1970 00:00:01 GMT",
            "deep=1; path=/elsewhere"
        ]
    );
    assert!(session.take_storage().unwrap().is_empty());
    session.set_cookies("fresh=1").unwrap();
    session
        .context
        .with(|ctx| ctx.eval::<(), _>("document.body.textContent='now '+document.cookie"))
        .unwrap();
    assert!(show(&mut session).contains("now fresh=1"));
}

#[test]
fn script_form_submission_becomes_a_checked_navigation() {
    let run = |script: &str| {
        let html = format!(
            "<form id=f action='https://login.example/sso' method=post><input name=a value='x'><input name=b type=hidden value='1&2'>\
             <input type=checkbox name=c><button id=go name=how value=fast>Go</button></form>\
             <form id=plain><input name=q value=term></form><script>const f=document.getElementById('f'),go=document.getElementById('go');{script}</script>"
        );
        let session = Session::new(html.as_bytes(), &Default::default()).unwrap();
        (
            session.take_navigation().unwrap(),
            session.warnings.join("|"),
        )
    };
    let pairs = |navigation: &Option<crate::protocol::NavigationRequest>| {
        let form = navigation.as_ref().unwrap().form.clone().unwrap();
        let fields: Vec<String> = form
            .fields
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        format!("{} {}", form.method, fields.join(","))
    };
    // submit() neither asks the page nor names a button.
    let (sent, warnings) = run("f.onsubmit=()=>{throw new Error('unexpected')};f.submit();");
    assert_eq!(warnings, "");
    assert_eq!(sent.as_ref().unwrap().target, "https://login.example/sso");
    assert_eq!(pairs(&sent), "POST a=x,b=1&2");
    let (sent, _) = run("f.onsubmit=e=>{f.elements.a.value=e.submitter.id};go.click();");
    assert_eq!(pairs(&sent), "POST a=go,b=1&2,how=fast");
    let (sent, _) = run("f.onsubmit=e=>e.preventDefault();f.requestSubmit(go);");
    assert!(sent.is_none());
    // An empty action is this document, and lone surrogates or newlines stay valid text.
    let (sent, _) = run(
        "const p=document.getElementById('plain');p.elements.q.value='a\\ud800\\nb';p.submit();",
    );
    assert_eq!(sent.as_ref().unwrap().target, "https://metis.invalid/");
    assert!(
        pairs(&sent).starts_with("GET q=a\u{fffd}"),
        "{}",
        pairs(&sent)
    );
    let (sent, warnings) = run("f.enctype='multipart/form-data';f.setAttribute('enctype','multipart/form-data');f.submit();");
    assert!(
        sent.is_none() && warnings.contains("Form not sent"),
        "{warnings}"
    );
    let (sent, warnings) = run("f.elements.a.value='\u{1ea1}'.repeat(30000);f.submit();");
    assert!(
        sent.is_none() && warnings.contains("too much data"),
        "{warnings}"
    );
    let (sent, warnings) = run("const i=document.createElement('iframe');i.name='box';i.srcdoc='x';document.body.append(i);f.target='box';f.submit();");
    assert!(sent.is_none() && warnings.contains("frame"), "{warnings}");
}

#[test]
fn subtle_crypto_matches_reference_values_and_stays_within_turns() {
    // Expected values come from Python's hashlib and hmac.
    let html = br#"<p id=r>pending</p><script>(async()=>{
      const hex=b=>Array.from(new Uint8Array(b),x=>x.toString(16).padStart(2,'0')).join(''),text=s=>new TextEncoder().encode(s);
      const same=(a,b)=>{if(a!==b)throw new Error(a+' is not '+b);};
      const fails=async(name,run)=>{try{await run();}catch(e){same(e.name,name);return;}throw new Error('missing '+name);};
      const m=text('abc'.repeat(100)),s=crypto.subtle;
      same(hex(await s.digest('SHA-1',m)),'c95466320eaae6d19ee314ae4f135b12d45ced9a');
      same(hex(await s.digest({name:'sha-256'},m)),'d9f5aeb06abebb3be3f38adec9a2e3b94228d52193be923eb4e24c9b56ee0930');
      same(hex(await s.digest('SHA-384',m)),'4d37383b588f455abcd2ef85ad6bb981dab43006b9de648cbc8d617bcff4da6e123e12e85174401152952d0c5dfa3136');
      same(hex(await s.digest('SHA-512',m)).slice(0,32),'01bb4dcc9a05e5e1dec199e763274f27');
      const h=await s.importKey('raw',text('k'.repeat(200)),{name:'HMAC',hash:'SHA-256'},false,['sign','verify']);
      const mac=await s.sign('HMAC',h,m);same(hex(mac),'14bd4ddb7f2e125bfb61f5fd390884297c67dedd2a63904c0aeaf990931c3b53');
      same(await s.verify('HMAC',h,mac,m),true);same(await s.verify('HMAC',h,mac,m.slice(1)),false);
      const p=await s.importKey('raw',text('password'),'PBKDF2',false,['deriveBits']);
      same(hex(await s.deriveBits({name:'PBKDF2',salt:text('salt'),iterations:1000,hash:'SHA-256'},p,320)),'632c2812e46d4604102ba7618e9d6d7d2f8128f6266b4a03264d2a0460b7dcb388b3b1131f741bcb');
      await fails('OperationError',()=>s.deriveBits({name:'PBKDF2',salt:text('salt'),iterations:1e6,hash:'SHA-256'},p,256));
      const k=await s.generateKey({name:'AES-GCM',length:256},false,['encrypt','decrypt']),iv=crypto.getRandomValues(new Uint8Array(12));
      const box=new Uint8Array(await s.encrypt({name:'AES-GCM',iv},k,m));same(hex(await s.decrypt({name:'AES-GCM',iv},k,box)),hex(m));
      box[3]^=1;await fails('OperationError',()=>s.decrypt({name:'AES-GCM',iv},k,box));
      await fails('InvalidAccessError',()=>s.exportKey('raw',k));
      await fails('NotSupportedError',()=>s.generateKey({name:'ECDSA',namedCurve:'P-256'},true,['sign']));
      await fails('OperationError',()=>s.digest('SHA-1',new Uint8Array(1048577)));
      // Several times the work one script deadline allows.
      same((await s.digest('SHA-512',new Uint8Array(262144))).byteLength,64);
      document.getElementById('r').textContent='verified';
    })().catch(e=>{document.getElementById('r').textContent=String(e);})</script>"#;
    let show = |session: &Session| {
        crate::engine::render(&session.snapshot().unwrap(), 200)
            .unwrap()
            .text()
    };
    let mut session = Session::new(html, &Default::default()).unwrap();
    for turn in 1..2000 {
        session.tick(turn * 10).unwrap();
        if !show(&session).contains("pending") {
            break;
        }
    }
    assert!(
        show(&session).contains("verified"),
        "{} {:?}",
        show(&session),
        session.warnings
    );
    // Browsers offer it to secure pages only.
    let session = Session::new_policy(
        b"<p id=r></p><script>document.getElementById('r').textContent=[isSecureContext,typeof crypto.subtle,typeof CryptoKey,typeof crypto.randomUUID].join()</script>",
        &Default::default(),
        "http://example.com/",
        &[],
        &Default::default(),
    )
    .unwrap();
    assert!(show(&session).contains("false,undefined,undefined,function"));
}

#[test]
fn popovers_open_from_scripts_and_buttons_and_close_again() {
    let html = br#"<button id=opener popovertarget=menu>Menu</button><button id=other>Other</button><p id=result></p>
        <div id=menu popover><a href=/one>First entry</a><button id=inner>Inner</button></div>
        <div id=note popover=manual data-metis-popover>Manual note</div><script>
        const menu=document.getElementById('menu'),note=document.getElementById('note'),log=[];
        const write=()=>{document.getElementById('result').textContent=log.join('|');};
        for(const type of ['beforetoggle','toggle'])menu.addEventListener(type,e=>{log.push(type[0]+' '+e.newState+' '+menu.matches(':popover-open'));write();});
        try{document.getElementById('other').showPopover();}catch(e){log.push(e.name);}
        try{const loose=document.createElement('div');loose.popover='auto';loose.showPopover();}catch(e){log.push(e.name);}
        log.push([menu.popover,note.popover,document.body.popover,note.togglePopover(),note.togglePopover()].join());
        write();
        </script>"#;
    let mut session = Session::new(html, &Default::default()).unwrap();
    let show = |session: &mut Session| {
        let html = session.snapshot().unwrap();
        let parsed = crate::engine::ParsedDocument::parse_snapshot(&html, Default::default());
        crate::engine::render_parsed(
            &parsed.unwrap(),
            100,
            crate::css_import::Sources {
                raw: &Default::default(),
                expanded: &Default::default(),
            },
            "https://example.org/",
            &[],
        )
        .unwrap()
        .text()
    };
    let id = |session: &mut Session, name: &str| {
        let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
        scraper::Html::parse_document(&html)
            .select(&scraper::Selector::parse(&format!("#{name}")).unwrap())
            .next()
            .and_then(|node| node.value().attr("data-metis-node-id")?.parse().ok())
            .unwrap()
    };
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let text = show(&mut session);
    assert!(
        text.contains("NotSupportedError|InvalidStateError|auto,manual,,true,false"),
        "{text}"
    );
    // The page cannot claim that a panel is open.
    assert!(
        !text.contains("First entry") && !text.contains("Manual note"),
        "{text}"
    );
    let opener = id(&mut session, "opener");
    session.event(opener, "click", None).unwrap();
    session.tick(1).unwrap();
    let text = show(&mut session);
    assert!(text.contains("First entry"), "{text}");
    assert!(text.contains("b open false|t open true"), "{text}");
    // A click inside keeps it, one elsewhere closes it, and its button closes it as well.
    for (name, open) in [
        ("inner", true),
        ("other", false),
        ("opener", true),
        ("opener", false),
    ] {
        let target = id(&mut session, name);
        session.event(target, "click", None).unwrap();
        assert_eq!(show(&mut session).contains("First entry"), open, "{name}");
    }
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn members_stand_on_the_interfaces_that_the_standard_gives_them() {
    let source = br#"<p id=p>one<i>two</i></p><pre id=out>pending</pre><script>
      const check=(value,message)=>{if(!value)throw new Error(message);};
      const own=(Type,name)=>Object.getOwnPropertyDescriptor(Type.prototype,name);
      for(const name of ['previousElementSibling','nextElementSibling'])check(own(Element,name).get && own(CharacterData,name).get && !own(Node,name),name);
      for(const name of ['before','after','replaceWith','remove'])check(own(Element,name) && own(CharacterData,name) && own(DocumentType,name) && !(name in document),name);
      for(const name of ['append','prepend','replaceChildren'])check(own(Element,name) && own(Document,name) && own(DocumentFragment,name) && !(name in p.firstChild),name);
      check(own(HTMLElement,'style').get.call(p)===p.style && 'style' in document.createElementNS('http://www.w3.org/2000/svg','g'),'style');
      check(own(Element,'nextElementSibling').get.call(p)===out && p.firstChild.nextElementSibling===p.lastChild,'siblings');
      p.firstChild.remove();check(p.textContent==='two','remove');p.append('three');check(p.textContent==='twothree','append');
      check(window.event===undefined,'no event outside a dispatch');let inner;
      p.addEventListener('mousedown',e=>{check(window.event===e && e.which===3 && e.pageX===7 && e.offsetX===7 && e.movementY===0,'mouse '+e.which+' '+e.pageX);
        p.dispatchEvent(new Event('inner'));check(window.event===e,'outer event is back');});
      p.addEventListener('inner',e=>{inner=window.event===e;});
      p.dispatchEvent(new MouseEvent('mousedown',{button:2,clientX:7}));
      check(inner && window.event===undefined,'nested');
      check(new MouseEvent('mousemove').which===0 && new UIEvent('x').which===0 && new KeyboardEvent('keydown',{keyCode:13}).which===13,'which');
      window.event=5;check(window.event===5,'replaceable');
      out.textContent='members verified';
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert!(page.text().contains("members verified"), "{}", page.text());
}

#[test]
fn a_request_tells_about_its_upload_and_its_progress() {
    let source = br#"<pre id=out></pre><script>
      const seen=[],x=new XMLHttpRequest();
      const say=(who,e)=>seen.push(who+e.type+(e instanceof ProgressEvent?':'+e.loaded+'/'+e.total:''));
      for(const type of ['loadstart','progress','load','loadend','error'])x['on'+type]=e=>say('',e);
      for(const type of ['loadstart','progress','load','loadend','error'])x.upload['on'+type]=e=>say('up-',e);
      if(x.upload!==x.upload)throw new Error('one upload');
      x.addEventListener('loadend',()=>{seen.push(x.response instanceof Blob,x.response?.size+x.response?.type);
        try{x.responseXML;}catch(e){seen.push(e.name);}
        const y=new XMLHttpRequest();y.open('GET','/feed');y.onload=()=>{seen.push(y.responseXML.documentElement.tagName);out.textContent=seen.join(' ');};
        y.onerror=()=>{out.textContent=seen.join(' ')+' failed';};y.upload.onload=()=>seen.push('nothing went up');y.send();});
      x.open('POST','/up');x.responseType='blob';x.send('12345');
      </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    for step in 0..6 {
        session.tick(step * 100).unwrap();
        while let Some(request) = session.take_script_http().unwrap() {
            request.validate().unwrap();
            let mut result = crate::protocol::ScriptHttpResult {
                id: request.id,
                status: 200,
                url: request.target.clone(),
                ..Default::default()
            };
            if request.target.ends_with("/up") {
                assert!(request.binary);
                result.bytes_base64 = Some("AAEC".into());
                result
                    .headers
                    .insert("content-type".into(), "image/png".into());
            } else {
                result.text = "<feed><a/></feed>".into();
                result.headers.insert(
                    "content-type".into(),
                    "application/atom+xml; charset=utf-8".into(),
                );
            }
            session.complete_script_http(&result).unwrap();
        }
    }
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 400).unwrap();
    assert_eq!(
        page.text().trim(),
        "loadstart:0/0 up-loadstart:0/5 up-progress:5/5 up-load:5/5 up-loadend:5/5 progress:3/0 \
         load:3/0 loadend:3/0 true 3image/png InvalidStateError feed"
    );
}
