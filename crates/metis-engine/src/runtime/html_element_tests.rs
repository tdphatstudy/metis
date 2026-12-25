use super::*;

#[test]
fn form_data_supports_ordered_text_entries_and_branded_receivers() {
    verify(
        "<form id='form'></form>",
        r#"
        const data=new FormData();
        data.append('name','first');
        data.append('name','second');
        data.append('other',42);
        check(data.get('name')==='first' && data.getAll('name').join(',')==='first,second','duplicate fields');
        data.set('name','changed');
        check(JSON.stringify([...data])==='[["name","changed"],["other","42"]]','replacement order');
        const seen=[];
        data.forEach(function(value,key,source){check(source===data && this===seen,'callback arguments');this.push(key+'='+value);},seen);
        check(seen.join(',')==='name=changed,other=42','iteration');
        data.delete('other','ignored');
        check(!data.has('other') && data.get('not present')===null,'deletion and missing values');
        reject(()=>data.append('missing'),'TypeError');
        reject(()=>data.append('file','text','name.txt'),'TypeError');
        reject(()=>FormData.prototype.get.call({},'name'),'TypeError');
        reject(()=>new FormData(document.body),'TypeError');
        "#,
    );
}

#[test]
fn form_data_snapshots_successful_controls_in_tree_order() {
    verify(
        r#"<input form=f name=q value=before><form id=f>
            <input name=q value=old><input name=empty readonly>
            <input type=hidden name=c value=hidden><input type=checkbox checked name=c>
            <input type=checkbox name=c value=off><input type=radio name=r checked value=yes>
            <select name=m multiple><option selected>  Hello   world </option><option selected disabled>no</option>
              <optgroup disabled><option selected>no</option></optgroup><option value=b>b</option></select>
            <select name=one><option disabled>no</option><option>first</option></select>
            <textarea name=notes>initial</textarea>
            <fieldset disabled><legend><input name=legend value=ok></legend><legend><input name=no></legend><input name=no></fieldset>
            <datalist><input name=no></datalist><input disabled name=no><input form=other name=no>
            <button name=action value=send>Send</button><input type=reset name=no>
          </form><input form=f name=q value=after>"#,
        r#"
        const f=document.getElementById('f');
        f.querySelector('input').value='new';
        f.querySelector('textarea').value='edited';
        f.querySelector('option[value=b]').selected=true;
        const data=new FormData(f);
        check(new URLSearchParams(data).toString()==='q=before&q=new&empty=&c=hidden&c=on&r=yes&m=Hello+world&m=b&one=first&notes=edited&legend=ok&q=after','entry list '+JSON.stringify([...data]));
        f.querySelector('input').value='later';
        check(data.getAll('q')[1]==='new' && new FormData(f).getAll('q')[1]==='later','snapshot');
        "#,
    );
}

#[test]
fn form_data_respects_submitter_ownership_and_listener_changes() {
    verify(
        r#"<form id=f><button name=op value=save>Save</button><input type=image name=pos>
          <button type=button>Other</button></form><form id=g><input type=submit></form>"#,
        r#"
        const f=document.getElementById('f'),button=f.querySelector('button');
        reject(()=>new FormData(f,document.querySelector('#g input')),'NotFoundError');
        reject(()=>new FormData(f,f.querySelector('button[type=button]')),'TypeError');
        reject(()=>new FormData(f,{}),'TypeError');
        check(new FormData(f,f.querySelector('input')).get('pos.x')==='0','image coordinates');
        let retained,submitted;
        f.addEventListener('formdata',event=>{
          check(event instanceof FormDataEvent && event.bubbles && !event.cancelable,'formdata event');
          reject(()=>new FormData(f),'InvalidStateError');
          retained=event.formData;
          retained.append('listener','ok');
        });
        f.addEventListener('submit',event=>{
          event.preventDefault();
          check(event instanceof SubmitEvent && event.submitter===button,'submit event');
          submitted=new FormData(event.target,event.submitter);
        });
        button.click();
        retained.set('listener','late');
        check(submitted.get('op')==='save' && submitted.get('listener')==='ok','event data');
        check(!new FormData(f).has('op'),'no implicit button');
        const detached=document.createElement('form'),input=document.createElement('input');
        input.type='file';input.name='attachment';detached.appendChild(input);
        reject(()=>new FormData(detached),'TypeError');
        input.disabled=true;
        check(!new FormData(detached).has('attachment'),'recover after rejected file');
        "#,
    );
}

