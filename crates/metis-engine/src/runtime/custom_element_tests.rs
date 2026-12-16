use super::*;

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
