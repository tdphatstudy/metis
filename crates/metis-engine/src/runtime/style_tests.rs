use super::*;

fn verify(fixture: &str, script: &str) -> crate::engine::Page {
    let html = format!(
        "<!doctype html>{fixture}<p id='style-result'>pending</p><script>\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         {script}\
         document.getElementById('style-result').textContent='Style declaration behavior verified';\
         </script>"
    );
    let (html, warnings) = execute(html.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = crate::engine::render(&html, 100).unwrap();
    assert!(page.text().contains("Style declaration behavior verified"));
    page
}

#[test]
fn css_namespace_escapes_identifiers_and_queries_existing_parsers() {
    verify(
        "<div id='3:Điện.⚡' style='color: red'>Target</div>",
        r#"
        const element=document.querySelector('#'+CSS.escape('3:Điện.⚡'));
        check(element.textContent==='Target','escaped query');
        check(CSS.escape('-2a')==='-\\32 a' && CSS.escape('-')==='\\-','leading digit or dash');
        check(CSS.escape('\x00 \x7f')==='\ufffd\\ \\7f ','controls');
        check(CSS.supports('display','grid') && CSS.supports(' ( display: flex ) '),'layout');
        check(CSS.supports('--shade','navy') && CSS.supports('color: var(--shade)'),'custom property');
        check(CSS.supports('selector(div:first-child)') && !CSS.supports('selector([)'),'selector');
        for(const condition of ['color:', 'unknown:x', 'padding:-2px', 'display:grid;opacity:0',
                                 '(width: 10px', 'display: webgpu', 'color: red !important',
                                 'color:'+'a'.repeat(4097)])
          check(!CSS.supports(condition),condition.slice(0,32));
        check(!CSS.supports('display','grid; color:red') && element.style.color==='red','no mutation');
        for (const run of [()=>CSS.escape(),()=>CSS.supports(),()=>CSS.escape(Symbol()),
                           ()=>CSS.supports('display',Symbol())]) {
          let error; try {run()} catch(e){error=e}
          check(error instanceof TypeError,'invalid argument');
        }
        "#,
    );
}

#[test]
fn live_style_identity_attribute_updates_and_named_access_render() {
    let page = verify(
        "<div id='target' style='color:red'>Styled content</div>",
        r#"
        const target=document.getElementById('target'),style=target.style;
        check(style===target.style && style instanceof CSSStyleDeclaration,'stable live style');
        check(Object.prototype.toString.call(style)==='[object CSSStyleDeclaration]' && style.parentRule===null,'style identity');
        check(style.color==='red' && style.getPropertyValue('COLOR')==='red','property names');
        check(style.length===1 && style[0]==='color' && style.item(0)==='color' && style.item(999)==='','indexed properties');
        check(Object.keys(style).join(',')==='0' && Array.from(style).join(',')==='color','iteration');
        target.setAttribute('style','background-color: navy');
        check(style.color==='' && style.backgroundColor==='navy' && style.length===1,'external attribute update');
        target.removeAttribute('style');check(style.length===0 && style.cssText==='','external removal');
        style.color='lime';style.backgroundColor='navy';style.fontWeight='bold';
        check(style.getPropertyValue('background-color')==='navy' && style.fontWeight==='bold','camel properties');
        check(target.getAttribute('style').includes('background-color: navy;'),'attribute writes');
        style.setProperty('fictional-property','ignored');check(style.getPropertyValue('fictional-property')==='','unsupported CSS is not advertised');
        check(typeof style.fictionalProperty==='undefined','unsupported named property');
        let rejected=0;try{new CSSStyleDeclaration();}catch(e){if(e instanceof TypeError)rejected++;}
        try{CSSStyleDeclaration.prototype.getPropertyValue.call({},'color');}catch(e){if(e instanceof TypeError)rejected++;}
        check(rejected===2 && typeof __metisStyleFactory==='undefined','brand and private factory');
        "#,
    );
    assert!(page
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("lime") && run.style.bold));
    assert!(page
        .backgrounds
        .iter()
        .any(|paint| paint.color == "#000080"));
}