#[test]
fn form_data_tracks_single_selection_and_missing_values() {
    verify(
        "<form><select name=s><option> A  B </option><option selected value=c>C</option></select></form>",
        r#"
        const f=document.querySelector('form'),select=f.querySelector('select');
        const [first,second]=select.querySelectorAll('option');
        first.selected=true;
        check(!second.selected && first.selected && select.value==='A B','single selection');
        check(new FormData(f).get('s')==='A B','option text');
        select.value='missing';
        check(!new FormData(f).has('s') && select.value==='','no matching option');
        select.value='c';
        check(new FormData(f).get('s')==='c' && second.selected,'selection restored');
        "#,
    );
}

fn verify(fixture: &str, script: &str) {
    let html = format!("{fixture}<p id='result'>Element pending</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};const reject=(callback,name)=>{{try{{callback();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}document.getElementById('result').textContent='Element behavior verified';</script>");
    let (html, warnings) = execute(html.as_bytes()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 110)
        .unwrap()
        .text()
        .contains("Element behavior verified"));
}

#[test]
fn parsed_created_fragment_cloned_and_imported_nodes_keep_specific_html_interfaces() {
    verify("<div id='source'><h2>Heading</h2><span>Text</span></div><table><tr><td id='cell'>Cell</td></tr></table>",r#"
      const source=document.getElementById('source');
      check(source instanceof HTMLDivElement && source instanceof HTMLElement && source instanceof Element && !(source instanceof HTMLSpanElement),'specific hierarchy');
      check(source.firstChild instanceof HTMLHeadingElement && source.lastChild instanceof HTMLSpanElement && document.getElementById('cell') instanceof HTMLTableCellElement,'parsed classes');
      check(document.documentElement instanceof HTMLHtmlElement && document.head instanceof HTMLHeadElement && document.body instanceof HTMLBodyElement,'document structure classes');
      const types=[['a',HTMLAnchorElement],['input',HTMLInputElement],['button',HTMLButtonElement],['p',HTMLParagraphElement],['textarea',HTMLTextAreaElement],['link',HTMLLinkElement],['style',HTMLStyleElement],['img',HTMLImageElement],['canvas',HTMLCanvasElement],['select',HTMLSelectElement],['option',HTMLOptionElement],['iframe',HTMLIFrameElement],['form',HTMLFormElement],['thead',HTMLTableSectionElement],['colgroup',HTMLTableColElement],['q',HTMLQuoteElement]];
      for(const [tag,Type] of types){const node=document.createElement(tag);check(Object.getPrototypeOf(node)===Type.prototype && node instanceof HTMLElement && Object.prototype.toString.call(node)==='[object '+Type.name+']','created '+tag);reject(()=>new Type(),'TypeError');}
      const video=document.createElement('video'),audio=document.createElement('audio');check(video instanceof HTMLVideoElement && audio instanceof HTMLAudioElement && video instanceof HTMLMediaElement && audio instanceof HTMLMediaElement,'media inheritance');
      const clone=source.cloneNode(true),other=document.implementation.createHTMLDocument(),copy=other.importNode(source,true);
      check(clone instanceof HTMLDivElement && copy instanceof HTMLDivElement && copy.firstChild instanceof HTMLHeadingElement,'clone/import interfaces');
      source.innerHTML='<p><button>Parsed action</button></p><template><span>Inert</span></template>';
      check(source.firstChild instanceof HTMLParagraphElement && source.querySelector('button') instanceof HTMLButtonElement && source.lastChild.content.firstChild instanceof HTMLSpanElement,'live fragment interfaces');
      const original=HTMLDivElement,parent=Object.getPrototypeOf(original);let calls=0;
      try{Object.setPrototypeOf(original,()=>{calls++;throw new Error('Public constructor used');});globalThis.HTMLDivElement=()=>{calls++;throw new Error('Global constructor used');};check(document.createElement('div') instanceof original && clone.cloneNode() instanceof original && document.importNode(clone,true) instanceof original,'private element allocation');reject(()=>new original(),'TypeError');}finally{Object.setPrototypeOf(original,parent);globalThis.HTMLDivElement=original;}
      check(calls===0,'mutable public constructors do not intercept private allocation');
      check(typeof __metisHTMLElementFactory==='undefined','private bootstrap removed');
    "#);
}

#[test]
fn interface_selection_handles_unknown_custom_obsolete_and_namespaced_element_names() {
    verify(
        "<a.b_card-one id='custom-name'>Custom classification</a.b_card-one>",
        r#"
      for(const name of ['unknown','applet','bgsound','blink','isindex','keygen','multicol','nextid','spacer','font-face','annotation-xml'])check(document.createElement(name) instanceof HTMLUnknownElement,'unknown '+name);
      for(const name of ['section','article','abbr','basefont','noembed','plaintext','search','my-card'])check(Object.getPrototypeOf(document.createElement(name))===HTMLElement.prototype,'generic/custom '+name);
      const parsed=document.getElementById('custom-name');check(Object.getPrototypeOf(parsed)===HTMLElement.prototype,'valid parsed custom-name grammar');parsed.remove();
      const dotted=document.createElement('a.b_card-one');check(dotted.localName==='a.b_card-one','dotted names are valid DOM names');reject(()=>document.body.append(dotted),'NotSupportedError');
      check(document.createElement('xmp') instanceof HTMLPreElement && document.createElement('listing') instanceof HTMLPreElement,'obsolete aliases');
      const xml=new Document(),ns='http://www.w3.org/1999/xhtml';
      check(xml.createElement('div') instanceof Element && !(xml.createElement('div') instanceof HTMLElement),'XML default namespace');
      check(xml.createElementNS(ns,'x:div') instanceof HTMLDivElement && xml.createElementNS(ns,'DIV') instanceof HTMLUnknownElement,'exact local names in XML');
      check(!(document.createElementNS('http://www.w3.org/2000/svg','div') instanceof HTMLDivElement) && !(document.createElementNS('urn:test','div') instanceof HTMLElement),'foreign interfaces');
      const node=xml.createElementNS(ns,'div');document.body.append(node);check(node instanceof HTMLDivElement && node.ownerDocument===document,'adoption retains actual interface');
      reject(()=>new HTMLUnknownElement(),'TypeError');reject(()=>new HTMLMediaElement(),'TypeError');
    "#,
    );
}

#[test]
fn reflected_html_attributes_update_real_dom_mutations_and_validate_private_receivers() {
    verify(
        "",
        r#"
      const div=document.createElement('div'),input=document.createElement('input'),form=document.createElement('form'),label=document.createElement('label'),video=document.createElement('video');
      const observer=new MutationObserver(()=>{});observer.observe(div,{attributes:true,attributeOldValue:true});
      check(!div.hasAttributes() && div.getAttributeNames().length===0,'new element attributes empty');
      div.title='Tiếng Việt 日本語';div.lang='vi';div.align=123;div.accessKey='m';check(div.getAttribute('title')===div.title && div.getAttribute('lang')==='vi' && div.getAttribute('align')==='123' && div.getAttribute('accesskey')==='m','DOMString reflection');
      check(observer.takeRecords().length===4,'real attribute mutations');div.setAttribute('title','Changed');check(div.title==='Changed','attribute changes reflect back');
      const names=div.getAttributeNames();check(div.hasAttributes() && names.join(',')==='title,lang,align,accesskey','attribute names and insertion order');names.push('fake');check(div.getAttributeNames().length===4 && !div.hasAttribute('fake'),'fresh attribute-name sequence');
      const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');svg.setAttribute('viewBox','0 0 1 1');check(svg.hasAttributes() && svg.getAttributeNames()[0]==='viewBox','foreign attribute spelling');
      for(const method of [Element.prototype.hasAttributes,Element.prototype.getAttributeNames])for(const receiver of [{},document,document.createTextNode('text')])reject(()=>method.call(receiver),'TypeError');
      input.disabled=true;input.required='yes';input.readOnly=true;input.defaultChecked=true;check(input.hasAttribute('disabled') && input.hasAttribute('required') && input.hasAttribute('readonly') && input.hasAttribute('checked'),'boolean content attributes');
      input.disabled=false;check(!input.hasAttribute('disabled') && !input.disabled,'boolean removal');form.acceptCharset='UTF-8';form.noValidate=true;label.htmlFor='field';video.defaultMuted=true;
      check(form.getAttribute('accept-charset')==='UTF-8' && form.hasAttribute('novalidate') && label.getAttribute('for')==='field' && video.hasAttribute('muted'),'attribute aliases');
      const getter=Object.getOwnPropertyDescriptor(HTMLDivElement.prototype,'align').get,setter=Object.getOwnPropertyDescriptor(HTMLDivElement.prototype,'align').set;
      for(const fake of [{},Object.create(HTMLDivElement.prototype),input,document.createElementNS('urn:test','div')])reject(()=>getter.call(fake),'TypeError');
      input.tag='div';Object.setPrototypeOf(input,HTMLDivElement.prototype);reject(()=>getter.call(input),'TypeError');
      reject(()=>setter.call(div,Symbol()),'TypeError');check(div.align==='123','failed coercion preserves attribute');
      const old=Node.prototype.getAttribute;Node.prototype.getAttribute=()=>{throw new Error('Public method interception');};try{check(div.title==='Changed','internal attribute access');}finally{Node.prototype.getAttribute=old;}
    "#,
    );
}

#[test]
fn title_script_anchor_and_body_text_have_distinct_live_semantics_without_snapshot_duplication() {
    verify(
        "<title>Initial title</title><p id='content'>Visible</p>",
        r#"
      const title=document.querySelector('title');check(title instanceof HTMLTitleElement && title.text==='Initial title','parsed title text');title.text='New title';check(document.title==='New title' && title.firstChild instanceof Text,'title writes real children');
      const nested=document.createElement('b');nested.textContent='Nested';title.append(nested,' tail');check(title.text==='New title tail' && title.textContent==='New titleNested tail','title uses child text');
      document.body.text='red';check(document.body.getAttribute('text')==='red' && document.body.textContent.includes('Visible'),'body text reflects color without replacing children');
      const anchor=document.createElement('a');anchor.append('Link ',nested);check(anchor.text==='Link Nested','anchor uses descendant text');anchor.text='<Literal &>';check(anchor.children.length===0 && anchor.textContent==='<Literal &>','anchor setter uses text nodes');
      const script=document.createElement('script');script.text='globalThis.unexpectedScript=1';script.append(nested);document.body.append(script);check(script.text==='globalThis.unexpectedScript=1' && unexpectedScript===1,'an added script runs its own text without element descendants');
      const clone=script.cloneNode(true);check(clone.text===script.text && clone.childNodes.length===2,'script clone has no duplicated text');
      check(!Object.hasOwn(script,'text') && !Object.hasOwn(title,'text') && !Object.hasOwn(document.body,'text'),'raw node storage does not shadow HTML IDL properties');
      title.text=null;check(title.text==='null','DOMString null conversion');
    "#,
    );
}

#[test]
fn hidden_property_converts_values_and_changes_rendered_visibility_without_resetting_nodes() {
    let html=br#"<button id='action'>Toggle</button><div id='panel' hidden><p>Revealed content</p></div><script>const panel=document.getElementById('panel');document.getElementById('action').addEventListener('click',()=>panel.hidden=!panel.hidden);</script>"#;
    let mut session = Session::new(html, &Default::default()).unwrap();
    let render = |s: &Session| {
        crate::engine::render(&s.snapshot().unwrap(), 80)
            .unwrap()
            .text()
    };
    assert!(!render(&session).contains("Revealed content"));
    let snapshot = session.snapshot().unwrap();
    let parsed = Html::parse_document(std::str::from_utf8(&snapshot).unwrap());
    let target = parsed
        .select(&Selector::parse("#action").unwrap())
        .next()
        .unwrap()
        .value()
        .attr("data-metis-node-id")
        .unwrap()
        .parse()
        .unwrap();
    session.event(target, "click", None).unwrap();
    assert!(render(&session).contains("Revealed content"));
    session.event(target, "click", None).unwrap();
    assert!(!render(&session).contains("Revealed content"));
    verify(
        "",
        r#"
      const div=document.createElement('div');
      for(const value of [false,'',null,undefined,0,-0,NaN]){div.hidden=true;div.hidden=value;check(!div.hidden && !div.hasAttribute('hidden'),'false hidden conversion');}
      for(const value of [true,'false',1,-1,Infinity,{},0n]){div.hidden=value;check(div.hidden===true && div.getAttribute('hidden')==='','true hidden conversion');}
      div.hidden='UNTIL-FOUND';check(div.hidden==='until-found' && div.getAttribute('hidden')==='until-found','until-found token');
      reject(()=>{div.hidden=Symbol();},'TypeError');check(div.hidden==='until-found','failed union conversion preserves state');
    "#,
    );
}

#[test]
fn image_constructor_builds_real_detached_nodes_with_dimensions() {
    verify(
        "<img id='parsed' width='  +42px' height='-9' alt='Parsed image'>",
        r#"
        const image=new Image(14,8);
        check(image instanceof Image && image instanceof HTMLImageElement && Image.prototype===HTMLImageElement.prototype,'image interfaces');
        check(image.ownerDocument===document && !image.isConnected && image.parentNode===null,'detached owner');
        check(image.width===14 && image.height===8 && image.getAttribute('width')==='14','constructor dimensions');
        const parsed=document.getElementById('parsed');
        check(parsed.width===42 && parsed.height===0,'dimension parsing');
        image.height=9.5;
        check(image.height===9 && image.getAttribute('height')==='9','unsigned integer reflection');
        reject(()=>{image.width=Symbol();},'TypeError');
        check(image.width===14,'failed conversion preserves attribute');
        const empty=new Image(undefined,0);
        check(!empty.hasAttribute('width') && empty.getAttribute('height')==='0','optional dimensions');
        class CustomImage extends Image {}
        check(new CustomImage(2) instanceof CustomImage,'subclass');
        reject(()=>Image(),'TypeError');
        reject(()=>Object.getOwnPropertyDescriptor(Image.prototype,'width').get.call({}),'TypeError');
        reject(()=>new Image(3,Symbol()),'TypeError');
        image.src='https://example.com/image.png';
        check(image.getAttribute('src')===image.src && !image.isConnected,'source reflection on detached image');
        image.alt='Constructed image';document.body.append(image);
        check(image.isConnected && image.cloneNode().getAttribute('width')==='14','ordinary DOM insertion and clone');
        "#,
    );
}

#[test]
fn canvas_color_sampling_draws_real_bounded_pixels() {
    verify(
        "<canvas id='parsed' width='2' height='2'></canvas>",
        r#"
        const canvas=document.getElementById('parsed'),context=canvas.getContext('2d');
        const sample=(x=0,y=0)=>Array.from(context.getImageData(x,y,1,1).data).join(',');
        check(context===canvas.getContext('2d') && context.canvas===canvas && context instanceof CanvasRenderingContext2D,'context identity');
        check(canvas.getContext('webgl')===null && sample()==='0,0,0,0','blank canvas');
        context.fillStyle='rebeccapurple';check(context.fillStyle==='#663399','named color serialization');
        context.fillStyle='bad';check(context.fillStyle==='#663399','invalid style preserves color');
        context.fillRect(0,0,2,1);check(sample()==='102,51,153,255' && sample(0,1)==='0,0,0,0','fill and clipping');
        context.fillStyle='rgba(255, 0, 0, 0.5)';context.fillRect(1,1,1,1);
        check(sample(1,1)==='255,0,0,128','alpha');
        context.fillStyle='#0000ff';context.fillRect(1.5,1,1,1);
        check(sample(1,1)==='85,0,170,192','fractional source-over');
        context.clearRect(2,2,-1,-1);check(sample(1,1)==='0,0,0,0','clear with negative size');
        check(sample(-1,-1)==='0,0,0,0','out of bounds transparent');
        canvas.setAttribute('width','2');
        check(canvas.getContext('2d')===context && sample()==='0,0,0,0' && context.fillStyle==='#000000','reset equal dimensions');
        context.fillStyle='hsl(0.5turn 100% 50%)';check(context.fillStyle==='#00ffff','hsl parsing');
        canvas.width=1000000;
        reject(()=>context.fillRect(0,0,1,1),'QuotaExceededError');
        reject(()=>context.getImageData(0,0,10000,10000),'QuotaExceededError');
        reject(()=>context.getImageData(0,0,0,1),'IndexSizeError');
        reject(()=>CanvasRenderingContext2D.prototype.fillRect.call({},0,0,1,1),'TypeError');
        canvas.removeAttribute('width');check(canvas.width===300,'default restored');
        context.fillRect(0,0,1,1);check(sample()==='0,0,0,255','recovery after limit');
        "#,
    );
}

#[test]
fn canvas_drawing_calls_a_page_makes_do_not_stop_it() {
    verify(
        "<canvas id='c' width='4' height='4'></canvas>",
        r#"
        const canvas=document.getElementById('c'),context=canvas.getContext('2d');
        const sample=(x,y)=>Array.from(context.getImageData(x,y,1,1).data).join(',');
        // A code or chart component: paths, text, pictures and gradients are accepted.
        context.save();context.beginPath();context.moveTo(0,0);context.lineTo(4,4);context.arc(2,2,1,0,7);
        context.fill(new Path2D('M0 0h1v1z'));context.stroke();context.clip();context.drawImage(canvas,0,0);
        context.fillText('hi',0,0);context.lineWidth=3;context.font='20px serif';context.restore();
        check(context.lineWidth===1 && context.font==='10px sans-serif','state restored');
        check(context.measureText('abcd').width===22,'text has a width');
        const gradient=context.createLinearGradient(0,0,1,1);gradient.addColorStop(0,'red');
        context.fillStyle=gradient;check(context.fillStyle===gradient,'gradient kept');
        context.fillRect(0,0,4,4);check(sample(0,0)==='0,0,0,0','a gradient is not drawn');
        reject(()=>gradient.addColorStop(2,'red'),'IndexSizeError');
        // Scale and translation move what is drawn.
        context.fillStyle='#ff0000';context.translate(1,1);context.scale(2,2);context.fillRect(0,0,1,1);
        check(sample(0,0)==='0,0,0,0' && sample(1,1)==='255,0,0,255' && sample(2,2)==='255,0,0,255' && sample(3,3)==='0,0,0,0','scaled rectangle');
        context.resetTransform();context.clearRect(0,0,4,4);context.rotate(1);context.fillRect(0,0,4,4);
        check(sample(2,2)==='0,0,0,0','a turned rectangle is not drawn');
        const image=context.createImageData(1,1);image.data.set([1,2,3,255]);context.putImageData(image,3,0);
        check(sample(3,0)==='1,2,3,255','image data is drawn');
        check(canvas.toDataURL()==='data:,','never encoded');
        for(let i=0;i<10000;i++)context.save();
        reject(()=>context.createImageData(10000,10000),'QuotaExceededError');
        reject(()=>CanvasRenderingContext2D.prototype.beginPath.call({}),'TypeError');
        "#,
    );
}

#[test]
fn dataset_reflects_data_attributes_and_feeds_dom_selectors() {
    verify(
        "<div id='player' data-video-id='one'></div>",
        r#"
        const element=document.getElementById('player'),data=element.dataset;
        check(data===element.dataset && data instanceof DOMStringMap && data.videoId==='one','live dataset identity');
        data.version=3;
        check(element.getAttribute('data-version')==='3' && document.querySelector('[data-version="3"]')===element,'write reaches DOM');
        element.setAttribute('data-video-id','two');
        check(data.videoId==='two' && Object.keys(data).join(',')==='videoId,version','attribute changes and enumeration');
        delete data.version;
        check(!('version' in data) && !element.hasAttribute('data-version'),'dataset deletion');
        reject(()=>{data['invalid-name']='x'},'SyntaxError');
        reject(()=>new DOMStringMap(),'TypeError');
        "#,
    );
}

#[test]
fn audio_constructor_builds_detached_media_with_reflected_source() {
    verify(
        "",
        r#"
      const bare=new Audio(), audio=new Audio('/sound.ogg');
      check(bare instanceof HTMLAudioElement && bare instanceof Audio &&
            bare instanceof HTMLMediaElement && bare.ownerDocument===document &&
            !bare.isConnected && bare.src==='' && bare.preload==='auto','detached audio defaults');
      check(audio.getAttribute('src')==='/sound.ogg' &&
            audio.src==='https://metis.invalid/sound.ogg','source URL reflection');
      class CustomAudio extends Audio {}
      check(new CustomAudio() instanceof CustomAudio,'derived constructor');
      reject(()=>Audio(),'TypeError');
      reject(()=>new Audio(Symbol()),'TypeError');
    "#,
    );
}

#[test]
fn media_capability_probe_returns_a_negative_result_without_throwing() {
    verify(
        "<video id='video'></video>",
        r#"
        const video=document.getElementById('video'), audio=new Audio();
        check(video.canPlayType('video/mp4; codecs="avc1.42E01E"')==='', 'element decoding unavailable');
        let conversions=0;
        check(audio.canPlayType({toString(){conversions++;return 'audio/webm';}})==='' &&
          conversions===1, 'coerce required DOMString');
        check(video.canPlayType('application/octet-stream')==='', 'generic binary format');
        reject(()=>video.canPlayType(),'TypeError');
        reject(()=>video.canPlayType(Symbol()),'TypeError');
        reject(()=>video.canPlayType.call(document.body,'video/mp4'),'TypeError');
        "#,
    );
}

#[test]
fn media_playback_refuses_script_control_without_network_or_player_side_effects() {
    let html=br#"<video muted src="/movie.webm"></video><p id=r>waiting</p><script>
        const v=document.querySelector('video'),a=new Audio('/tune.ogg');
        let changes=0;
        v.addEventListener('volumechange',()=>changes++);
        if(!v.paused || v.ended || v.seeking || !Number.isNaN(v.duration) || v.videoHeight!==0 || v.videoWidth!==0 ||
            !v.muted || a.muted || v.volume!==1 || v.pause()!==undefined)throw Error('initial state');
        v.muted=false;v.volume=0.5;v.volume=0.5;
        if(!v.defaultMuted || v.muted || v.volume!==0.5 || a.volume!==1)throw Error('mixing state');
        const fail=promise=>promise.then(()=>'played',error=>error.name);
        Promise.all([fail(v.play()),fail(a.play()),fail(a.play.call(document.body))]).then(out=>{
           document.getElementById('r').textContent=out.join(',')+':'+changes+':'+v.paused;
        });
        </script>"#;
    let (out, warnings, requests) =
        super::tests::execute_with_broker(html, &BTreeMap::new(), &BTreeMap::new());
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(requests.is_empty(), "{requests:?}");
    assert!(
        out.contains("NotSupportedError,NotSupportedError,TypeError:2:true"),
        "{out}"
    );
    verify(
        "",
        r#"
        const media = new Audio();
        reject(()=>media.pause.call(document.body),'TypeError');
        reject(()=>{media.volume=Infinity;},'TypeError');
        reject(()=>{media.volume=-1;},'IndexSizeError');
        reject(()=>{media.volume=1.1;},'IndexSizeError');
        check(media.volume===1,'invalid volume leaves the value unchanged');
    "#,
    );
}

#[test]
fn geometry_apis_answer_with_an_empty_box_instead_of_throwing() {
    // Polymer/YouTube measure elements while handling events; a missing
    // getBoundingClientRect aborted their property effects.
    verify(
        "<div id='box'>text</div><svg id='vector'></svg>",
        r#"
        const box=document.getElementById('box');
        const rect=box.getBoundingClientRect();
        check(rect instanceof DOMRect && rect instanceof DOMRectReadOnly,'rect interface');
        check(rect.top===0 && rect.left===0 && rect.right===0 && rect.bottom===0 && rect.width===0 && rect.height===0,'empty rect');
        check(JSON.stringify(rect)==='{"x":0,"y":0,"width":0,"height":0,"top":0,"right":0,"bottom":0,"left":0}','rect json');
        rect.width=-4; rect.x=10;
        check(rect.left===6 && rect.right===10,'DOMRect normalizes negative sizes');
        check(box.getBoundingClientRect()!==box.getBoundingClientRect() && box.getBoundingClientRect().width===0,'fresh rect per call');
        check(Array.isArray(box.getClientRects()) && box.getClientRects().length===0,'no client rects');
        check(box.offsetWidth===0 && box.offsetHeight===0 && box.offsetTop===0 && box.offsetLeft===0 && box.offsetParent===null,'offset box');
        check(box.clientWidth===0 && box.clientHeight===0 && box.scrollWidth===0 && box.scrollHeight===0,'client and scroll size');
        box.scrollTop=50; box.scrollLeft=5;
        check(box.scrollTop===0 && box.scrollLeft===0,'scroll offsets stay zero');
        box.scrollIntoView({block:'center'}); box.scrollTo(0,10); box.scrollBy(1,1);
        check(document.getElementById('vector').getBoundingClientRect().height===0,'SVG elements measure too');
        check(window.scrollX===0 && window.pageYOffset===0,'window offsets');
        scrollTo(0,100); window.scrollBy(0,5);
        check(new DOMRect(1,2,3,4).bottom===6 && DOMRectReadOnly.fromRect({x:1,width:2}).right===3,'rect constructors');
        reject(()=>Element.prototype.getBoundingClientRect.call({}),'TypeError');
        reject(()=>Object.getOwnPropertyDescriptor(Element.prototype,'clientWidth').get.call({}),'TypeError');
        "#,
    );
}

#[test]
fn disclosure_activation_uses_the_first_direct_summary_and_respects_cancellation() {
    verify(
        "<details id='outer'><details><summary>Nested</summary></details><summary id='first'>More</summary><summary id='extra'>Extra</summary></details>",
        r#"
        const outer=document.getElementById('outer'),first=document.getElementById('first');
        first.click();check(outer.open,'first direct summary opens its details');
        document.getElementById('extra').click();check(outer.open,'second summary has no action');
        first.addEventListener('click',e=>e.preventDefault());
        first.click();check(outer.open,'canceled click preserves state');
        "#,
    );
}

#[test]
fn scripted_clicks_dispatch_once_and_run_supported_default_actions() {
    verify(
        "<details id='d'><summary><b id='s'>More</b></summary>Text</details><label id='l'>Agree <input id='c' type='checkbox'></label><form id='f'><input type='radio' name='r' id='r1' checked><input type='radio' name='r' id='r2'><button id='go'>Go</button></form><button id='off' disabled>Off</button>",
        r#"
        const at=id=>document.getElementById(id),log=[];
        const note=name=>event=>log.push(name+':'+event.type+':'+event.detail+':'+(event instanceof MouseEvent));
        at('off').addEventListener('click',note('off'));at('off').click();check(log.length===0,'disabled controls do not click');
        document.body.addEventListener('click',note('body'));
        at('go').addEventListener('click',note('go'));at('f').addEventListener('submit',event=>{log.push('submit');event.preventDefault();});
        at('go').click();check(log.join()==='go:click:0:true,body:click:0:true,submit','bubbling and submit event: '+log.join());
        at('s').click();check(at('d').hasAttribute('open'),'summary toggles details');
        at('c').addEventListener('change',()=>log.push('change '+at('c').checked));log.length=0;
        at('c').click();check(at('c').checked && log.filter(x=>x==='change true').length===1,'checkbox toggles once');
        at('l').click();check(!at('c').checked,'label forwards to its control');
        at('r2').click();check(at('r2').checked && !at('r1').checked,'radio group');
        at('c').addEventListener('click',event=>event.preventDefault());at('c').click();check(!at('c').checked,'a canceled click restores the state');
        let depth=0;const loop=document.createElement('button');loop.addEventListener('click',()=>{depth++;loop.click();});loop.click();check(depth===1,'nested clicks on one element do not recurse');
        reject(()=>HTMLElement.prototype.click.call({}),'TypeError');
        "#,
    );
}

#[test]
fn text_controls_keep_selection_offsets_during_keyboard_and_input_events() {
    verify(
        "<input id='field'><textarea>hello</textarea><input type='checkbox' id='box'>",
        r#"
      const field=document.querySelector('#field'),area=document.querySelector('textarea');
      field.focus();field.value='A🙂日';
      check(field.selectionStart===4 && field.selectionEnd===4,'caret uses UTF-16 units');
      field.setSelectionRange(1,3,'backward');field.value=field.value;
      let selected;
      document.addEventListener('keydown',e=>{
        if(e.key==='Enter') selected=e.target.value.slice(e.target.selectionStart,e.target.selectionEnd);
      });
      field.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));
      check(selected==='🙂' && field.selectionDirection==='backward','delegated keyboard selection');
      field.selectionStart=10;check(field.selectionEnd===4 && field.selectionStart===4,'clamp');
      field.selectionEnd=1;check(field.selectionStart===1,'collapse');
      area.select();check(area.selectionEnd===5 && area.selectionStart===0,'select all');
      area.value='ab';area.setSelectionRange(2,1);check(area.selectionStart===1 && area.selectionEnd===1,'inverted range');
      const box=document.querySelector('#box');
      check(box.selectionStart===null,'invalid type');
      reject(()=>box.setSelectionRange(0,0),'InvalidStateError');
      reject(()=>field.setSelectionRange(0),'TypeError');
      reject(()=>field.select.call(area),'TypeError');
    "#,
    );
}

