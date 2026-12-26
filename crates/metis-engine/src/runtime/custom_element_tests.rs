use super::*;

fn render_snapshot(html: &[u8], width: usize, headers: &[String]) -> crate::engine::Page {
    let parsed = crate::engine::ParsedDocument::parse_snapshot(html, Default::default()).unwrap();
    crate::engine::render_parsed(
        &parsed,
        width,
        crate::css_import::Sources {
            raw: &Default::default(),
            expanded: &Default::default(),
        },
        "https://example.org/",
        headers,
    )
    .unwrap()
}

fn run(fixture: &str, script: &str) -> Vec<String> {
    let html = format!("{fixture}<p id='result'>Pending</p><script>const log=[];const check=(value,message)=>{{if(!value)throw new Error(message+' | '+log.join(','));}};const same=(expected,message)=>{{check(log.join(',')===expected,message);log.length=0;}};const reject=(callback,name)=>{{try{{callback();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}document.getElementById('result').textContent='Custom elements verified';</script>");
    let (html, warnings) = execute(html.as_bytes()).unwrap();
    let text = crate::engine::render(&html, 110).unwrap().text();
    assert!(
        text.contains("Custom elements verified"),
        "{text} {warnings:?}"
    );
    warnings
}

#[test]
fn definitions_upgrade_parsed_elements_and_run_lifecycle_callbacks_in_order() {
    let warnings = run(
        "<my-card id='card' state='one' other='x'><b>Light</b></my-card>",
        r#"
        const card=document.getElementById('card');
        check(card.matches(':not(:defined)'),'undefined before definition');
        class Card extends HTMLElement {
          static get observedAttributes(){return ['state','late'];}
          field='set';
          constructor(){super();log.push('new '+this.getAttribute('state')+' '+this.childNodes.length);}
          connectedCallback(){log.push('in '+this.isConnected);}
          disconnectedCallback(){log.push('out '+this.isConnected);}
          attributeChangedCallback(...values){log.push(values.map(String).join(':'));}
        }
        customElements.define('my-card',Card);
        same('new one 1,state:null:one:null,in true','upgrade order');
        check(card instanceof Card && card.field==='set' && card.matches(':defined') && card.firstChild.textContent==='Light','upgraded in place');
        card.setAttribute('state','two');card.setAttribute('other','y');card.removeAttribute('state');card.toggleAttribute('late');
        same('state:one:two:null,state:two:null:null,late:null::null','only observed attributes');
        document.body.append(card);same('out true,in true','a move reports both steps after it is complete');
        const holder=document.createElement('div');holder.append(card);same('out false','moved out of the document');
        document.body.append(holder);same('in true','connected through an ancestor');
        holder.textContent='';same('out false','bulk removal');
        holder.replaceChildren(card);same('in true','bulk insertion');
        holder.replaceChild(document.createElement('i'),card);same('out false','replacement');
        holder.innerHTML='<my-card state="three"></my-card>';same('new three 0,state:null:three:null,in true','fragment markup');
        const copy=holder.firstChild.cloneNode(true);same('new three 0,state:null:three:null','clones are upgraded');
        check(copy instanceof Card && !copy.isConnected,'clone stays detached');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn elements_can_be_created_by_constructor_or_tag_name() {
    let warnings = run(
        "",
        r#"
        class Item extends HTMLElement {constructor(){super();this.made=true;} connectedCallback(){this.textContent='Connected item';}}
        reject(()=>new Item(),'TypeError');reject(()=>new HTMLElement(),'TypeError');
        let resolved=null;customElements.whenDefined('my-item').then(value=>{resolved=value;});
        check(customElements.get('my-item')===undefined,'not defined yet');
        customElements.define('my-item',Item);
        check(customElements.get('my-item')===Item && customElements.getName(Item)==='my-item','lookup');
        const direct=new Item(),created=document.createElement('MY-ITEM');
        for(const item of [direct,created])check(item instanceof Item && item.made && item.localName==='my-item' && item.ownerDocument===document,'creation');
        document.body.append(direct);check(direct.textContent==='Connected item','connected');
        const inert=new Document(),foreign=document.createElementNS('http://www.w3.org/2000/svg','my-item');
        check(!(foreign instanceof Item),'foreign namespace');
        const other=document.implementation.createHTMLDocument().createElement('my-item');
        check(!(other instanceof Item),'inert documents do not upgrade');
        document.body.append(other);check(other instanceof Item && other.textContent==='Connected item','upgraded on adoption');
        const template=document.createElement('template');template.innerHTML='<my-item></my-item>';
        check(!(template.content.firstChild instanceof Item),'template content stays inert');
        document.body.append(document.importNode(template.content,true));check(document.body.lastChild instanceof Item,'imported content is upgraded');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn invalid_definitions_are_rejected_without_registering() {
    let warnings = run(
        "",
        r#"
        const Good=class extends HTMLElement {};
        for(const name of ['plain','Upper-Case','1-x','font-face',''])reject(()=>customElements.define(name,Good),'SyntaxError');
        for(const value of [null,{},()=>{},Math.max])reject(()=>customElements.define('my-bad',value),'TypeError');
        reject(()=>customElements.define('my-bad',Good,{extends:'button'}),'NotSupportedError');
        reject(()=>customElements.define('my-bad',class extends HTMLElement {get connectedCallback(){return 1;}}),'TypeError');
        reject(()=>customElements.define('my-bad',class extends HTMLElement {static get observedAttributes(){throw new RangeError('x');} attributeChangedCallback(){}}),'RangeError');
        check(customElements.get('my-bad')===undefined,'failed definitions leave no entry');
        customElements.define('my-good',Good);
        reject(()=>customElements.define('my-good',class extends HTMLElement {}),'NotSupportedError');
        reject(()=>customElements.define('my-alias',Good),'NotSupportedError');
        reject(()=>CustomElementRegistry.prototype.get.call({},'my-good'),'TypeError');
        reject(()=>new CustomElementRegistry(),'TypeError');
        check(typeof __metisCustomElementsFactory==='undefined','private bootstrap removed');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn failing_page_callbacks_are_reported_and_do_not_break_dom_operations() {
    let warnings = run(
        "<my-broken>Still readable</my-broken><my-noisy></my-noisy>",
        r#"
        customElements.define('my-broken',class extends HTMLElement {constructor(){super();throw new Error('constructor failed');}});
        check(document.querySelector('my-broken').textContent==='Still readable','content survives a failed upgrade');
        check(document.createElement('my-broken') instanceof HTMLUnknownElement,'creation falls back');
        customElements.define('my-early',class extends HTMLElement {constructor(){super();this.setAttribute('a','b');}});
        check(document.createElement('my-early') instanceof HTMLUnknownElement,'attributes are not allowed while creating');
        customElements.define('my-noisy',class extends HTMLElement {connectedCallback(){log.push('in');this.remove();throw new Error('callback failed');} disconnectedCallback(){log.push('out');}});
        same('in,out','a callback may change the tree it was called for');
        check(!document.querySelector('my-noisy'),'removal inside the callback applied');
        "#,
    );
    let text = warnings.join("\n");
    assert!(text.contains("Custom element constructor: "), "{text}");
    assert!(text.contains("constructor failed"), "{text}");
    assert!(
        text.contains("Custom element reaction: ") && text.contains("callback failed"),
        "{text}"
    );
}

#[test]
fn open_shadow_roots_are_separate_connected_trees_with_bounded_ownership() {
    let warnings = run(
        "<x-panel id=panel><i>light</i></x-panel>",
        r#"
        const panel=document.querySelector('x-panel');
        class Panel extends HTMLElement {
          constructor(){super();this.attachShadow({mode:'open'}).innerHTML='<x-inside id="private">inside</x-inside>';}
        }
        customElements.define('x-panel',Panel);
        const root=panel.shadowRoot,child=root.getElementById('private');
        check(root instanceof ShadowRoot && root instanceof DocumentFragment && root.mode==='open' && root.host===panel,'root');
        check(root.parentNode===null && root.isConnected && child.isConnected && !panel.contains(child),'separate parent chain');
        check(child.getRootNode()===root && child.getRootNode({composed:true})===document,'composed root');
        check(panel.innerHTML==='<i>light</i>' && root.innerHTML.includes('inside'),'independent markup');
        check(!document.getElementById('private') && !document.querySelector('x-inside') && root.querySelector('#private')===child,'queries');
        customElements.define('x-inside',class extends HTMLElement {
          connectedCallback(){log.push('in');}
          disconnectedCallback(){log.push('out');}
          adoptedCallback(){log.push('adopt');}
        });
        same('in','upgrade through root');
        reject(()=>panel.attachShadow({mode:'open'}),'NotSupportedError');
        reject(()=>document.createElement('input').attachShadow({mode:'open'}),'NotSupportedError');
        reject(()=>document.createElement('div').attachShadow({mode:'open',slotAssignment:'manual'}),'NotSupportedError');
        reject(()=>document.createElement('span').attachShadow({mode:'bad'}),'TypeError');
        reject(()=>new ShadowRoot(),'TypeError');
        reject(()=>root.cloneNode(true),'NotSupportedError');
        reject(()=>document.importNode(root,true),'NotSupportedError');
        reject(()=>document.adoptNode(root),'HierarchyRequestError');
        reject(()=>child.append(panel),'HierarchyRequestError');
        check(panel.isConnected && child.parentNode===root,'cycle rejected atomically');
        const other=document.implementation.createHTMLDocument();
        other.adoptNode(panel);same('out,adopt','host removal and adoption');
        check(!child.isConnected && root.ownerDocument===other && child.ownerDocument===other,'adopt shadow descendants');
        document.body.append(panel);same('adopt,in','reinsert');
        check(typeof globalThis.__metisShadowFactory==='undefined','private factory');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn shadow_slots_assign_in_order_and_react_to_light_dom_edits() {
    let warnings = run(
        "<div id=host><b slot=n>one</b>txt<i slot=n>two</i><!--ignore--></div>",
        r#"
        const host=document.getElementById('host'),root=host.attachShadow({mode:'open'});
        root.innerHTML='<slot name=n>fallback</slot><slot name=n>second</slot><slot></slot>';
        const [first,second,plain]=root.querySelectorAll('slot');
        const [b,text,i]=host.childNodes;
        check(b.assignedSlot===first && text.assignedSlot===plain && first.assignedElements()[1]===i,'slot order');
        check(!plain.assignedElements().length && plain.assignedNodes().length===1,'only slottable nodes');
        check(!second.assignedNodes().length && second.assignedNodes({flatten:true})[0].data==='second','duplicate fallback');
        b.slot='other';i.removeAttribute('slot');
        check(!b.assignedSlot && i.assignedSlot===plain && first.assignedNodes({flatten:true})[0].data==='fallback','reassign');
        plain.name='other';
        check(!text.assignedSlot && plain.assignedNodes()[0]===b && b.parentNode===host,'rename and preserve parents');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn shadow_events_retarget_at_nested_hosts_and_preserve_slot_targets() {
    let warnings = run(
        "<div id=outer><button>Light</button></div>",
        r#"
        const outer=document.getElementById('outer'),root=outer.attachShadow({mode:'open'});
        root.innerHTML='<section></section><slot></slot>';
        const inner=root.firstChild,nested=inner.attachShadow({mode:'open'});
        nested.innerHTML='<button>Deep</button>';
        const button=nested.firstChild;
        nested.addEventListener('ping',e=>log.push(e.target===button?'deep':'bad'));
        root.addEventListener('ping',e=>log.push(e.target===inner?'middle':'bad'));
        document.addEventListener('ping',e=>log.push(e.target===outer && e.composedPath()[0]===button?'outer':'bad'));
        button.dispatchEvent(new Event('ping',{bubbles:true}));same('deep','private event');
        button.dispatchEvent(new Event('ping',{bubbles:true,composed:true}));same('deep,middle,outer','retarget');
        button.focus();
        check(document.activeElement===outer && root.activeElement===inner && nested.activeElement===button,'nested focus');
        outer.innerHTML='<button>Replacement</button>';
        check(nested.activeElement===button && document.activeElement===outer,'light edits keep shadow focus');
        root.addEventListener('click',e=>log.push(e.target===outer.firstChild && e.composedPath()[1]===root.lastChild?'light':'bad'));
        outer.firstChild.click();same('light','slot path');
        outer.remove();
        check(!nested.activeElement && document.activeElement===document.body,'detach clears focus');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn shadow_projection_preserves_actions_without_global_metadata_or_hidden_light_content() {
    let input = br#"<title>Outer</title><p>Visible</p><x-widget><a slot=main href="/a">Projected</a><a slot=unused href="/unused">Unused</a></x-widget>
      <script>
      const root=document.querySelector('x-widget').attachShadow({mode:'open'});
      root.innerHTML='<title>Inner</title><base href="https://other.invalid/"><link rel=stylesheet href="/shadow.css"><style>p{display:none}</style><form action="/hidden"><input name=secret></form><slot name=main>Missing</slot><slot name=empty>Fallback</slot><button>Shadow action</button><button hidden>Hidden button</button><form hidden>Hidden form</form>';
      const style=document.createElementNS('http://www.w3.org/1999/xhtml','STYLE');
      style.textContent='p{display:none}';root.append(style);
      </script>"#;
    let (html, warnings) = execute(input).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = render_snapshot(&html, 100, &[]);
    let text = page.text();
    assert!(
        text.contains("Visible")
            && text.contains("Projected")
            && text.contains("Fallback")
            && text.contains("Shadow action"),
        "{text}"
    );
    assert!(!text.contains("Unused") && !text.contains("Missing"));
    assert!(!text.contains("Hidden button") && !text.contains("Hidden form"));
    assert_eq!(page.title, "Outer");
    assert!(!page.base_url.contains("other.invalid"));
    assert!(page.resources.is_empty() && page.forms.is_empty());
    assert_eq!(page.links.len(), 2);
    assert_eq!(page.links[0].target, "/a");
    assert!(page.links[1].click_only && page.links[1].node_id.is_some());
}

#[test]
fn shadow_hidden_light_children_still_count_toward_snapshot_depth() {
    let html=br#"<div id=h></div><script>
      const host=document.getElementById('h');host.attachShadow({mode:'open'}).textContent='Visible';
      let item=host;for(let n=0;n<260;n++)item=item.appendChild(document.createElement('div'));
      </script>"#;
    assert!(execute(html).is_err());
}

#[test]
fn shadow_slot_notifications_follow_observers_without_crossing_the_root() {
    let source = br#"<div id=host><span>Label</span></div><p id=log></p><script>
      const host=document.getElementById('host'),root=host.attachShadow({mode:'open'});
      root.innerHTML='<slot></slot>';
      const slot=root.firstChild,log=[];
      new MutationObserver(()=>log.push('mutation')).observe(host,{subtree:true,attributes:true});
      host.addEventListener('slotchange',()=>log.push('escaped'));
      root.addEventListener('slotchange',event=>{
        log.push('slot '+event.target.assignedNodes().length);
        if(log.length===1){
          host.firstChild.slot='other';
          host.firstChild.slot='unmatched';
          if(slot.assignedNodes().length)throw new Error('stale assignment');
        }
        document.getElementById('log').textContent=log.join(',');
      });
      slot.assignedNodes().pop();
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = render_snapshot(&html, 100, &[]).text();
    assert!(
        text.contains("slot 1,mutation,slot 0") && !text.contains("escaped"),
        "{text}"
    );
}

#[test]
fn shadow_css_matches_the_owning_tree_and_inherits_through_projection() {
    let input = br#"<style>
        .private, .box .light, slot > .light { display:none }
        x-card > .light { color:blue }
        x-card { --ink:red }
      </style>
      <p class=local>Outside</p><x-card><b class=light>Slotted</b></x-card><x-other></x-other>
      <script>
        const a=document.querySelector('x-card').attachShadow({mode:'open'});
        a.innerHTML='<style>.local,.outside .private{display:none} .box > .private{color:var(--ink)} .light{display:none} x-card .private {display:none}</style><section class=box><p class=private>Interior</p><p class=local>First hidden</p><slot></slot><x-inner></x-inner></section>';
        a.querySelector('x-inner').attachShadow({mode:'open'}).innerHTML='<p class=local>Nested</p>';
        document.querySelector('x-other').attachShadow({mode:'open'}).innerHTML='<p class=local>Sibling</p>';
      </script>"#;
    let (html, warnings) = execute(input).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = render_snapshot(&html, 100, &[]);
    let text = page.text();
    for value in ["Outside", "Slotted", "Interior", "Nested", "Sibling"] {
        assert!(text.contains(value), "{value}: {text}");
    }
    assert!(!text.contains("First hidden"), "{text}");
    for (label, color) in [("Slotted", "blue"), ("Interior", "red")] {
        assert!(
            page.runs.iter().any(
                |run| page.lines[run.line][run.start..run.end].contains(label)
                    && run.style.color.as_deref() == Some(color)
            ),
            "{:?}",
            page.runs
        );
    }
}

#[test]
fn shadow_styles_obey_media_csp_and_live_edits() {
    let input = br#"<p data-metis-scope="5">Outside</p><div></div><script>
      const root=document.querySelector('div').attachShadow({mode:'open'});
      root.innerHTML='<style nonce="abc" media="(min-width:800px)"></style><p>Inside</p>';
      root.firstChild.sheet.insertRule('p{display:none}');
      setTimeout(()=>root.firstChild.textContent='p{color:blue}',10);
      </script>"#;
    let mut session = Session::new(input, &Default::default()).unwrap();
    let render = |html: &[u8], width, policy: &str| render_snapshot(html, width, &[policy.into()]);
    let before = session.snapshot().unwrap();
    let allow = "style-src 'nonce-abc'";
    assert!(render(&before, 60, allow).text().contains("Inside"));
    let wide = render(&before, 100, allow);
    assert!(
        !wide.text().contains("Inside") && wide.text().contains("Outside"),
        "{}",
        wide.text()
    );
    assert!(render(&before, 100, "style-src 'none'")
        .text()
        .contains("Inside"));
    session.tick(10).unwrap();
    let changed = render(&session.snapshot().unwrap(), 100, allow);
    assert!(
        changed.text().contains("Inside")
            && changed
                .runs
                .iter()
                .any(|r| r.style.color.as_deref() == Some("blue"))
    );
}

#[test]
fn shadow_host_slot_and_part_cross_only_explicit_boundaries() {
    let input=br#"<style>
      x-card::part(label){color:blue}
      x-card::part(secret){display:none}
      .public{color:green}
      .forced{color:green!important}
      .host-wins{display:block}
    </style>
    <x-card class="hot host-wins"><b slot="name">Guest</b><b class="public" slot="name">Public</b><b class="forced" slot="name">Forced</b></x-card>
    <x-cold></x-cold><x-hidden></x-hidden>
    <script>
      const root=document.querySelector('x-card').attachShadow({mode:'open'});
      root.innerHTML='<style>:host{display:none;--ink:red}:host(.hot) > .title{color:var(--ink)} :host(.cold) .title{display:none} slot[name=name]::slotted(b){color:blue} ::slotted(.forced){color:red!important} ::slotted(.fallback){display:none} button{color:red}</style><p class="title">Heading</p><section><p class="title">Deep</p></section><button part="button label">Button</button><slot name="name"></slot><slot><b class="fallback">Fallback</b></slot><x-deep></x-deep>';
      root.querySelector('x-deep').attachShadow({mode:'open'}).innerHTML='<b part=secret>Private</b>';
      document.querySelector('x-cold').attachShadow({mode:'open'}).innerHTML='<style>:host(.hot){display:none} ::slotted(b){display:none}</style><b part="secret">Other</b>';
      document.querySelector('x-hidden').attachShadow({mode:'open'}).innerHTML='<style>:host{display:none}</style>Hidden';
    </script>"#;
    let (html, warnings) = execute(input).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let page = render_snapshot(&html, 100, &[]);
    let text = page.text();
    for label in [
        "Heading", "Deep", "Button", "Guest", "Public", "Forced", "Fallback", "Private", "Other",
    ] {
        assert!(text.contains(label), "{label}: {text}");
    }
    assert!(!text.contains("Hidden"));
    let color = |label: &str| {
        page.runs
            .iter()
            .find(|r| page.lines[r.line][r.start..r.end].contains(label))
            .and_then(|r| r.style.color.as_deref())
    };
    for (label, expected) in [
        ("Heading", "red"),
        ("Button", "blue"),
        ("Guest", "blue"),
        ("Public", "green"),
        ("Forced", "red"),
    ] {
        assert_eq!(
            color(label),
            Some(expected),
            "{label} {text} {:?}",
            page.runs
        );
    }
    assert_eq!(color("Deep"), None);
}

#[test]
fn shadow_selector_restrictions_and_encapsulation_order_survive_reassignment() {
    let input=br#"<style>x-box::part(ok){color:blue!important} x-box::part(bad name){display:none}</style>
        <x-box><span slot="a">Move</span></x-box><script>
        const box=document.querySelector('x-box');
        const root=box.attachShadow({mode:'open'});
        root.innerHTML='<style>slot[name=a]::slotted(span){display:none} ::slotted(span,em){display:none} ::slotted(div span){display:none} :host-context(body){display:none} b{color:red!important}</style><slot name=a></slot><slot name=b></slot><b part="ok bad name">Part</b>';
        setTimeout(()=>box.firstChild.slot='b',1);
        </script>"#;
    let mut vm = Session::new(input, &Default::default()).unwrap();
    let page = render_snapshot(&vm.snapshot().unwrap(), 80, &[]);
    assert!(!page.text().contains("Move"));
    assert!(page.text().contains("Part"));
    assert!(page
        .runs
        .iter()
        .any(|r| r.style.color.as_deref() == Some("red")));
    vm.tick(5).unwrap();
    assert!(render_snapshot(&vm.snapshot().unwrap(), 80, &[])
        .text()
        .contains("Move"));
}

#[test]
fn a_closed_shadow_tree_is_drawn_and_kept_from_the_page() {
    let warnings = run(
        "<div id=host><b id=light>light</b></div><div id=field></div><div id=twin></div>",
        r#"
        const host=document.getElementById('host'),light=document.getElementById('light');
        const root=host.attachShadow({mode:'closed'});
        root.innerHTML='<p id=in>inside</p><slot></slot>';
        const inner=root.getElementById('in'),slot=root.querySelector('slot');
        check(root.mode==='closed' && host.shadowRoot===null && root.host===host,'not handed out');
        check(light.assignedSlot===null && slot.assignedNodes()[0]===light,'nor is its slot');
        let outside,within,target;
        host.addEventListener('ping',event=>{outside=event.composedPath();target=event.target;});
        root.addEventListener('ping',event=>{within=event.composedPath();});
        inner.dispatchEvent(new Event('ping',{bubbles:true,composed:true}));
        check(target===host && outside[0]===host && !outside.includes(inner) && !outside.includes(root) && outside.includes(document) && outside.includes(window),'path outside');
        check(within[0]===inner && within.includes(root) && within.includes(host),'path inside');
        let onLight;light.addEventListener('ping',event=>{onLight=event.composedPath();});
        light.dispatchEvent(new Event('ping',{bubbles:true,composed:true}));
        check(onLight[0]===light && !onLight.includes(slot) && onLight.includes(host),'slotted path');
        const field=document.getElementById('field'),open=field.attachShadow({mode:'open',delegatesFocus:true});
        open.innerHTML='<i>label</i><input id=a><input id=b>';
        check(open.delegatesFocus && !open.clonable,'settings');
        field.focus();check(open.activeElement===open.getElementById('a') && document.activeElement===field,'focus goes inside');
        open.getElementById('b').focus();field.focus();check(open.activeElement===open.getElementById('b'),'and stays where it is');
        const twin=document.getElementById('twin');
        twin.attachShadow({mode:'open',clonable:true}).innerHTML='<em>copied</em>';
        const copy=twin.cloneNode(false);
        check(copy.shadowRoot!==twin.shadowRoot && copy.shadowRoot.innerHTML==='<em>copied</em>' && copy.shadowRoot.clonable,'clonable');
        check(field.cloneNode(true).shadowRoot===null,'others are not copied');
        "#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn markup_can_bring_its_own_shadow_trees() {
    let page = "<!doctype html><x-card id=card><template shadowrootmode=open shadowrootdelegatesfocus><style>.t{display:none}</style><h2>Card title</h2><p class=t>Hidden inside</p><slot></slot></template><b class=t>Light text</b></x-card>\
        <x-old id=old><template shadowrootmode=open><i>server copy</i></template></x-old>\
        <img id=image><section id=twice><template shadowrootmode=closed>First tree</template><template shadowrootmode=open>second stays inert</template></section>\
        <template id=plain shadowrootmode=wrong>Not a mode</template><script>\
        const say=(value,what)=>{if(!value)throw new Error(what)};\
        const card=document.getElementById('card'),old=document.getElementById('old');\
        say(card.shadowRoot.querySelector('h2') && !card.querySelector('template') && card.shadowRoot.delegatesFocus && card.children.length===1,'root from markup');\
        customElements.define('x-old',class extends HTMLElement{constructor(){super();say(this.shadowRoot.textContent==='server copy','ready before');\
          const root=this.attachShadow({mode:'open'});say(root===this.shadowRoot && root.childNodes.length===0,'taken over');root.innerHTML='<u>Client copy</u>';}});\
        let refused='';try{old.attachShadow({mode:'open'})}catch(error){refused=error.name}say(refused==='NotSupportedError','only once');\
        const twice=document.getElementById('twice');say(twice.shadowRoot===null && twice.querySelector('template').content.textContent==='second stays inert','first one counts');\
        say(document.getElementById('plain').content.textContent==='Not a mode','unknown mode');\
        const made=document.createElement('div');made.innerHTML='<x-late><template shadowrootmode=open>late</template></x-late>';say(made.firstChild.shadowRoot===null,'not from innerHTML');\
        </script>";
    let (html, warnings) = execute(page.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = render_snapshot(&html, 80, &[]).text();
    for shown in ["Card title", "Light text", "Client copy", "First tree"] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    for hidden in ["Hidden inside", "server copy", "stays inert", "Not a mode"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
}
