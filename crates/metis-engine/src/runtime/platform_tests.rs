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
        check(d('en-US',{{dateStyle:'medium',timeStyle:'short'}}),'Dec 5, 2026, 3:04 PM');
        check(d('vi',{{dateStyle:'medium',timeStyle:'short',timeZone:'Asia/Bangkok'}}),'22:04 5 thg 12, 2026');
        check(new Date(at).toLocaleDateString('en-US',{{month:'long',year:'numeric'}}),'December 2026');
        check(new Date(NaN).toLocaleString(),'Invalid Date');
        check(Intl.DateTimeFormat().resolvedOptions().timeZone,'UTC');
        // A zone whose daylight saving rules are not carried is refused, not approximated.
        fails('RangeError',()=>d('en',{{timeZone:'America/New_York'}}));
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
fn crypto_random_values_are_fresh_bounded_and_checked() {
    let text = run(&format!(
        r#"
        const one=crypto.getRandomValues(new Uint8Array(64)),two=crypto.getRandomValues(new Uint8Array(64));
        if(one.join()===two.join() || one.every(byte=>byte===0))throw new Error('not random');
        if(!/^[0-9a-f]{{8}}-[0-9a-f]{{4}}-4[0-9a-f]{{3}}-[89ab][0-9a-f]{{3}}-[0-9a-f]{{12}}$/.test(crypto.randomUUID()))throw new Error('uuid');
        fails('QuotaExceededError',()=>crypto.getRandomValues(new Uint8Array(65537)));
        fails('TypeMismatchError',()=>crypto.getRandomValues(new Float32Array(4)));
        fails('TypeError',()=>new Crypto());
        check(crypto.subtle,undefined);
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
