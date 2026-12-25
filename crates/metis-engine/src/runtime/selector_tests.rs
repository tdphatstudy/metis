use super::*;

fn verify(fixture: &str, script: &str) {
    let source = format!(
        "<!doctype html>{fixture}<p id='selector-result'>pending</p><script>\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         const ids=nodes=>[...nodes].map(node=>node.id).join(',');\
         {script}\
         document.getElementById('selector-result').textContent='Selector behavior verified';\
         </script>"
    );
    let (html, warnings) = execute(source.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Selector behavior verified"));
}

#[test]
fn attributes_lists_combinators_and_scoped_queries_find_real_nodes() {
    verify(
        r#"<script nonce='test'></script><section id='root'>
        <div id='a' class='card active' data-label='a,b] &gt; .x' data-words='one two' lang='en-US'><span id='inside'></span></div>
        text<!--comment--><p id='gap'></p><div id='b' class='card' data-mode='UP'></div><div id='c' class='card'></div>
        <input id='input' type='TEXT'><i id='accent' data-case='É'></i></section>"#,
        r#"
        const root=document.getElementById('root'),a=document.getElementById('a'),b=document.getElementById('b');
        check(document.querySelector('script[nonce]').getAttribute('nonce')==='test','real site nonce query');
        check(ids(root.querySelectorAll('div.card, #a, [data-mode]'))==='a,b,c','list ordering/deduplication');
        check(root.querySelector('body section > div.active')===a,'ancestors outside query subtree');
        check(ids(root.querySelectorAll('#a + p, #gap ~ div'))==='gap,b,c','sibling combinators skip text/comments');
        check(a.matches('section > div.active') && a.closest('section')===root && a.closest(':scope')===a,'matches and closest');
        check(root.querySelector(':scope')===null && ids(root.querySelectorAll(':scope > div'))==='a,b,c','element scope');
        check(document.querySelector(':scope')===document.documentElement,'document scope');
        check(root.querySelector('section')===null,'query excludes root');
        check(root.querySelector('[data-label="a,b] > .x"]')===a,'quoted syntax punctuation');
        check(root.querySelector('[data-words~=two]')===a && root.querySelector('[lang|=EN]')===a,'token/language matching');
        check(root.querySelector('[DATA-MODE^=u i]')===b && root.querySelector('[data-mode$=P]')===b && root.querySelector('[data-mode*=UP]')===b,'attribute operators/flags');
        check(root.querySelector('[data-mode="up" s]')===null && root.querySelector('[data-mode="up"]')===null,'sensitive values');
        check(root.querySelector('[type=text]').id==='input' && root.querySelector('[type=text s]')===null,'HTML insensitive defaults/override');
        check(root.querySelector('[data-case="é" i]')===null,'i flag folds ASCII only');
        for(const operator of ['^=','$=','*=','~='])check(root.querySelector('[data-mode'+operator+'""]')===null,'empty operand '+operator);
        check(root.querySelector('[data-words~="one two"]')===null && root.querySelector('[missing]')===null,'absent/multitoken attribute');
        check(root.querySelector('div/**/.active')===a,'comment token boundary');
        check(ids(root.getElementsByClassName('card active'))==='a' && document.getElementsByClassName('card active')[0]===a,'literal class intersection');
        check(root.getElementsByTagName('DIV').length===3 && document.getElementsByTagName('div,span').length===0,'literal tag names');
        "#,
    );
}

#[test]
fn structural_and_logical_selectors_use_element_positions() {
    verify(
        r#"<ul id='list'><li id='one' class='pick'></li>text<li id='two'></li><!--gap--><em id='gap'></em><li id='three' class='pick'></li><li id='four'></li></ul>
        <div id='comment-only'><!--comment--></div><div id='space'> </div><div id='single'><b id='only'></b></div>"#,
        r#"
        const list=document.getElementById('list');
        check(ids(list.querySelectorAll('li:nth-child(2n + 1)'))==='one,four','element child positions');
        check(ids(list.querySelectorAll('li:nth-of-type(even)'))==='two,four','type positions');
        check(list.querySelector('li:nth-last-of-type(2)').id==='three','reverse type position');
        check(list.querySelector(':nth-child(2 of .pick)').id==='three','filtered positions');
        check(list.querySelector(':nth-last-child(1 of li, em)').id==='four','filtered selector list');
        check(ids(list.querySelectorAll('li:nth-child(-n + 2)'))==='one,two','negative coefficient');
        check(list.querySelector(':nth-child(0n+3)').id==='gap','zero coefficient');
        check(list.querySelector(':nth-child(999999999999999999n-999999999999999998)').id==='one','exact large integer arithmetic');
        check(ids(list.querySelectorAll(':first-of-type, :last-of-type'))==='one,gap,four','first/last types');
        check(list.querySelector(':only-of-type').id==='gap' && document.querySelector(':only-child#only')!==null,'only child/type');
        check(list.querySelector(':not(li, .missing)').id==='gap','negation list');
        check(ids(list.querySelectorAll(':is(.pick, :unknown-pseudo), :where(#two)'))==='one,two,three','forgiving logical lists');
        check(list.querySelector(':is(:unknown-pseudo)')===null && list.querySelector(':is()')===null,'empty forgiving list');
        check(document.querySelector(':root')===document.documentElement,'document root');
        check(document.getElementById('comment-only').matches(':empty') && !document.getElementById('space').matches(':empty'),'interoperable empty semantics');
        const detached=document.createElement('aside');
        check(detached.matches(':first-child:last-child:nth-child(1)') && detached.closest('aside')===detached,'detached structural matching');
        const fragment=document.createDocumentFragment();fragment.append(document.createElement('b'));
        check(fragment.querySelector(':scope')===null && fragment.querySelector(':scope > b')===fragment.firstChild,'virtual fragment scope');
        "#,
    );
}

#[test]
fn unicode_escapes_ascii_whitespace_and_mutations_do_not_reuse_stale_results() {
    verify(
        r#"<div id='日本語' class='Tiếng 123' data-Ü='Exact'></div><div id='a:b' class='a b'></div><div id='😀'></div>
        <section id='left'><i id='first' class='hit'></i><i id='second'></i></section><section id='right'><i id='third' class='hit'></i></section>"#,
        r##"
        check(document.querySelector('#日本語').matches('.Tiếng.\\31 23'),'Unicode and digit escape');
        check(document.querySelector('#a\\:b').id==='a:b' && document.querySelector('#\\1f600 ').id==='😀','escaped punctuation/codepoint');
        check(!document.getElementById('a:b').matches('.a') && document.getElementById('a:b').matches('.a\\a0 b'),'NBSP is not class whitespace');
        check(!document.getElementById('a:b').classList.contains('a') && document.getElementById('a:b').classList.contains('a b'),'DOM token whitespace agrees');
        check(document.getElementsByClassName('123')[0].id==='日本語','literal digit-leading class name');
        const token=document.getElementById('日本語');
        token.className='prefixhit hithit hit';
        check(token.matches('.hit') && token.matches('[class~=hit]'),'literal token after overlapping substrings');
        token.className='prefixhit hithit';
        check(!token.matches('.hit') && !token.matches('[class~=hit]'),'partial tokens rejected');
        token.className='left\tright';
        check(!token.matches('.left\\ right') && document.getElementsByClassName('left right')[0]===token,'escaped spaces do not merge tokens');
        check(document.querySelector('[data-Ü=Exact]').id==='日本語' && document.querySelector('[data-ü=Exact]')===null,'attribute names fold ASCII only');
        const left=document.getElementById('left'),right=document.getElementById('right'),first=document.getElementById('first'),second=document.getElementById('second');
        check(left.querySelector(':scope > .hit')===first && right.querySelector(':scope > .hit').id==='third','cache does not bind a previous scope');
        const snapshot=left.querySelectorAll('.hit');
        first.className='';second.className='hit';
        check(left.querySelector('.hit')===second && snapshot.length===1 && snapshot[0]===first,'fresh membership/static query result');
        check(left.querySelector(':nth-child(1)')===first,'initial nth');
        left.prepend(second);
        check(left.querySelector(':nth-child(1)')===second && left.querySelector(':nth-last-child(1)')===first,'fresh nth after movement');
        second.remove();check(left.querySelector('.hit')===null,'fresh query after removal');
        "##,
    );
}

#[test]
fn invalid_unsupported_and_over_budget_selectors_fail_even_on_empty_trees() {
    verify(
        "<div id='host'></div>",
        r#"
        const root=document.getElementById('host'),fragment=document.createDocumentFragment();
        function reject(selector,name){for(const action of [()=>fragment.querySelector(selector),()=>root.querySelectorAll(selector),()=>root.matches(selector),()=>root.closest(selector)]){
          try{action();throw new Error('Accepted invalid selector');}catch(error){check(error.name===name,'Expected '+name+' for '+String(selector).slice(0,80)+' got '+error.name);}
        }}
        for(const value of ['', ' ', '#', '#123', '.', '[x=', '[x="cut\nhere"]', '[x!=y]', '[x=y z]', 'div >', '> div', 'div,,a', 'div/**/span', ':not()', ':not(.x,:unknown)', ':nth-child(2 n)', ':nth-child(2 of )', ':unknown', ':unknown()'])reject(value,'SyntaxError');
        for(const value of [':has()', ':has(:has(a))', ':has(a,)', ':has(>)'])reject(value,'SyntaxError');
        for(const value of [':lang(en)', ':valid', 'svg|a', '::before', ':is(.x,:lang(en))'])reject(value,'NotSupportedError');
        reject(Symbol('query'),'TypeError');reject('.x'.repeat(8193),'RangeError');reject('.x'.repeat(1030),'RangeError');
        reject(':not('.repeat(17)+'div'+')'.repeat(17),'RangeError');
        check(root.querySelector('[x="unterminated]')===null && !root.matches('[x="unterminated]'),'closed at the end');
        check(typeof __metisSelectorFactory==='undefined','private factory leaked');
        "#,
    );
}

#[test]
fn supported_queries_agree_with_the_layout_selector_library() {
    let mut fixture = String::new();
    for group in 0..3 {
        fixture.push_str(&format!("<section id='group{group}'>"));
        for index in 0..4 {
            let class = if index % 2 == 0 { "a" } else { "b" };
            fixture.push_str(&format!("<div id='node{group}{index}' class='card {class}' data-mode='Alpha' data-tokens='one two'><span id='leaf{group}{index}'></span></div>"));
        }
        fixture.push_str("</section>");
    }
    let parsed = Html::parse_document(&format!(
        "<!doctype html>{fixture}<p id='selector-result'>pending</p>"
    ));
    let mut queries: Vec<String> = [
        "*",
        "section",
        ".card.a",
        "section > div",
        "div:nth-child(odd)",
        "div:nth-last-child(2)",
        "div:nth-of-type(2n)",
        "span:only-child",
        "div:not(.a)",
        ":is(div, span)",
        "[data-mode=Alpha]",
        "[data-mode=alpha i]",
        "[data-tokens~=two]",
        "[data-mode^=Al]",
        "[data-mode$=pha]",
        "[data-mode*=ph]",
        "section, #node00, .card",
        "section > .a + .b > span",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for left in ["section", ".a", "div"] {
        for relation in [" ", " > ", " + ", " ~ "] {
            for right in ["div", ".b", "span"] {
                queries.push(format!("{left}{relation}{right}"));
            }
        }
    }
    let cases: Vec<_> = queries
        .into_iter()
        .map(|query| {
            let selector = Selector::parse(&query).unwrap();
            let ids: Vec<_> = parsed
                .select(&selector)
                .filter_map(|element| element.value().attr("id").map(str::to_owned))
                .collect();
            (query, ids.join(","))
        })
        .collect();
    let script = format!(
        "for(const [query,expected] of {}){{check(ids([...document.querySelectorAll(query)].filter(node=>node.id))===expected,'Layout/DOM disagreement: '+query);}}",
        serde_json::to_string(&cases).unwrap()
    );
    verify(&fixture, &script);
}

#[test]
fn native_selector_methods_are_discoverable_by_dom_polyfills() {
    verify(
        "<script id='main-script' type='application/json' src='https://example.test/base.js'></script><link id='main-link' rel='stylesheet' href='https://example.test/style.css'><main id='root'><span id='target' class='chosen'>Target</span></main>",
        r#"
        const root=document.getElementById('root'), target=document.getElementById('target');
        const fragment=document.createDocumentFragment(), detached=document.createElement('div');
        detached.className='chosen';fragment.append(detached);
        for(const [prototype,receiver,expected] of [[Document.prototype,document,target],
          [Element.prototype,root,target],[DocumentFragment.prototype,fragment,detached]]){
          const one=Object.getOwnPropertyDescriptor(prototype,'querySelector');
          const all=Object.getOwnPropertyDescriptor(prototype,'querySelectorAll');
          check(one.writable && one.configurable && all.writable && all.configurable,'own selector descriptors');
          check(one.value.call(receiver,'.chosen')===expected && all.value.call(receiver,'.chosen')[0]===expected,'captured selector methods');
        }
        const prototype=Element.prototype;
        if(!Object.hasOwn(prototype,'matches'))prototype.matches=prototype.webkitMatchesSelector;
        const native=prototype.matches;
        check(typeof native==='function' && native.call(target,'.chosen'),'polyfill retains the native matches method');
        prototype.matches=undefined;
        check(target.closest('main')===root,'closest uses native matching independently');
        prototype.matches=native;
        const script=document.getElementById('main-script'), link=document.getElementById('main-link');
        check(script.src==='https://example.test/base.js' && link.href==='https://example.test/style.css','resource URL reflection');
        script.src='/updated.js';
        check(script.getAttribute('src')==='/updated.js','script source assignment uses the content attribute');
        for(const invocation of [()=>native.call(document,'.chosen'),()=>native.call(target),
          ()=>Document.prototype.querySelector.call(document.createTextNode('text'),'.chosen')]){
          let rejected=false;try{invocation()}catch(error){rejected=error instanceof TypeError}
          check(rejected,'invalid selector receiver or argument');
        }
        "#,
    );
}

#[test]
fn selectors_read_native_attributes_under_svg_and_polyfill_overrides() {
    verify(
        r#"<main id="host"><svg><g id="shape" class="selected" data-mode="on"/></svg><span id="other"></span></main>"#,
        r#"
      const shape=document.getElementById('shape'), other=document.getElementById('other');
      Object.defineProperty(shape,'tagName',{get(){throw Error('patched name');}});
      Object.defineProperty(other,'namespaceURI',{get(){throw Error('patched namespace');}});
      Object.defineProperty(shape,'className',{get(){return {baseVal:'selected'};}});
      Object.defineProperty(other,'className',{get(){return undefined;}});
      Object.defineProperty(shape,'id',{get(){return 'fake-id';}});
      shape.getAttribute=()=>{throw Error('patched getter');};
      shape.hasAttribute=()=>false;
      check(document.querySelector('#shape.selected[data-mode="on"][class]')===shape,'native selector values');
      check(document.querySelector('#fake-id')===null,'public property cannot change selector ID');
      check(document.getElementsByClassName('selected')[0]===shape,'class search includes SVG');
      check(document.getElementsByTagName('g')[0]===shape,'tag search uses the native SVG name');
      check(document.getElementsByTagName('SPAN')[0]===other,'tag search folds the native HTML name');
      check(document.getElementsByTagName('SPAN')[0]===other,'repeated lookup preserves the match');
      check(document.querySelectorAll('.missing').length===0,'missing class is safe');
    "#,
    );
}

#[test]
fn single_compounds_keep_query_scope_and_positional_filters() {
    verify(
        "<main id='root'><span id='a' class='pick'></span><span id='b'></span><span id='c' class='pick'></span></main>",
        r#"
        const root=document.getElementById('root');
        check(ids(root.querySelectorAll(':nth-child(2 of .pick), #a'))==='a,c','ordered results across compounds');
        check(ids(root.querySelectorAll(':is(:scope > .pick):not(#a)'))==='c','nested combinator uses query scope');
        const fragment=document.createDocumentFragment();
        fragment.append(root.cloneNode(true));
        check(fragment.querySelector(':scope > main')===fragment.firstChild,'virtual fragment scope');
        check(fragment.querySelector(':scope')===null,'fragment is not an element result');
        "#,
    );
}

#[test]
fn state_selectors_follow_live_controls_focus_and_the_address() {
    let session = Session::new_document(
        br#"<p id=r>pending</p><form><input id=a type=checkbox><input id=t value=x><select><option>1<option id=o selected>2</select>
        <fieldset disabled><legend><input id=ok></legend><input id=off><button id=b>x</button></fieldset></form><a id=l href=/x>l</a><a id=plain>p</a><script>
        const q=s=>[...document.querySelectorAll(s)].map(n=>n.id||n.tagName).join();
        const same=(actual,expected)=>{if(actual!==expected)throw new Error(actual+' is not '+expected);};
        same(q(':checked'),'o');document.getElementById('a').checked=true;same(q(':checked'),'a,o');
        same(q('input:disabled,button:disabled,fieldset:disabled'),'FIELDSET,off,b');same(q('input:enabled'),'a,t,ok');
        same(q(':link'),'l');same(q('a:not(:any-link)'),'plain');same(q(':target'),'t');
        document.getElementById('t').focus();same(q('input:focus'),'t');same(q('form:focus-within'),'FORM');
        same(document.getElementById('t').matches(':focus-visible'),true);
        document.getElementById('r').textContent='verified';</script>"#,
        &Default::default(),
        "https://example.com/#t",
        &[],
        &crate::limits::Limits::default(),
        80,
        None,
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let html = session.snapshot().unwrap();
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("verified"));
}

#[test]
fn remembered_addresses_and_selectors_never_show_an_older_answer() {
    verify(
        r#"<style>.late #one{display:none}</style><div id='box'><p id='one' class='on'></p><p id='two'></p></div>"#,
        r#"
        // The setters of one URL object must not reach another with the same address.
        const first=new URL('https://example.com/a/b?x=1#y');
        first.pathname='/changed/path';first.search='?z=2';first.host='other.example';first.hash='';
        check(new URL('https://example.com/a/b?x=1#y').href==='https://example.com/a/b?x=1#y','absolute address after setters');
        const base=new URL('https://example.com/dir/page');
        new URL('leaf',base).pathname='/x';
        check(new URL('leaf',base).href==='https://example.com/dir/leaf','relative address after setters');
        check(new URL('1','https://a.test/').href==='https://a.test/1' && new URL('/','https://a.test/1').href==='https://a.test/','address and base are not mixed up');
        for(let turn=0;turn<2;turn++){
            let failed=false;try{new URL('http://[bad');}catch(error){failed=error instanceof TypeError;}
            check(failed,'an invalid address stays invalid');
        }
        // A base element added, changed and removed later applies at once. In the page itself the
        // broker has to admit it first.
        const other=document.implementation.createHTMLDocument('');
        other.body.innerHTML='<a href="page?q=1"></a>';
        const link=other.querySelector('a'),before=link.href;
        const element=other.createElement('base');element.setAttribute('href','https://base.test/one/');
        other.head.append(element);check(link.href==='https://base.test/one/page?q=1','new base');
        element.setAttribute('href','https://base.test/two/');check(link.href==='https://base.test/two/page?q=1','changed base');
        element.remove();check(link.href===before,'removed base');
        // Answers of a selector follow the tree and its attributes, computed styles included.
        const one=document.getElementById('one'),two=document.getElementById('two'),box=document.getElementById('box');
        const found=()=>ids([...document.querySelectorAll('#box > p.on:first-child')]);
        check(found()==='one','first query');
        one.className='';check(found()==='','class removed');
        two.className='on';box.prepend(two);check(found()==='two','moved to the front');
        check(getComputedStyle(one).display==='block','style without its ancestor');
        box.className='late';check(getComputedStyle(one).display==='none','style after the ancestor changed');
        // More selectors than are remembered.
        for(let index=0;index<300;index++)check(document.querySelector('#box .missing'+index)===null,'many selectors');
        check(found()==='two','evicted selector');
        "#,
    );
}

#[test]
fn has_looks_below_and_after_an_element() {
    verify(
        "<div id='host'><section id='a'><p class='x'><b>1</b></p></section><section id='b'><i>2</i></section><hr id='c'><p class='x' id='d'></p></div>",
        r#"
        const found=selector=>Array.from(document.querySelectorAll('#host '+selector),node=>node.id).join();
        for(const [selector,expected] of [
          ['section:has(b)','a'],['section:has(> b)',''],['section:has(> .x > b)','a'],['section:not(:has(b))','b'],
          ['section:has(+ section)','a'],['section:has(~ .x)','a,b'],['section:has(~ hr + .x)','a,b'],['hr:has(+ .x)','c'],
          ['section:has(i, b)','a,b'],['.x:has(#host b)',''],
        ])check(found(selector)===expected,selector+' gave '+found(selector));
        check(document.getElementById('host').matches(':has(section p b)') && !document.getElementById('d').matches(':has(*)'),'matches');
        check(!document.getElementById('d').matches(':hover') && !document.body.matches(':active'),'nothing is pointed at');
        document.getElementById('b').append(document.createElement('b'));
        check(found('section:has(b)')==='a,b','after a change');
        "#,
    );
}

#[test]
fn the_end_of_a_selector_closes_what_is_open() {
    verify(
        "<div id='host'><p id='a' class='go-Main'></p><p id='b' title='x)'></p></div>",
        r#"
        const found=selector=>Array.from(document.querySelectorAll(selector),node=>node.id).filter(id=>id==='a' || id==='b').join();
        for(const [selector,expected] of [
          ['[class^="go-Main"','a'],['[class^="go-Main','a'],['p[title','b'],['p:not([class','b'],['p:not(.go-Main','b'],
          ["[title='x)'",'b'],['#host :is(p:not([title="x)"','a'],
        ])check(found(selector)===expected,selector+' gave '+found(selector));
        for(const wrong of ['[class^=','p:not(','p]','p)','[class="a"))','[a=b)','p[','"p','p:not(]','\\','['.repeat(500)]){
          let seen='';try{document.querySelector(wrong);}catch(error){seen=error.name;}check(seen==='SyntaxError',wrong.slice(0,20)+' '+seen);
        }
        let deep='';try{document.querySelector('p:not('.repeat(100));}catch(error){deep=error.name;}check(deep==='RangeError','deep '+deep);
        "#,
    );
}