#[test]
fn token_values_comments_quotes_escapes_and_priorities_do_not_split_declarations() {
    verify(
        "<div id='target'>token fixture</div>",
        r#"
        const style=document.getElementById('target').style;
        style.cssText='--Payload: "semi; colon: !important"; --Blocks: fn({a:b;c:d}, [1;2]); --Letters:a/**/b; color:red !/**/ IMPORTANT; color:blue; width:nope; height:2ch;';
        check(style.getPropertyValue('--Payload')==='"semi; colon: !important"' && style.getPropertyPriority('--Payload')==='','quoted punctuation');
        check(style.getPropertyValue('--Blocks')==='fn({a:b;c:d}, [1;2])','nested delimiters');
        check(style.getPropertyValue('--Letters')==='a b','comment preserves token boundary');
        check(style.color==='red' && style.getPropertyPriority('color')==='important' && style.width==='' && style.height==='2ch','parse priority and invalid value');
        style.setProperty('color','blue !important');check(style.color==='red','value cannot inject priority');
        style.setProperty('color','blue','urgent');check(style.color==='red','invalid priority ignored');
        style.color='green';check(style.color==='green' && style.getPropertyPriority('color')==='','API replaces important declaration');
        style.setProperty('color','','invalid-priority');check(style.color==='','empty value removes before priority validation');
        style.setProperty('--Raw','"a;b:!important"');check(style.getPropertyValue('--Raw')==='"a;b:!important"','API value punctuation');
        style.cssText=String.raw`co\6c or:red; --\54 one: token`;
        check(style.color==='red' && style.getPropertyValue('--Tone')==='token','CSS escaped declaration names');
        check(style.getPropertyValue(String.raw`co\lor`)==='','API property name is literal');
        style.cssText='color:blue/*unterminated';check(style.color==='blue','EOF comment recovery');
        style.cssText='@ignored { color:red; } color:lime';check(style.color==='lime','discarded block recovery');
        "#,
    );
}

#[test]
fn supported_shorthands_expand_reflect_and_remove_without_resetting_other_styles() {
    verify(
        "<div id='target'>shorthand fixture</div>",
        r#"
        const style=document.getElementById('target').style;
        style.padding='1ch 2ch 1ch 3ch';
        check(style.length===4 && style.padding==='1ch 2ch 1ch 3ch' && style.paddingLeft==='3ch','four-value reflection');
        style.paddingTop='2ch';check(style.padding==='2ch 2ch 1ch 3ch','longhand changes shorthand');
        style.margin='1ch 2ch';check(style.margin==='1ch 2ch' && style.marginBottom==='1ch','two-value expansion');
        style.gap='1ch 2ch';check(style.rowGap==='1ch' && style.columnGap==='2ch' && style.gap==='1ch 2ch','gap expansion');
        style.border='1ch solid rgb(0, 255, 0)';
        check(style.borderLeftWidth==='1ch' && style.borderBottomStyle==='solid' && style.borderColor==='rgb(0, 255, 0)','border components');
        style.borderColor='red';check(style.border==='1ch solid red','border longhand shorthand');
        style.borderLeftStyle='dotted';check(style.border==='' && style.borderLeft==='1ch dotted red','mixed-side reflection');
        check(style.removeProperty('border')==='' && style.borderLeftWidth==='' && style.paddingLeft==='3ch','remove all border longhands');
        check(style.removeProperty('gap')==='1ch 2ch' && style.rowGap==='','remove gap');
        style.border='inherit';check(style.border==='inherit','CSS-wide shorthand reflection');
        style.removeProperty('border');
        style.cssText='margin:1ch!important;padding:2ch';
        check(style.getPropertyPriority('margin')==='important' && style.getPropertyPriority('padding')==='','shorthand priorities');
        "#,
    );
}

#[test]
fn a_script_that_changes_one_property_keeps_the_others_and_reads_what_applies() {
    verify(
        "<style>:root{--gap:2rem;--deep:var(--gap)}.x{padding-left:var(--deep);transition:opacity .3s;text-align:center;overflow:hidden}</style>\
         <div id='target' class='x' style='position:absolute;top:0;inset-inline:1px;flex:1 1 0%;transform:translateX(-100%);width:calc(100% - 2px);background:url(a.png) no-repeat;--open:1'><b id='in'>kept</b></div>",
        r#"
        const target=document.getElementById('target'),style=target.style;
        style.color='red';
        for(const part of ['top: 0','inset-inline: 1px','flex: 1 1 0%','transform: translateX(-100%)','width: calc(100% - 2px)','background: url(a.png) no-repeat','--open: 1','color: red'])
          check(target.getAttribute('style').includes(part+';'),part+' was lost');
        style.zIndex=3;style.cssFloat='left';style.webkitLineClamp='2';style.overflow='hidden auto';style.inset='0 1px';
        check(style.zIndex==='3' && style.float==='left' && style.WebkitLineClamp==='2' && style.overflowY==='auto' && style.left==='1px','set by script');
        check('transform' in style && !('fictional' in style),'feature detection');
        style.width='-3px';style.width='3bananas';check(style.width==='calc(100% - 2px)','invalid stays out');
        const read=getComputedStyle(target),inner=getComputedStyle(document.getElementById('in'));
        check(read.paddingLeft==='32px' && read.getPropertyValue('--deep')==='2rem' && read.paddingRight==='0px','variables');
        check(read.transform.startsWith('matrix(1, 0, 0, 1, ') && read.zIndex==='3' && read.overflow==='hidden auto','own values');
        check(read.transitionDuration==='0s' && read.getPropertyValue('--none')==='','nothing to wait for');
        check(inner.textAlign==='center' && inner.transform==='none' && inner.getPropertyValue('--open')==='1','inherited');
        document.documentElement.style.setProperty('--a','var(--b)');document.documentElement.style.setProperty('--b','var(--a)');
        target.style.paddingLeft='var(--a, 5px)';check(getComputedStyle(target).paddingLeft==='5px','a cycle falls back');
        "#,
    );
}