#[test]
fn the_captions_of_a_player_are_tracks_without_loaded_cues() {
    verify(
        "<video id=v><track default src=/a.vtt srclang=en label=English><track kind=chapters></video><video id=w></video>",
        r#"
      const video=document.querySelector('#v'),list=video.textTracks,[first,second]=list;
      check(list.length===2 && list===video.textTracks && list instanceof TextTrackList,'one live list');
      check(first===document.querySelector('track').track && first.language==='en' && first.label==='English','the track of an element');
      check(first.kind==='subtitles' && first.mode==='showing' && first.cues.length===0,'nothing was loaded');
      check(second.kind==='chapters' && second.mode==='disabled' && second.cues===null,'a disabled track has no list');
      second.mode='nonsense';check(second.mode==='disabled','unknown mode');
      second.mode='hidden';check(second.cues.length===0,'hidden has one');
      check(document.querySelector('track').readyState===HTMLTrackElement.NONE,'honest state');
      document.querySelector('track').remove();check(video.textTracks.length===1 && list[1]===undefined,'removed');
      const other=document.querySelector('#w'),track=other.addTextTrack('captions','Mine');
      check(other.textTracks[0]===track && track.mode==='hidden','added by a script');
      const late=new VTTCue(5,6,'<b>late</b>'),early=new VTTCue(1,2,'early');late.id='x';
      track.addCue(late);track.addCue(early);
      check(track.cues[0]===early && track.cues.getCueById('x')===late && late.track===track,'cues in order');
      check(late.getCueAsHTML().textContent==='late','words of a cue');
      track.removeCue(early);check(track.cues.length===1 && early.track===null,'taken out');
      reject(()=>track.removeCue(early),'NotFoundError');reject(()=>track.addCue({}),'TypeError');
      reject(()=>other.addTextTrack('music'),'TypeError');reject(()=>new TextTrack(),'TypeError');
      reject(()=>new TextTrackList(),'TypeError');reject(()=>new VTTCue(1,2),'TypeError');
      let refused='';try{for(let i=0;i<100;i++)other.addTextTrack('captions');}catch(e){refused=e.name;}
      check(refused==='QuotaExceededError','tracks are bounded');
    "#,
    );
}