#[test]
fn pending_variables_keep_case_and_give_way_to_one_side() {
    let page = verify(
        "<div id='target' style='--Tone:blue;--tone:red;--Space:1ch 2ch;padding:var(--Space)!important;padding:var(--Other);color:var(--Tone)'>Variable style</div>",
        r#"
        const style=document.getElementById('target').style;
        check(style.getPropertyValue('--Tone')==='blue' && style.getPropertyValue('--tone')==='red','custom names case');
        check(style.padding==='var(--Space)' && style.paddingLeft==='' && style.getPropertyPriority('padding-left')==='important','pending shorthand reflection');
        const before=style.cssText;style.removeProperty('padding-left');
        check(style.cssText===before,'one side cannot be taken out of a pending shorthand');
        style.setProperty('padding-left','3ch','important');
        check(style.paddingLeft==='3ch' && style.cssText.endsWith('padding-left: 3ch !important;') && style.padding==='','one side can follow it');
        style.setProperty('--Tone','lime');check(style.color==='var(--Tone)','specified value remains uncomputed');
        style.removeProperty('padding');check(style.paddingLeft==='' && !style.cssText.includes('padding'),'whole pending shorthand removable');
        style.padding='1ch';
        check(style.paddingLeft==='1ch' && style.getPropertyPriority('padding')==='','ordinary style can replace pending declaration');
        "#,
    );
    assert!(page
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("lime")));
}

#[test]
fn malformed_values_and_utf8_declaration_limits_leave_existing_styles_intact() {
    verify(
        "<div id='target'>budget fixture</div>",
        r#"
        const style=document.getElementById('target').style;
        style.color='red';const baseline=style.cssText;
        style.color='not-a-color';style.width='-1px';style.setProperty('color','rgb(');
        check(style.cssText===baseline,'invalid values cannot replace earlier style');
        function reject(change,type){const before=style.cssText;try{change();throw new Error('quota accepted');}catch(error){check(error instanceof type,'wrong quota/conversion error');}check(style.cssText===before,'failed mutation changed style');}
        style.setProperty('--Text','界'.repeat(1366));
        check(style.cssText===baseline,'a value over the limit is ignored like an invalid one');
        reject(()=>style.setProperty('--Depth','('.repeat(16)+'x'+')'.repeat(16)),RangeError);
        reject(()=>style.cssText='--x:'+('a'.repeat(65536)),RangeError);
        reject(()=>style.setProperty('color',Symbol('value')),TypeError);
        reject(()=>style.setProperty(Symbol('property'),'red'),TypeError);
        style.setProperty('--Code','function(){globalThis.styleCodeExecuted=true;}');
        check(typeof styleCodeExecuted==='undefined','CSS values are not code');
        style.setProperty('--Boundary','é'.repeat(2048));
        check(style.getPropertyValue('--Boundary').length===2048,'4096 UTF-8 byte boundary');
        style.cssText=Array.from({length:512},(_,i)=>'--p'+i+':0').join(';');
        check(style.length===512,'declaration budget boundary');
        reject(()=>style.setProperty('--extra','1'),RangeError);
        reject(()=>style.cssText=Array.from({length:513},(_,i)=>'--p'+i+':0').join(';'),RangeError);
        style.cssText='color:lime';check(style.length===1 && style.color==='lime','recovery after quota failures');
        "#,
    );
}

#[test]
fn style_mutations_work_under_csp_without_string_compilation() {
    let html = br#"<!doctype html><div id='target'>CSP style fixture</div><script nonce='safe'>
        const style=document.getElementById('target').style;
        style.setProperty('--Tone','lime','important');style.color='var(--Tone)';style.padding='1ch';
        if(style.getPropertyPriority('--Tone')!=='important' || style.color!=='var(--Tone)')throw new Error('live style under CSP');
        let blocked=false;try{style.constructor.constructor('return 1')();}catch(error){blocked=error instanceof EvalError;}
        if(!blocked)throw new Error('CSP string compilation bypass');
        document.getElementById('target').textContent='CSP style mutation verified';
        </script>"#;
    let session = Session::new_policy(
        html,
        &Default::default(),
        "https://fixture.invalid/",
        &["script-src 'nonce-safe';style-src 'unsafe-inline'".into()],
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
    assert!(page.text().contains("CSP style mutation verified"));
    assert!(page
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("lime")));
}

#[test]
fn stylesheet_raw_text_survives_dom_roundtrip_without_markup_breakout() {
    let (html, warnings)=execute(br#"<style>#host > [title="a&b"]{color:lime} #host > [title="a&gt;b"]{color:red}</style><div id="host"><p title="a&amp;b">Raw stylesheet selector</p><p title="a&amp;gt;b">Literal entity selector</p></div><style id="dynamic"></style><script>
    const style=document.getElementById('dynamic');
    style.appendChild(document.createTextNode('/* </sty'));
    style.appendChild(document.createTextNode('LE><a href="/injected">injected</a> */ #host > p {background:navy}'));
    </script>"#).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let source = std::str::from_utf8(&html).unwrap();
    assert!(source.contains("#host > [title=\"a&b\"]"));
    assert!(!source.contains("</styLE><a"));
    let page = crate::engine::render(&html, 80).unwrap();
    assert!(page.links.is_empty());
    assert!(page.text().contains("Raw stylesheet selector"));
    assert!(page
        .runs
        .iter()
        .any(|r| r.style.color.as_deref() == Some("lime")
            && r.style.background.as_deref() == Some("navy")));
    assert!(page
        .runs
        .iter()
        .any(|r| r.style.color.as_deref() == Some("red")));
}

#[test]
fn live_box_sizing_updates_terminal_geometry() {
    let page = verify(
        "<section id='box' style='width:20ch;padding:0 2ch;background:red'>Sized text</section>",
        r#"
        const style=document.getElementById('box').style;
        style.boxSizing='border-box';
        style.boxSizing='invalid';
        check(style.getPropertyValue('box-sizing')==='border-box','box sizing reflected and invalid write ignored');
        "#,
    );
    assert_eq!(page.backgrounds[0].width, 20);
}

#[test]
fn computed_font_size_tracks_cascade_inline_edits_and_stylesheet_removal() {
    verify(
        "<style id='sheet'>html{font-size:20px} #target{font-size:1.5rem!important} .label{font-size:150%}</style><main id='target' style='font-size:41px'><span class='label'>Sizing</span></main>",
        r#"
        const root=document.documentElement,target=document.getElementById('target');
        const label=target.querySelector('.label'), computed=getComputedStyle(target);
        check(computed instanceof CSSStyleDeclaration && computed.fontSize==='30px','important sheet defeats inline');
        check(computed.getPropertyValue('font-size')==='30px' && computed.item(0)==='font-size','declaration access');
        check(getComputedStyle(label).fontSize==='45px','relative inheritance');
        check(getComputedStyle(root).fontSize==='20px','root font size');
        let blocked=false;
        try{computed.fontSize='12px'}catch(e){blocked=e.name==='NoModificationAllowedError'}
        check(blocked && target.style.fontSize==='41px','computed view is read-only');
        target.style.setProperty('font-size','32px','important');
        check(computed.fontSize==='32px','live inline edit');
        target.style.removeProperty('font-size');
        document.getElementById('sheet').remove();
        check(computed.fontSize==='16px' && getComputedStyle(label).fontSize==='16px','removal updates live styles');
        target.remove();
        check(computed.fontSize==='' && computed.length===0,'disconnected element');
        "#,
    );
}

#[test]
fn computed_style_uses_admitted_external_css_and_reacts_to_viewport() {
    let html = br#"<html style='font-size:84px'><link rel='stylesheet' href='/dynamic.css'>
        <style>html {font-size:71px}</style><p id='state'>pending</p>
        <script nonce='app'>
          const style=getComputedStyle(document.documentElement);
          const update=()=>{document.getElementById('state').textContent='Computed font '+style.fontSize};
          document.documentElement.style.fontSize='92px';
          update();matchMedia('(min-width: 960px)').addEventListener('change',update);
        </script>"#;
    let resources = BTreeMap::from([(
        "/dynamic.css".into(),
        "html {font-size:18px} @media(min-width:960px){html{font-size:24px}}".into(),
    )]);
    let mut session = Session::new_policy_with_width(
        html,
        &resources,
        "https://metis.invalid/",
        &["script-src 'nonce-app'; style-src 'self'".into()],
        &Default::default(),
        80,
    )
    .unwrap();
    let rendered = |session: &Session| {
        crate::engine::render(&session.snapshot().unwrap(), 100)
            .unwrap()
            .text()
    };
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(rendered(&session).contains("Computed font 18px"));
    session.set_viewport(120).unwrap();
    assert!(rendered(&session).contains("Computed font 24px"));
}

#[test]
fn assigning_a_string_to_style_forwards_to_css_text_even_in_strict_mode() {
    // Polymer assigns `this.style = value` for style bindings; the property is
    // [PutForwards=cssText] so the assignment must not throw "no setter".
    let source = "<!doctype html><div id='box' style='color:red'>x</div><p id='out'>pending</p><script>\
        'use strict';\
        const box=document.getElementById('box');\
        const style=box.style;\
        box.style='width: 10px; height: 2px';\
        if(box.style!==style)throw new Error('same CSSStyleDeclaration object');\
        if(box.getAttribute('style')!=='width: 10px; height: 2px;')throw new Error('attribute '+box.getAttribute('style'));\
        if(box.style.color!=='')throw new Error('old declarations are replaced');\
        box.style=null;\
        if(box.getAttribute('style')!=='')throw new Error('null clears: '+box.getAttribute('style'));\
        document.getElementById('out').textContent='Style assignment verified';\
        </script>";
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Style assignment verified"));
}

#[test]
fn computed_properties_and_generated_content_follow_cascade_and_tree_changes() {
    verify(
        r#"<style id="rules">
        main{width:320px; color:red; font-size:20px; direction:rtl}
        main > .note { width:50%; height:2em; line-height:1.5; display:grid; visibility:visible; }
        .note:before { content:'old'; font-size:50% }
        #item::before { content:"new"; color:blue !important; }
        div::before { color:purple }
        #item::after { content:"more"; display:none }
        @media (width < 400px) { #item::after { content:"narrow" } }
        </style>
        <main><div class="note" id="item">notes</div></main>"#,
        r#"
        const el=document.getElementById('item'),view=getComputedStyle(el);
        const before=getComputedStyle(el,'::before'),after=getComputedStyle(el,':after');
        check(view.width==='160px' && view.height==='40px' && view.lineHeight==='30px','relative dimensions');
        check(view.display==='grid' && view.color==='red' && view.direction==='rtl','inherited declarations');
        check(before.content==='"new"' && before===getComputedStyle(el,':before'),'before content');
        check(before.color==='blue' && before.fontSize==='10px' && view.color==='red','pseudo cascade');
        check(after.getPropertyValue('content')==='"more"' && after.display==='none','after content');
        let denied=false;
        try{before.content='"override"';}catch(e){denied=e.name==='NoModificationAllowedError'}
        check(denied && before.content==='"new"','read-only generated style');
        el.style.width='120px';el.style.height='10vh';
        check(view.width==='120px' && view.height==='38.4px','inline styles update live values');
        el.removeAttribute('style');
        el.id='other';
        check(view.width==='160px' && before.content==='"old"' && after.content==='none','id invalidation');
        document.body.appendChild(el);
        check(view.width==='auto' && view.color==='black','new containing block');
        document.getElementById('rules').remove();
        check(before.content==='none','removed sheet');
        el.remove();
        check(view.length===0 && after.length===0,'detached node');
        "#,
    );
}

#[test]
fn generated_content_and_sizing_respect_stylesheet_admission_and_resize() {
    let html=br#"<link rel='stylesheet' href='/allowed.css'>
        <style>body:after{content:"blocked" !important}</style>
        <p id=state>pending</p>
        <script nonce='test'>
          const label=getComputedStyle(document.body,':after');
          const size=getComputedStyle(document.body);
          const display=()=>document.getElementById('state').textContent=label.content+' '+size.width;
          display();window.onresize=display;
        </script>"#;
    let resources = BTreeMap::from([(
        "/allowed.css".into(),
        r#"body::after{content:"wide"} @media (height < 300px){body:after{content:"short"}}"#
            .into(),
    )]);
    let mut session = Session::new_policy_with_width(
        html,
        &resources,
        "https://metis.invalid/",
        &["script-src 'nonce-test';style-src 'self'".into()],
        &Default::default(),
        80,
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let result = |s: &Session| {
        crate::engine::render(&s.snapshot().unwrap(), 120)
            .unwrap()
            .text()
    };
    assert!(
        result(&session).contains("\"wide\" 800px"),
        "{}",
        result(&session)
    );
    session.resize(100, Some(16)).unwrap();
    assert!(
        result(&session).contains("\"short\" 1000px"),
        "{}",
        result(&session)
    );
}

#[test]
fn constructed_style_sheets_apply_where_they_are_adopted() {
    let run = |script: &str| {
        let html = format!(
            "<p class='gone'>secret</p><p class='kept'>shown</p><div id='host'></div><script>{script}</script>"
        );
        let (html, warnings) = super::execute(html.as_bytes()).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let parsed = crate::engine::ParsedDocument::parse_snapshot(&html, Default::default());
        crate::engine::render_parsed(
            &parsed.unwrap(),
            80,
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
    let text = run("const sheet=new CSSStyleSheet();sheet.replaceSync('@import \"x.css\";.gone{display:none}');
        if(sheet.cssRules.length!==1 || sheet.ownerNode!==null || document.adoptedStyleSheets.length)throw new Error('new sheet');
        document.adoptedStyleSheets.push(sheet);
        if(document.adoptedStyleSheets[0]!==sheet || document.querySelectorAll('style').length)throw new Error('adopted');");
    assert!(!text.contains("secret") && text.contains("shown"), "{text}");
    // Later rules count, disabling and removing take them back, and media is kept.
    for (script, hidden) in [
        ("sheet.insertRule('.gone{display:none}');", true),
        (
            "sheet.replaceSync('.gone{display:none}');sheet.disabled=true;",
            false,
        ),
        (
            "sheet.replaceSync('.gone{display:none}');document.adoptedStyleSheets=[];",
            false,
        ),
    ] {
        let text = run(&format!(
            "const sheet=new CSSStyleSheet();document.adoptedStyleSheets=[sheet];{script}"
        ));
        assert_eq!(!text.contains("secret"), hidden, "{script}: {text}");
    }
    let text = run("const wide=new CSSStyleSheet({media:'(min-width:9000px)'});wide.replaceSync('.gone{display:none}');document.adoptedStyleSheets=[wide];");
    assert!(text.contains("secret"), "{text}");
    // In a shadow root the rules reach its own tree only, and one sheet serves several roots.
    let text = run("const sheet=new CSSStyleSheet();sheet.replaceSync('.kept{display:none}.gone{display:none}');
        const root=document.getElementById('host').attachShadow({mode:'open'});
        root.innerHTML='<b class=gone>inner</b><i>visible</i>';root.adoptedStyleSheets=[sheet];");
    assert!(
        text.contains("secret") && text.contains("shown") && text.contains("visible"),
        "{text}"
    );
    assert!(!text.contains("inner"), "{text}");
    let text = run("let refused=0;const style=document.createElement('style');document.head.append(style);
        for(const wrong of [()=>{document.adoptedStyleSheets=[{}]},()=>{document.adoptedStyleSheets=[style.sheet]},()=>document.adoptedStyleSheets.push('x'),()=>style.sheet.replaceSync('')])
          try{wrong();}catch(error){refused++;}
        if(refused!==4 || document.adoptedStyleSheets.length)throw new Error('refused '+refused);");
    assert!(text.contains("secret"), "{text}");
}

/// Styles that a change cannot reach are kept. Whatever is kept has to be what a fresh
/// computation gives, so each step reads every element twice: as it is, and after starting over.
#[test]
fn styles_kept_across_changes_equal_styles_computed_afresh() {
    // Short runs with many seeds: one long run comes close to the time a script may take.
    for seed in 1..=90 {
        let script = SCRIPT.replace("20261226", &(seed * 7919).to_string());
        // Rules that look further make more start over; without them the others are on their own.
        let fixture: String = FIXTURE
            .lines()
            .filter(|line| seed % 3 == 0 || !line.contains(":empty"))
            .filter(|line| seed % 6 == 0 || !line.contains(":empty +"))
            .filter(|line| seed % 3 != 2 || !line.contains(":has("))
            .collect();
        verify(&fixture, &script);
    }
}

const FIXTURE: &str = r#"<style>
        #root{color:black;--tone:navy}
        .a{color:red}.b .c{color:blue}.a > .b{width:50%}.c + .a{opacity:.5}.b ~ .c{opacity:.25}
        div:first-child{line-height:2}div:last-child > .a{white-space:pre}div:nth-child(2n+1) .b{display:grid}
        .a:has(.c){font-weight:700}.b:has(> .a) .c{visibility:hidden}.c:has(.a) ~ div{direction:rtl}
        .a:empty{height:20px}.b:not(:empty){height:3em}.c:only-child{position:absolute}
        main:has(.b + .a) .c{letter-spacing:1px}main:has(.c > .a:last-child){font-size:18px}div:has(.b .c ~ div) > .a{z-index:3}
        fieldset:has(input:placeholder-shown) .a{z-index:4}main:has([data-x="2"] > div) fieldset{text-indent:5px}body:has(.b > .c:first-child) .b{z-index:5}
        main:has(.a:empty + .b) .a{letter-spacing:2px}
        [data-x]{box-sizing:border-box}[data-x="1"] div{font-size:30px}.a .b{color:var(--tone)}.c{--tone:green}
        input:checked + div{color:purple}input:placeholder-shown ~ .a{color:orange}:focus-within > .b{color:teal}
        :target{width:77px}:target .c{width:55px}input:indeterminate ~ div{width:33px}fieldset:disabled .a{color:gray}
        input:disabled ~ .b{opacity:.75}.a::before{content:"x";color:inherit}
        </style>
        <main id=root><div class=a></div><div class=b><div class=c>text</div></div><fieldset><input placeholder=p><input type=checkbox><div class=a></div></fieldset></main>"#;
const SCRIPT: &str = r#"
        let seed=20261226;const random=n=>{seed=Math.imul(seed^seed>>>15,2246822519)+0x9E3779B9|0;return (seed>>>1)%n;};
        const root=document.getElementById('root'),spare=document.createElement('i');
        const names=['color','width','height','opacity','line-height','white-space','display','font-weight','visibility','direction','position','box-sizing','font-size','--tone','letter-spacing','z-index','text-indent'];
        const read=node=>{const own=getComputedStyle(node),before=getComputedStyle(node,'::before');
          return names.map(name=>own.getPropertyValue(name)).join('|')+'|'+before.content+'|'+before.color;};
        const elements=()=>[...root.querySelectorAll('*')],pick=list=>list[random(list.length)];
        const classes=['a','b','c','a b','b c',''];let step=0,different=0;
        const changes=[
          ()=>{const made=document.createElement('div');made.className=pick(classes);if(random(2))made.append('t');pick([root,...root.querySelectorAll('div')]).insertBefore(made,null);},
          ()=>{const made=document.createElement('div');made.className=pick(classes);pick(elements()).before(made);},
          ()=>{const all=root.querySelectorAll('div');if(all.length>6)pick(all).remove();while(root.querySelectorAll('div').length>24)root.querySelector('div:last-of-type').remove();},
          ()=>{const moved=pick(root.querySelectorAll('div')),to=pick(elements());if(!moved.contains(to) && to.localName==='div')to.prepend(moved);},
          ()=>{pick(elements()).className=pick(classes);},
          ()=>{pick(elements()).style.color=pick(['','lime','inherit']);},
          ()=>{const node=pick(elements());if(random(2))node.setAttribute('data-x',random(3));else node.removeAttribute('data-x');},
          ()=>{const node=pick(root.querySelectorAll('div'));if(node.firstChild?.nodeType===3)node.firstChild.data=random(2)?'':'t';else if(!node.firstChild)node.textContent='t';},
          ()=>{const box=root.querySelector('[type=checkbox]');if(box)random(2)?box.checked=!box.checked:box.indeterminate=!box.indeterminate;},
          ()=>{const field=root.querySelector('[placeholder]');if(field)field.value=random(2)?'':'v';},
          ()=>{const field=root.querySelector('[placeholder]');if(field)random(2)?field.focus():field.blur();},
          ()=>{const node=pick(elements());for(const old of root.querySelectorAll('[id]'))old.removeAttribute('id');node.id='spot';location.hash=random(2)?'#spot':'#none';},
          ()=>{const set=root.querySelector('fieldset');if(set)set.disabled=!set.disabled;},
          ()=>{root.style.setProperty('--tone',pick(['navy','olive']));},
        ];
        for(;step<15;step++){
          const change=random(changes.length);changes[change]();
          if(random(3)===0)changes[random(changes.length)]();
          const list=elements(),some=list.filter(()=>random(3)>0),kept=some.map(read);
          spare.setAttribute('name',step);
          const fresh=some.map(read);
          for(let at=0;at<some.length;at++)if(kept[at]!==fresh[at])throw new Error(`step ${step} change ${change} ${some[at].outerHTML.slice(0,90)}\n${kept[at]}\n${fresh[at]}`);
          different+=new Set(fresh).size>3;
        }
        check(different>3,'the elements really differ');
        "#;

#[test]
fn a_moved_or_edited_stylesheet_is_noticed_after_styles_were_kept() {
    verify(
        "<style id=first>p{color:red}</style><div id=holder><style id=second>p{color:blue}</style></div><section><p id=p>x</p></section>",
        r#"
        const p=document.getElementById('p'),view=getComputedStyle(p),holder=document.getElementById('holder');
        const first=document.getElementById('first'),second=document.getElementById('second');
        const stir=()=>{const extra=document.createElement('b');p.append(extra);view.color;extra.remove();};
        check(view.color==='blue','order');stir();check(view.color==='blue','kept');
        holder.after(first);check(view.color==='red','moved after');stir();
        holder.remove();check(view.color==='red','one left');stir();
        first.before(holder);first.media='print';check(view.color==='blue','media');stir();
        second.firstChild.data='p{color:green}';check(view.color!=='blue','text edited');
        first.removeAttribute('media');check(view.color==='red','back');
        "#,
    );
}

#[test]
fn state_changes_reach_kept_styles_without_a_change_of_the_tree() {
    verify(
        r#"<style>p{color:black}
        #name:placeholder-shown ~ .hint{color:red}#name:focus ~ .hint{width:10px}section:focus-within > .hint{height:20px}
        #box:checked ~ .hint{opacity:.5}#box:indeterminate ~ .hint{white-space:pre}
        #pick:has(option:checked[value=b]) ~ .hint{visibility:hidden}x-late:defined ~ .hint{direction:rtl}
        </style><section><input id=name placeholder=p><input id=box type=checkbox><select id=pick><option value=a>a<option value=b>b</select><x-late></x-late><p class=hint>x</p></section>"#,
        r##"
        const get=id=>document.getElementById(id),hint=document.querySelector('.hint'),view=getComputedStyle(hint);
        const name=get('name'),box=get('box'),all=()=>[view.color,view.width,view.height,view.opacity,view.whiteSpace,view.visibility,view.direction].join();
        const expect=(wanted,step)=>{const seen=all();if(seen!==wanted)throw new Error(`${step}: ${seen}`);};
        expect('red,auto,auto,1,normal,visible,ltr','start');
        name.value='typed';expect('black,auto,auto,1,normal,visible,ltr','typed');
        name.value='';expect('red,auto,auto,1,normal,visible,ltr','cleared');
        name.focus();expect('red,10px,20px,1,normal,visible,ltr','focused');
        box.focus();expect('red,auto,20px,1,normal,visible,ltr','focus moved');
        box.blur();expect('red,auto,auto,1,normal,visible,ltr','blurred');
        box.checked=true;expect('red,auto,auto,0.5,normal,visible,ltr','checked');
        box.checked=false;box.indeterminate=true;expect('red,auto,auto,1,pre,visible,ltr','indeterminate');
        box.indeterminate=false;get('pick').value='b';expect('red,auto,auto,1,normal,hidden,ltr','option');
        get('pick').value='a';customElements.define('x-late',class extends HTMLElement{});expect('red,auto,auto,1,normal,visible,rtl','defined');
        "##,
    );
}

#[test]
fn a_new_fragment_reaches_kept_styles() {
    let mut session = Session::new_policy(
        b"<style>:target ~ p{line-height:2}</style><b id=a></b><p>first</p><div><b id=c></b><p>second</p></div><i id=out></i>
          <script>const views=[...document.querySelectorAll('p')].map(node=>getComputedStyle(node));
          const show=()=>document.getElementById('out').textContent='now '+views.map(view=>view.lineHeight).join();
          show();onhashchange=show;</script>",
        &Default::default(),
        "https://fixture.invalid/page",
        &[],
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let shown = |session: &Session| String::from_utf8(session.snapshot().unwrap()).unwrap();
    assert!(shown(&session).contains("now normal,normal"));
    for (target, wanted) in [
        ("#a", "now 32px,normal"),
        ("#c", "now normal,32px"),
        ("#none", "now normal,normal"),
    ] {
        let parts =
            crate::protocol::LocationParts::new(&format!("https://fixture.invalid/page{target}"))
                .unwrap();
        session.commit_location(&parts).unwrap();
        assert!(shown(&session).contains(wanted), "{target}");
    }
}

#[test]
fn what_has_found_is_looked_up_again_when_it_leaves_or_a_neighbour_empties() {
    verify(
        "<style>main:has(i.mark){color:red}main:has(u:empty){opacity:.5}main:has(> s){width:9px}</style>
         <main><section><i class=mark></i></section><div><u>x</u><b></b></div><p id=p>t</p></main>",
        r#"
        const view=getComputedStyle(document.querySelector('main')),mark=document.querySelector('.mark'),u=document.querySelector('u');
        const seen=()=>[view.color,view.opacity,view.width].join(),same=(want,step)=>{if(seen()!==want)throw new Error(step+' '+seen());};
        same('red,1,auto','start');
        mark.remove();same('black,1,auto','witness removed');
        document.querySelector('section').append(mark);same('red,1,auto','and back');
        document.querySelector('section').remove();same('black,1,auto','removed with its parent');
        u.firstChild.data='';same('black,0.5,auto','neighbour emptied');
        u.append('y');same('black,1,auto','and filled');
        const line=document.createElement('s');document.querySelector('p').append(line);same('black,1,auto','not a child');
        document.querySelector('p').before(line);same('black,1,9px','a child');
        const second=mark.cloneNode();document.querySelector('p').append(mark,second);same('red,1,9px','two');
        mark.remove();same('red,1,9px','another one stands in');second.className='';same('black,1,9px','renamed');
        for(let i=0;i<40;i++)document.createElement('div').append(document.createElement('i'));
        for(let i=0;i<40;i++){const box=document.createElement('div');document.querySelector('p').append(box);if(i===39)box.append(second);}
        second.className='mark';same('red,1,9px','among many changes');
        "#,
    );
}

#[test]
fn a_transform_is_read_as_the_matrix_it_amounts_to() {
    verify(
        "<style>#x{width:200px;height:40px} .on{transform:translateX(-50%)}</style><div id=x></div>",
        r#"
        const x=document.getElementById('x'),is=(value,wanted)=>{
          x.style.transform=value;const got=getComputedStyle(x).transform;
          check(got===wanted,value+': '+got);
        };
        is('','none');is('none','none');
        is('translate(10px, 2em)','matrix(1, 0, 0, 1, 10, 32)');
        is('translate(-50%, 25%)','matrix(1, 0, 0, 1, -100, 10)');
        is('rotate(90deg) translateX(10px)','matrix(0, 1, -1, 0, 0, 10)');
        is('translateX(10px) rotate(.25turn)','matrix(0, 1, -1, 0, 10, 0)');
        is('scale(2) scaleY(50%)','matrix(2, 0, 0, 1, 0, 0)');
        is('skewX(45deg)','matrix(1, 0, 1, 1, 0, 0)');
        is('matrix(1,2,3,4,5,6)','matrix(1, 2, 3, 4, 5, 6)');
        is('translate3d(1px,2px,3px)','matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 2, 3, 1)');
        is('rotateX(90deg)','matrix3d(1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1)');
        x.style.transform='';x.className='on';
        check(getComputedStyle(x).getPropertyValue('transform')==='matrix(1, 0, 0, 1, -100, 0)','from a rule');
        check(new DOMMatrix(getComputedStyle(x).transform).e===-100,'read back');
        // What cannot be told stays as it was written.
        is('translateX(calc(10px + 1em))','translateX(calc(10px + 1em))');
        "#,
    );
}
