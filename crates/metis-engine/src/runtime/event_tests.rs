use super::*;

#[test]
fn window_is_the_actual_global_event_target_and_inert_documents_have_no_window() {
    let source = br#"<button id='result'>pending</button><script>
      const check=(value,message)=>{if(!value)throw new Error(message);};
      check(window===self && window===globalThis && document.defaultView===window,'actual Window identity');
      check(window instanceof Window && window instanceof EventTarget && !(document instanceof Window),'Window/EventTarget inheritance');
      check(Object.getPrototypeOf(window)===Window.prototype,'Window direct prototype');check(Object.getPrototypeOf(Object.getPrototypeOf(Window.prototype))===EventTarget.prototype,'Window EventTarget prototype');check(Object.prototype.toString.call(window)==='[object Window]','Window tag '+Object.prototype.toString.call(window));
      const inert=document.implementation.createHTMLDocument('inert');check(inert.defaultView===null && new Document().defaultView===null,'inert documents lack browsing context');
      let constructed=false;try{new Window();}catch(error){constructed=error instanceof TypeError;}check(constructed,'Window constructor is illegal');
      const forged=Object.create(Window.prototype);let rejected=false;
      try{EventTarget.prototype.dispatchEvent.call(forged,new Event('fake'));}catch(error){rejected=error instanceof TypeError;}check(rejected,'Window prototype cannot forge event state');
      let invalidView=false;try{new MouseEvent('view',{view:forged});}catch(error){invalidView=error instanceof TypeError;}check(invalidView,'Window prototype cannot forge UIEvent view');
      let calls=0;const handler=function(event){check(this===window && event.target===window && event.currentTarget===window && !event.isTrusted,'Window event identity');calls++;};
      EventTarget.prototype.addEventListener.call(window,'window-test',handler);
      check(window.dispatchEvent(new Event('window-test')) && calls===1,'global dispatch uses same registered target');
      window.removeEventListener('window-test',handler);EventTarget.prototype.dispatchEvent.call(window,new Event('window-test'));check(calls===1,'global and inherited methods share listener state');
      window.addEventListener('click',event=>{check(event.isTrusted && event.view===window && event.currentTarget===window,'trusted activation bubbles to actual Window');event.preventDefault();document.getElementById('result').textContent='Window activation verified';});
      document.getElementById('result').textContent='Window behavior verified';
      </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Window behavior verified"));
    let snapshot = session.snapshot().unwrap();
    let parsed = Html::parse_document(std::str::from_utf8(&snapshot).unwrap());
    let id = parsed
        .select(&Selector::parse("#result").unwrap())
        .next()
        .unwrap()
        .value()
        .attr("data-metis-node-id")
        .unwrap()
        .parse()
        .unwrap();
    assert!(session.event(id, "click", None).unwrap());
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Window activation verified"));
}

fn execute_case(fixture: &str, script: &str) -> (Vec<u8>, Vec<String>) {
    execute(format!("<!doctype html>{fixture}<p id='event-result'>pending</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};{script}</script>").as_bytes()).unwrap()
}

fn verify(fixture: &str, script: &str) {
    let (html, warnings) = execute_case(fixture, script);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Event behavior verified"));
}

#[test]
fn capture_target_bubble_path_remains_stable_while_dom_moves() {
    verify(
        "<section id='parent'><a id='child'>child</a></section>",
        r#"
        const parent=document.getElementById('parent'),child=document.getElementById('child'),trace=[];
        const record=(label,target,phase)=>function(event){check(this===target && event.currentTarget===target && event.target===child && event.eventPhase===phase,label+' identity/phase');trace.push(label);};
        window.addEventListener('probe',record('window capture',window,1),true);
        document.addEventListener('probe',record('document capture',document,1),true);
        parent.addEventListener('probe',record('parent capture',parent,1),true);
        child.addEventListener('probe',function(event){
          check(event.eventPhase===2 && this===child,'target capture');trace.push('target capture');
          const path=event.composedPath();check(path[0]===child && path[1]===parent && path[path.length-1]===window,'composed path');
          path.length=0;check(event.composedPath().length>=6,'path copy');parent.remove();
        },true);
        child.addEventListener('probe',record('target bubble',child,2));
        parent.addEventListener('probe',record('parent bubble',parent,3));
        document.addEventListener('probe',record('document bubble',document,3));
        window.addEventListener('probe',record('window bubble',window,3));
        const event=new Event('probe',{bubbles:true,composed:true});
        check(child.dispatchEvent(event),'uncanceled dispatch');
        check(trace.join('|')==='window capture|document capture|parent capture|target capture|target bubble|parent bubble|document bubble|window bubble','frozen path order');
        check(event.target===child && event.srcElement===child && event.currentTarget===null && event.eventPhase===Event.NONE && event.composedPath().length===0,'post dispatch state');
        check(event.isTrusted===false && Object.getOwnPropertyDescriptor(event,'isTrusted').configurable===false,'unforgeable trusted flag');
        check(child instanceof EventTarget && document instanceof EventTarget,'target inheritance');
        window.addEventListener('load',function(event){check(this===window && event.target===window && event.currentTarget===window,'real window load');document.getElementById('event-result').textContent='Event behavior verified';});
        "#,
    );
}

#[test]
fn listener_mutation_duplicates_objects_and_once_are_observable() {
    verify(
        "",
        r#"
        const target=new EventTarget(),trace=[];
        const second=()=>trace.push('second'),third=()=>trace.push('third');
        function first(){trace.push('first');target.removeEventListener('change',second);target.addEventListener('change',third);}
        target.addEventListener('change',first);target.addEventListener('change',second);
        target.dispatchEvent(new Event('change'));target.dispatchEvent(new Event('change'));
        check(trace.join(',')==='first,first,third','snapshot addition/removal');
        let duplicates=0;const callback=()=>duplicates++;
        target.addEventListener('duplicate',callback);target.addEventListener('duplicate',callback,{once:true});target.addEventListener('duplicate',callback,true);
        target.dispatchEvent(new Event('duplicate'));target.dispatchEvent(new Event('duplicate'));
        check(duplicates===4,'dedup uses callback/capture, not once');
        target.removeEventListener('duplicate',callback);target.dispatchEvent(new Event('duplicate'));check(duplicates===5,'capture removal');
        let once=0;target.addEventListener('once',()=>{once++;target.dispatchEvent(new Event('once'));},{once:true});
        target.dispatchEvent(new Event('once'));target.dispatchEvent(new Event('once'));check(once===1,'once removed before recursive dispatch');
        const object={calls:0,handleEvent(event){check(this===object && event.currentTarget===target,'listener object receiver');this.calls++;}};
        target.addEventListener('object',object);target.dispatchEvent(new Event('object'));object.handleEvent=function(){this.calls+=2;};target.dispatchEvent(new Event('object'));check(object.calls===3,'live handleEvent lookup');
        target.onunregistered=()=>{throw new Error('standalone on property must not run');};target.dispatchEvent(new Event('unregistered'));
        const unknownParent=new EventTarget();target.parentNode=unknownParent;unknownParent.addEventListener('standalone',()=>{throw new Error('standalone target has no DOM parent');});target.dispatchEvent(new Event('standalone',{bubbles:true}));
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn cancellation_stop_flags_custom_data_and_reinitialization_work() {
    verify(
        "<div id='parent'><button id='child'>child</button></div>",
        r#"
        const parent=document.getElementById('parent'),child=document.getElementById('child'),trace=[];
        const event=new CustomEvent('cancel',{bubbles:true,cancelable:true,detail:{value:7}});
        child.addEventListener('cancel',event=>{event.preventDefault();check(!event.defaultPrevented,'passive cancellation');},{passive:true});
        child.addEventListener('cancel',event=>{event.returnValue=false;});
        check(!child.dispatchEvent(event) && event.defaultPrevented && !event.returnValue && event.detail.value===7,'real cancellation and detail');
        check(!new EventTarget().dispatchEvent(event),'canceled state persists on reuse');
        event.initCustomEvent('reset',false,false,'changed');check(event.detail==='changed' && !event.defaultPrevented && event.target===null,'initCustomEvent resets');
        child.addEventListener('reset',event=>{event.preventDefault();event.initEvent('ignored',true,true);check(event.type==='reset','init during dispatch ignored');});
        check(child.dispatchEvent(event) && !event.defaultPrevented && !event.cancelable,'uncancelable dispatch');
        child.addEventListener('stop',event=>{trace.push('first');event.stopPropagation();});child.addEventListener('stop',()=>trace.push('second'));parent.addEventListener('stop',()=>trace.push('parent'));
        const stopped=new Event('stop',{bubbles:true});child.dispatchEvent(stopped);check(trace.join(',')==='first,second' && !stopped.cancelBubble,'stop retains same invocation listeners/cleans flags');
        child.addEventListener('immediate',event=>{trace.push('immediate');event.stopImmediatePropagation();});child.addEventListener('immediate',()=>trace.push('forbidden'));
        child.dispatchEvent(new Event('immediate'));check(!trace.includes('forbidden'),'immediate propagation');
        let capture=0,bubble=0;parent.addEventListener('nonbubble',()=>capture++,true);parent.addEventListener('nonbubble',()=>bubble++);child.dispatchEvent(new Event('nonbubble'));check(capture===1 && bubble===0,'capture on nonbubbling event');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn dom_handler_order_return_false_and_listener_guards_remain_correct() {
    verify(
        "<a id='link' href='/next'>link</a>",
        r#"
        const link=document.getElementById('link'),trace=[];
        link.onclick=()=>trace.push('old');link.addEventListener('click',()=>trace.push('listener'));link.onclick=()=>{trace.push('replacement');return false;};
        check(!link.dispatchEvent(new Event('click',{cancelable:true})) && trace.join(',')==='replacement,listener','property handler update/order/cancellation');
        link.onclick=null;link.onclick=()=>trace.push('last');trace.length=0;link.dispatchEvent(new Event('click'));check(trace.join(',')==='listener,last','property handler removal/re-registration');
        const reject=(callback,name)=>{try{callback();throw new Error('missing rejection');}catch(error){check(error.name===name,'Expected '+name+' got '+error.name);}};
        reject(()=>new Event(),'TypeError');reject(()=>new CustomEvent(),'TypeError');reject(()=>new Event(Symbol()),'TypeError');reject(()=>new Event('x',true),'TypeError');
        reject(()=>Event.prototype.preventDefault.call({}),'TypeError');reject(()=>Object.getOwnPropertyDescriptor(new Event('x'),'isTrusted').get.call({}),'TypeError');reject(()=>EventTarget.prototype.addEventListener.call({},'x',()=>{}),'TypeError');
        reject(()=>link.addEventListener('x',42),'TypeError');reject(()=>link.addEventListener('x',()=>{},{signal:{aborted:true}}),'TypeError');
        let recursive=0;const event=new Event('recursive');link.addEventListener('recursive',()=>{reject(()=>link.dispatchEvent(event),'InvalidStateError');recursive++;});link.dispatchEvent(event);check(recursive===1,'reentrant dispatch blocked');
        const cycle=document.createElement('i');link.append(cycle);
        Object.defineProperty(cycle,'parentNode',{value:cycle});
        let bubbles=0;link.addEventListener('cycle',()=>bubbles++);
        check(cycle.dispatchEvent(new Event('cycle',{bubbles:true})) && bubbles===1,'dispatch uses the native tree');
        const limited=new EventTarget(),callbacks=[];for(let index=0;index<512;index++){const fn=()=>{};callbacks.push(fn);limited.addEventListener('limit',fn);}
        reject(()=>limited.addEventListener('limit',()=>{}),'RangeError');for(const callback of callbacks)limited.removeEventListener('limit',callback);limited.addEventListener('limit',()=>{});
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn thrown_listeners_continue_dispatch_and_produce_bounded_safe_diagnostics() {
    let (html, warnings) = execute_case(
        "",
        r#"
        const target=new EventTarget();let followed=0,coerced=0;
        const hostile={get message(){coerced++;throw new Error('getter must not run');},toString(){coerced++;throw new Error('coercion must not run');}};
        target.addEventListener('failure',()=>{throw hostile;});
        target.addEventListener('failure',()=>{throw new Error('unsafe '+String.fromCharCode(0xd800,27)+']52;c;secret'+String.fromCharCode(7));});
        for(let index=0;index<38;index++)target.addEventListener('failure',()=>{throw new Error('listener boom '+index);});
        target.addEventListener('failure',event=>{followed++;event.preventDefault();});
        check(!target.dispatchEvent(new Event('failure',{cancelable:true})) && followed===1 && coerced===0,'throw continuation/default cancellation');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Event behavior verified"));
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("Event listener: unsafe")),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("Additional callback errors omitted: 8")),
        "{warnings:?}"
    );
    assert!(warnings.len() <= 33, "{warnings:?}");
    assert!(warnings
        .iter()
        .all(|warning| warning.chars().all(|c| !c.is_control())));
}

#[test]
fn failed_timer_callbacks_do_not_prevent_other_callbacks_or_later_interval_ticks() {
    let mut session = Session::new(
        br#"<p id='event-result'>pending</p><script>
        const result=document.getElementById('event-result');let count=0;
        setTimeout(()=>{throw new Error('expected initial timer failure');},0);
        setTimeout(()=>result.textContent='Other timer continued',0);
        const interval=setInterval(()=>{if(++count===1)throw new Error('expected interval failure');clearInterval(interval);result.textContent='Interval recovered '+count;},10);
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Other timer continued"));
    assert!(
        session
            .warnings
            .iter()
            .any(|warning| warning.contains("Timer callback: expected initial timer failure")),
        "{:?}",
        session.warnings
    );
    session.tick(10).unwrap();
    assert!(
        session
            .warnings
            .iter()
            .any(|warning| warning.contains("Timer callback: expected interval failure")),
        "{:?}",
        session.warnings
    );
    assert!(session.has_timers().unwrap());
    session.tick(20).unwrap();
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Interval recovered 2"));
    assert!(!session.has_timers().unwrap());
}

#[test]
fn legacy_event_factory_requires_initialization_and_preserves_alias_behavior() {
    verify(
        "<div id='parent'><button id='child'>child</button></div>",
        r#"
        const target=document.getElementById('child'),parent=document.getElementById('parent');
        const reject=(callback,name)=>{let rejected=false;try{callback();}catch(error){rejected=error.name===name;}check(rejected,'Expected '+name);};
        let calls=0,bubbled=0;
        target.addEventListener('legacy',event=>{check(event.isTrusted===false && event.target===target,'legacy target/trust');calls++;event.preventDefault();});
        parent.addEventListener('legacy',()=>bubbled++);
        for(const name of ['Event','Events','HTMLEvents','SVGEvents','eVeNt','hTmLeVeNtS']){
          const event=document.createEvent(name);
          check(event instanceof Event && !(event instanceof CustomEvent),'legacy Event prototype');
          check(event.type==='' && !event.bubbles && !event.cancelable && !event.composed && !event.isTrusted && event.target===null && event.eventPhase===0,'legacy defaults');
          check(event.timeStamp===performance.now(),'legacy timestamp');
          reject(()=>target.dispatchEvent(event),'InvalidStateError');
          // Empty event names are initialized by initEvent and remain dispatchable.
          event.initEvent('');check(target.dispatchEvent(event),'initialized empty type');
          event.initEvent('legacy',true,true);
          check(!target.dispatchEvent(event) && event.defaultPrevented,'legacy initEvent cancellation');
          event.initEvent('reset');check(!event.defaultPrevented && !event.bubbles && !event.cancelable && event.target===null && !event.isTrusted,'legacy reinitialization');
        }
        check(calls===6 && bubbled===6,'legacy bubbling');
        reject(()=>document.createEvent(),'TypeError');reject(()=>document.createEvent(Symbol('Event')),'TypeError');
        for(const name of ['',' Event','Event ','CustomEvents','MutationEvents','KeyboardEvent','event\0','E'.repeat(10000)])reject(()=>document.createEvent(name),'NotSupportedError');
        const converted=document.createEvent({toString(){return 'Events';}});converted.initEvent('converted');check(target.dispatchEvent(converted),'DOMString interface conversion');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn legacy_custom_events_initialize_detail_and_ignore_init_during_dispatch() {
    verify(
        "",
        r#"
        const target=new EventTarget(),detail={value:42};
        const event=document.createEvent('cUsToMeVeNt');let seen=0;
        check(event instanceof CustomEvent && event instanceof Event && event.detail===null && event.type==='','legacy CustomEvent defaults');
        let rejected=false;try{target.dispatchEvent(event);}catch(error){rejected=error.name==='InvalidStateError';}check(rejected,'legacy custom event uninitialized');
        event.initCustomEvent('custom',true,true,detail);
        target.addEventListener('custom',function(actual){
          seen++;check(actual===event && this===target && actual.detail===detail && !actual.isTrusted,'legacy custom detail identity');
          actual.initCustomEvent('ignored',false,false,'ignored');
          check(actual.type==='custom' && actual.detail===detail && actual.bubbles && actual.cancelable,'custom init ignored during dispatch');
          actual.preventDefault();
        });
        check(!target.dispatchEvent(event) && seen===1,'legacy custom cancellation');
        event.initCustomEvent('reset');check(event.type==='reset' && event.detail===null && !event.defaultPrevented && !event.isTrusted,'custom init defaults/reset');
        check(target.dispatchEvent(event),'legacy custom redispatch');
        const inherited=document.createEvent('CustomEvent');inherited.initEvent('base-init');check(inherited.detail===null && target.dispatchEvent(inherited),'CustomEvent inherited initEvent');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn bridge_events_are_trusted_but_public_dispatch_cannot_create_trust() {
    let mut session = Session::new(
        br#"<a id='native-click' href='/next'>native click</a><p id='event-result'>pending</p><script>
        const target=document.getElementById('native-click'),result=document.getElementById('event-result');let nativeEvent=null;
        document.addEventListener('DOMContentLoaded',event=>{if(!event.isTrusted || event.target!==document)throw new Error('lifecycle trust');});
        window.addEventListener('load',event=>{if(!event.isTrusted || event.target!==window)throw new Error('window lifecycle trust');});
        target.addEventListener('click',event=>{
          if(event.isTrusted && (!(event instanceof MouseEvent) || !(event instanceof UIEvent) || event.view!==window || event.detail!==1 || !event.composed || event.button!==0 || event.buttons!==0))throw new Error('native activation MouseEvent data');
          if(event.isTrusted){event.preventDefault();nativeEvent=event;result.textContent='Trusted native click';}
          else result.textContent='Synthetic click stays untrusted';
        });
        target.dispatchEvent(new Event('click',{isTrusted:true}));
        setTimeout(()=>{if(nativeEvent)target.dispatchEvent(nativeEvent);},100);
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let snapshot = session.snapshot().unwrap();
    let html = Html::parse_document(std::str::from_utf8(&snapshot).unwrap());
    let id: usize = html
        .select(&Selector::parse("#native-click").unwrap())
        .next()
        .unwrap()
        .value()
        .attr("data-metis-node-id")
        .unwrap()
        .parse()
        .unwrap();
    assert!(session.event(id, "click", None).unwrap());
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Trusted native click"));
    session.tick(100).unwrap();
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Synthetic click stays untrusted"));
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn stop_propagation_at_target_keeps_other_target_listeners() {
    verify(
        "<div id='parent'><button id='child'>child</button></div>",
        r#"
        const child=document.getElementById('child'),parent=child.parentNode,trace=[];
        child.addEventListener('probe',event=>{trace.push('capture');event.stopPropagation();},true);
        child.addEventListener('probe',()=>trace.push('bubble'));
        parent.addEventListener('probe',()=>trace.push('ancestor'));
        child.dispatchEvent(new Event('probe',{bubbles:true}));
        check(trace.join(',')==='capture,bubble','target stopPropagation continues same target');
        document.getElementById('event-result').textContent='Event behavior verified';
    "#,
    );
}

#[test]
fn looping_listener_and_timer_cannot_swallow_execution_deadline() {
    let fixture = |code: &str| format!("<script>{code}</script>");
    assert!(execute(fixture("setTimeout(()=>{while(true){}},0);").as_bytes()).is_err());
    assert!(execute(
        fixture("document.addEventListener('DOMContentLoaded',()=>{while(true){}});").as_bytes()
    )
    .is_err());
    let mut session = Session::new(
        fixture("setTimeout(()=>{while(true){}},100);").as_bytes(),
        &Default::default(),
    )
    .unwrap();
    assert!(session.tick(100).is_err());
}

#[test]
fn mouse_and_ui_events_convert_data_and_dispatch_real_instances() {
    verify(
        "<div id='parent'><button id='child'>child</button></div>",
        r#"
        const target=document.getElementById('child'),parent=document.getElementById('parent');
        const basic=new UIEvent('resize');check(basic instanceof Event && basic.view===null && basic.detail===0,'UIEvent defaults');
        const empty=new MouseEvent('click');
        check(empty instanceof UIEvent && empty instanceof Event && empty.view===null && empty.detail===0 && empty.relatedTarget===null,'MouseEvent inheritance/defaults');
        check(empty.screenX===0 && empty.screenY===0 && empty.clientX===0 && empty.clientY===0 && empty.button===0 && empty.buttons===0 && !empty.ctrlKey && !empty.shiftKey && !empty.isTrusted,'MouseEvent field defaults');
        const event=new MouseEvent('click',{view:window,detail:4294967298,clientX:'12.9',clientY:-3.9,screenX:1.25,screenY:-4.5,button:65537,buttons:65538,ctrlKey:true,altKey:1,shiftKey:false,metaKey:true,modifierAltGraph:true,modifierCapsLock:true,bubbles:true,cancelable:true,composed:true,relatedTarget:parent});
        check(event.view===window && event.detail===2 && event.clientX===12.9 && event.clientY===-3.9 && event.x===12.9 && event.y===-3.9 && event.screenX===1.25 && event.screenY===-4.5,'WebIDL numeric conversions');
        check(event.button===1 && event.buttons===2 && event.relatedTarget===parent && event.ctrlKey && event.altKey && event.metaKey && !event.shiftKey,'button/modifier/reference data');
        check(event.getModifierState('Control') && event.getModifierState('Alt') && event.getModifierState('AltGraph') && event.getModifierState('CapsLock') && !event.getModifierState('control') && !event.getModifierState('__proto__'),'case-sensitive modifier lookup');
        let received=0;
        target.addEventListener('click',actual=>{check(actual===event && actual instanceof MouseEvent && actual.target===target && !actual.isTrusted,'target MouseEvent');actual.preventDefault();received++;});
        parent.addEventListener('click',actual=>{check(actual===event && actual.view===window && actual.relatedTarget===parent && actual.clientX===12.9 && actual.defaultPrevented,'bubbled data');received++;});
        check(!target.dispatchEvent(event) && received===2 && event.defaultPrevented,'MouseEvent cancellation and bubbling');
        check(Object.prototype.toString.call(event)==='[object MouseEvent]' && Object.prototype.toString.call(basic)==='[object UIEvent]','interface tags');
        let readonly=false;try{(function(){'use strict';event.clientX=99;})();}catch(error){readonly=error instanceof TypeError;}check(readonly && event.clientX===12.9,'readonly data');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn legacy_mouse_ui_aliases_initialize_and_ignore_reinitialization_while_dispatching() {
    verify(
        "",
        r#"
        const target=new EventTarget(),related=document.body;
        for(const name of ['UIEvent','UIEvents','uIeVeNtS']){
          const event=document.createEvent(name);check(event instanceof UIEvent && !(event instanceof MouseEvent) && event.type==='' && event.detail===0 && event.view===null,'legacy UI defaults');
          let rejected=false;try{target.dispatchEvent(event);}catch(error){rejected=error.name==='InvalidStateError';}check(rejected,'uninitialized UIEvent');
          event.initUIEvent('ui',true,true,window,-5);check(event.type==='ui' && event.bubbles && event.cancelable && event.view===window && event.detail===-5 && target.dispatchEvent(event),'legacy UI initialization');
          event.initUIEvent('reset');check(event.view===null && event.detail===0 && !event.bubbles && !event.cancelable,'UI reset defaults');
        }
        for(const name of ['MouseEvent','MouseEvents','mOuSeEvEnTs']){
          const event=document.createEvent(name);check(event instanceof MouseEvent && event.type==='' && event.relatedTarget===null,'legacy Mouse defaults');
          let rejected=false;try{target.dispatchEvent(event);}catch(error){rejected=error.name==='InvalidStateError';}check(rejected,'uninitialized MouseEvent');
          event.initMouseEvent('legacy-mouse',true,true,window,2,10,20,30,40,true,false,true,false,2,related);
          check(event.view===window && event.detail===2 && event.screenX===10 && event.screenY===20 && event.clientX===30 && event.clientY===40 && event.button===2 && event.relatedTarget===related && event.ctrlKey && !event.altKey && event.shiftKey && !event.metaKey,'legacy mouse arguments');
          const listener=actual=>{actual.initMouseEvent('ignored');check(actual.type==='legacy-mouse' && actual.view===window && actual.clientX===30 && actual.relatedTarget===related && actual.ctrlKey,'init during dispatch ignored');actual.preventDefault();};
          target.addEventListener('legacy-mouse',listener);
          check(!target.dispatchEvent(event) && event.defaultPrevented && !event.isTrusted,'legacy cancellation');target.removeEventListener('legacy-mouse',listener);
          event.initMouseEvent('reset');check(event.view===null && event.detail===0 && event.clientX===0 && event.relatedTarget===null && event.button===0 && !event.ctrlKey && !event.shiftKey && !event.defaultPrevented && event.target===null && !event.isTrusted,'legacy reset defaults');
          check(target.dispatchEvent(event),'legacy reset dispatch');
        }
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn mouse_ui_invalid_arguments_and_forged_receivers_fail_without_mutating_existing_events() {
    verify(
        "",
        r#"
        const reject=callback=>{let rejected=false;try{callback();}catch(error){rejected=error instanceof TypeError;}check(rejected,'Expected TypeError');};
        reject(()=>new UIEvent());reject(()=>new MouseEvent());reject(()=>MouseEvent('click'));
        reject(()=>new MouseEvent(Symbol('click')));reject(()=>new UIEvent('resize',42));
        reject(()=>new UIEvent('resize',{view:{}}));reject(()=>new MouseEvent('click',{relatedTarget:{}}));
        reject(()=>new MouseEvent('click',{clientX:1n}));reject(()=>new MouseEvent('click',{screenX:Infinity}));reject(()=>new MouseEvent('click',{clientY:NaN}));reject(()=>new MouseEvent('click',{buttons:Symbol()}));
        reject(()=>new UIEvent('resize',{detail:1n}));
        reject(()=>Object.getOwnPropertyDescriptor(UIEvent.prototype,'view').get.call(new Event('x')));
        reject(()=>Object.getOwnPropertyDescriptor(MouseEvent.prototype,'clientX').get.call(new UIEvent('x')));
        reject(()=>MouseEvent.prototype.getModifierState.call(new Event('x'),'Control'));
        reject(()=>MouseEvent.prototype.initMouseEvent.call({},'click'));reject(()=>UIEvent.prototype.initUIEvent.call({},'resize'));
        const event=new MouseEvent('original',{view:window,detail:3,clientX:9,ctrlKey:true});
        reject(()=>event.getModifierState());reject(()=>event.getModifierState(Symbol()));
        reject(()=>event.initMouseEvent());reject(()=>event.initUIEvent());
        reject(()=>event.initMouseEvent('changed',true,true,{},1));
        reject(()=>event.initMouseEvent('changed',true,true,null,1,2,3,4,5,false,false,false,false,0,{}));
        check(event.type==='original' && event.view===window && event.detail===3 && event.clientX===9 && event.ctrlKey,'invalid legacy calls leave existing data intact');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn text_targets_keep_handler_order_and_listener_state_after_initial_empty_dispatch() {
    verify(
        "<p id='host'>text</p>",
        r#"
        const host=document.getElementById('host'),text=host.firstChild,trace=[];
        check(text.onclick===null && text.dispatchEvent(new Event('click')),'fresh text target with no handlers');
        text.onclick=null;text.addEventListener('click',()=>trace.push('listener'));
        text.onclick=()=>trace.push('handler');host.addEventListener('click',()=>trace.push('parent'));
        text.dispatchEvent(new Event('click',{bubbles:true}));check(trace.join(',')==='listener,handler,parent','first handler retains registration order');
        text.onclick=null;trace.length=0;text.dispatchEvent(new Event('click',{bubbles:true}));check(trace.join(',')==='listener,parent' && text.onclick===null,'cleared handler retains listener');
        const other=document.createTextNode('independent');host.append(other);check(other.onclick===null,'independent text target state');
        text.onclick=()=>trace.push('replacement');trace.length=0;text.dispatchEvent(new Event('click'));check(trace.join(',')==='listener,replacement','handler can be registered again');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn keyboard_events_deliver_private_key_and_modifier_data() {
    let source = br#"<button id='result'>pending</button><script>
    const check=(ok,message)=>{if(!ok)throw Error(message);};
    const button=document.getElementById('result');
    const event=new KeyboardEvent('keydown',{key:'Enter',code:'NumpadEnter',location:3,
      ctrlKey:true,modifierNumLock:true,repeat:true,keyCode:13,bubbles:true,cancelable:true,view:window});
    check(event instanceof UIEvent && Object.prototype.toString.call(event)==='[object KeyboardEvent]','type');
    check(event.code==='NumpadEnter' && event.location===KeyboardEvent.DOM_KEY_LOCATION_NUMPAD,'physical key');
    check(event.which===13 && event.repeat && !event.isComposing && event.view===window,'state');
    check(event.ctrlKey && event.getModifierState('Control') && event.getModifierState('NumLock'),'modifiers');
    check(!event.getModifierState('control') && !event.getModifierState('__proto__'),'unknown modifier');
    const defaults=new KeyboardEvent('keyup');
    check(defaults.key==='' && defaults.code==='' && defaults.location===0 && defaults.which===0,'defaults');
    check(new KeyboardEvent('keypress',{charCode:65}).which===65,'keypress legacy value');
    for(const invalid of [
      ()=>new KeyboardEvent(),
      ()=>new KeyboardEvent('keydown',{key:Symbol()}),
      ()=>Object.getOwnPropertyDescriptor(KeyboardEvent.prototype,'key').get.call(Object.create(KeyboardEvent.prototype))
    ]){
      let error;
      try{invalid();}catch(caught){error=caught;}
      check(error instanceof TypeError,'invalid construction or receiver');
    }
    document.addEventListener('keydown',e=>{
      check(e===event && e.target===button && e.key==='Enter' && !e.isTrusted,'bubbling synthetic key');
      e.preventDefault();button.textContent='Keyboard event verified';
    });
    check(!button.dispatchEvent(event),'default prevented');
    </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Keyboard event verified"));
}

#[test]
fn focus_events_deliver_related_target_with_ui_event_semantics() {
    let source = br#"<input id='from'><input id='to'><p id='result'>pending</p><script>
      const from=document.getElementById('from'),to=document.getElementById('to');
      const check=(ok,message)=>{if(!ok)throw Error(message)};
      const event=new FocusEvent('focusin',{view:window,relatedTarget:from,bubbles:true});
      check(event instanceof UIEvent && event.view===window && event.relatedTarget===from,'focus metadata');
      check(new FocusEvent('blur').relatedTarget===null,'null by default');
      for(const attempt of [()=>new FocusEvent(),()=>new FocusEvent('focus',{relatedTarget:{}}),
          ()=>Object.getOwnPropertyDescriptor(FocusEvent.prototype,'relatedTarget').get.call({})]){
        let error;try{attempt()}catch(e){error=e}
        check(error instanceof TypeError,'invalid focus invocation');
      }
      document.addEventListener('focusin',e=>{
        check(e.target===to && !e.isTrusted && e.relatedTarget===from,'bubbling focus');
        document.getElementById('result').textContent='Focus event verified';
      });
      to.dispatchEvent(event);
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Focus event verified"));
}

#[test]
fn animation_and_transition_events_expose_typed_synthetic_data() {
    let source = br#"<p id='result'>pending</p><script>
      const node=document.getElementById('result');
      const check=(ok,message)=>{if(!ok)throw Error(message)};
      const animation=new AnimationEvent('animationend',{animationName:'grow',elapsedTime:0.125,pseudoElement:'::before',bubbles:true});
      const transition=new TransitionEvent('transitionend',{propertyName:'opacity',elapsedTime:0.5});
      check(animation instanceof Event && animation.animationName==='grow' && animation.pseudoElement==='::before','animation data');
      check(transition instanceof Event && transition.propertyName==='opacity' && transition.elapsedTime===0.5,'transition data');
      check(new TransitionEvent('transitionstart').pseudoElement==='' && new AnimationEvent('animationstart',null).elapsedTime===0,'defaults');
      for(const attempt of [()=>new AnimationEvent(),()=>new TransitionEvent('x',{elapsedTime:Infinity}),
        ()=>Object.getOwnPropertyDescriptor(AnimationEvent.prototype,'elapsedTime').get.call(transition)]){
        let rejected=false;try{attempt()}catch(e){rejected=e instanceof TypeError}check(rejected,'invalid event');
      }
      document.onanimationend=e=>{check(e===animation && e.target===node && !e.isTrusted,'bubbling animation');
        node.textContent='CSS events verified';};
      node.dispatchEvent(animation);
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("CSS events verified"));
}

#[test]
fn wheel_events_retain_mouse_metadata_and_fractional_deltas() {
    let source = br#"<p id='result'>pending</p><script>
      const node=document.getElementById('result');
      const event=new WheelEvent('wheel',{deltaX:1.5,deltaY:-2.25,deltaMode:WheelEvent.DOM_DELTA_LINE,
        clientX:42,ctrlKey:true,bubbles:true,cancelable:true});
      const check=(value,message)=>{if(!value)throw Error(message)};
      check(event instanceof MouseEvent && event.deltaX===1.5 && event.deltaY===-2.25 &&
        event.deltaZ===0 && event.deltaMode===1 && event.clientX===42 && event.ctrlKey,'wheel metadata');
      document.addEventListener('wheel',e=>{
        check(e===event && !e.isTrusted && e.currentTarget===document,'wheel propagation');
        e.preventDefault();node.textContent='Wheel event verified';
      },{passive:false});
      check(!node.dispatchEvent(event),'cancelable wheel event');
      for(const attempt of [()=>new WheelEvent('wheel',{deltaX:Infinity}),
          ()=>Object.getOwnPropertyDescriptor(WheelEvent.prototype,'deltaY').get.call(new MouseEvent('wheel'))]){
        let failed=false;try{attempt()}catch(e){failed=e instanceof TypeError}check(failed,'invalid wheel receiver or data');
      }
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Wheel event verified"));
}

#[test]
fn window_error_events_deliver_thrown_values_and_support_cancellation() {
    let source = br#"<p id='result'>pending</p><script>
      const check=(ok,msg)=>{if(!ok)throw Error(msg)};
      const value=new Error('scheduled failure'), target=document.getElementById('result');
      const synthetic=new ErrorEvent('error',{message:'synthetic',filename:'/client.js',lineno:8,colno:4,error:value});
      check(synthetic instanceof Event && synthetic.error===value && synthetic.lineno===8 && !synthetic.isTrusted,'synthetic fields');
      check(new ErrorEvent('error').error===null,'default error');
      let rejected=false;
      try{Object.getOwnPropertyDescriptor(ErrorEvent.prototype,'message').get.call(new Event('error'));}catch(e){rejected=e instanceof TypeError}
      check(rejected,'invalid receiver');
      const delivered=[];
      addEventListener('error',e=>{
        check(e instanceof ErrorEvent && e.isTrusted,'reported event is trusted');
        delivered.push(e.message);
      });
      window.onerror=function(message,filename,line,column,error){
        check(this===window && filename==='' && line===0 && column===0 && error!==undefined,'legacy handler arguments');
        return true;
      };
      target.addEventListener('probe',()=>{throw value;});
      target.dispatchEvent(new Event('probe'));
      reportError(new Error('explicit report'));
      throw new Error('classic script failure');
      </script><script>
      check(delivered.join(',')==='scheduled failure,explicit report,classic script failure','delivery and script continuation');
      document.getElementById('result').textContent='Window errors verified';
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Window errors verified"));
}

#[test]
fn errors_thrown_by_error_handlers_do_not_recursively_dispatch() {
    let source = br#"<p id='result'>pending</p><script>
      let reports=0;
      addEventListener('error',()=>{reports++;throw Error('error handler failure');});
      reportError(Error('outer report'));
      if(reports!==1)throw Error('recursive report');
      document.getElementById('result').textContent='Error dispatch recovered';
      </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert_eq!(
        warnings,
        [
            "Event listener: error handler failure",
            "Reported error: outer report"
        ]
    );
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Error dispatch recovered"));
}

#[test]
fn programmatic_focus_moves_through_the_active_document_and_dispatches_events() {
    let (html, warnings) = execute(
        br#"<input id="first"><button id="second">next</button><button id="disabled" disabled>disabled</button>
        <output id="result">Pending</output><script>
        const first=document.getElementById('first'), second=document.getElementById('second');
        const trace=[];
        const check=(ok,message)=>{if(!ok)throw Error(message);};
        for(const type of ['focus','focusin','blur','focusout'])document.addEventListener(type,event=>{
          check(event.isTrusted && event instanceof FocusEvent,'trusted typed focus event');
          trace.push(type+':'+event.target.id+':'+(event.relatedTarget?.id??''));
        },true);
        check(document.activeElement===document.body,'initial body');
        first.focus();first.focus();
        check(document.activeElement===first,'active input');
        document.getElementById('disabled').focus();
        check(document.activeElement===first,'disabled does not steal focus');
        second.focus();
        check(document.activeElement===second,'active button');
        check(trace.join()=== 'focus:first:,focusin:first:,blur:first:second,focusout:first:second,focus:second:first,focusin:second:first','focus event order');
        second.remove();document.body.appendChild(second);
        check(document.activeElement===document.body,'removal clears focus');
        const inert=document.implementation.createHTMLDocument('');
        check(inert.activeElement===null,'inert document has no active target');
        first.focus();first.blur();
        check(document.activeElement===document.body,'blur restore fallback');
        document.getElementById('result').textContent='Focus behavior verified';
        </script>"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 80)
        .unwrap()
        .text()
        .contains("Focus behavior verified"));
}

#[test]
fn a_terminal_reports_no_touch_support_but_still_accepts_touch_listeners() {
    // Feature detection (`'ontouchstart' in window`, as Modernizr does) must see a
    // desktop without touch, or sites switch to their always-expanded touch menus.
    verify(
        "<p id='host'>text</p>",
        r#"
        const host=document.getElementById('host');
        check(!('ontouchstart' in window),'no window.ontouchstart');
        check(!('ontouchstart' in document.documentElement) && !('ontouchmove' in host),'no element touch handlers');
        let hits=0;host.addEventListener('touchstart',()=>hits++);host.dispatchEvent(new Event('touchstart'));
        check(hits===1,'touch listeners still run');
        document.getElementById('event-result').textContent='Event behavior verified';
        "#,
    );
}

#[test]
fn previously_idle_nodes_keep_distinct_handlers_and_reject_forged_targets() {
    let source=br#"<main></main><script>
      const root=document.querySelector('main');
      for(let i=0;i<500;i++) root.appendChild(document.createElement('span'));
      const first=root.firstChild,last=root.lastChild;
      let log='';
      if(first.onclick!==null)throw Error('unexpected handler');
      first.addEventListener('click',()=>log+='first',{once:true});
      last.onclick=()=>log+='last';
      root.addEventListener('click',()=>log+='!');
      first.click();first.click();last.click();
      if(log!=='first!!last!' || first.onclick!==null)throw Error('shared state');
      let rejected=false;
      try{EventTarget.prototype.addEventListener.call(Object.create(EventTarget.prototype),'x',()=>{});}
      catch(e){rejected=e instanceof TypeError;}
      if(!rejected)throw Error('forged target');
      document.title='Listeners verified';
    </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        crate::engine::render(&html, 80).unwrap().title,
        "Listeners verified"
    );
}

#[test]
fn an_abort_signal_removes_a_listener_and_an_aborted_one_adds_nothing() {
    let source = br#"<button id='result'>pending</button><script>
      const check=(actual,expected)=>{if(actual!==expected)throw new Error(JSON.stringify(actual)+' is not '+JSON.stringify(expected));};
      const target=new EventTarget(),log=[];
      const controller=new AbortController();
      target.addEventListener('ping',()=>log.push('first'),{signal:controller.signal});
      target.addEventListener('ping',()=>log.push('second'),{signal:controller.signal,once:true});
      target.addEventListener('ping',()=>log.push('plain'));
      target.dispatchEvent(new Event('ping'));
      check(log.join(),'first,second,plain');
      controller.abort();
      target.dispatchEvent(new Event('ping'));
      check(log.join(),'first,second,plain,plain');
      // A signal that is already aborted adds nothing, and aborting twice is harmless.
      target.addEventListener('ping',()=>log.push('late'),{signal:controller.signal});
      controller.abort();
      target.dispatchEvent(new Event('ping'));
      check(log.join(),'first,second,plain,plain,plain');
      // A listener removed by hand before the abort stays removed and nothing is counted twice.
      const other=new AbortController(),handler=()=>log.push('manual');
      target.addEventListener('pong',handler,{signal:other.signal});
      target.removeEventListener('pong',handler);
      other.abort();
      target.dispatchEvent(new Event('pong'));
      check(log.includes('manual'),false);
      // Elements work the same way, and a signal must be an AbortSignal.
      const button=document.getElementById('result');let clicks=0;
      const stop=new AbortController();
      button.addEventListener('x-click',()=>clicks++,{signal:stop.signal});
      button.dispatchEvent(new Event('x-click'));stop.abort();button.dispatchEvent(new Event('x-click'));
      check(clicks,1);
      let refused='';try{button.addEventListener('x',()=>{},{signal:{}});}catch(error){refused=error.name;}
      check(refused,'TypeError');
      button.textContent='Abort signal behavior verified';
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Abort signal behavior verified"));
}

#[test]
fn a_wordless_type_error_names_the_place_it_came_from() {
    let source = br#"<p id='result'>pending</p><script>
      function callMissing(){ const holder={}; holder.nothing(); }
      setTimeout(callMissing,0);
      setTimeout(()=>{ throw new Error('plain failure'); },0);
      setTimeout(()=>{ undefinedName; },0);
      </script>"#;
    let (_, warnings) = execute(source).unwrap();
    let late: Vec<_> = warnings
        .iter()
        .filter(|warning| warning.starts_with("Timer callback"))
        .collect();
    assert!(late.len() >= 3, "{warnings:?}");
    assert!(
        late.iter()
            .any(|w| w.contains("not a function @ callMissing (")),
        "{warnings:?}"
    );
    assert!(
        late.iter()
            .any(|w| w.contains("undefinedName") && w.contains(" @ ")),
        "{warnings:?}"
    );
    // A message the page wrote itself is shown as written.
    assert!(
        late.iter().any(|w| *w == "Timer callback: plain failure"),
        "{warnings:?}"
    );
}

#[test]
fn a_handler_that_is_not_a_script_costs_the_page_only_itself() {
    let broken = r"<a onclick='f(\'>x</a>".repeat(40);
    let source = format!(
        "{broken}<a id=good onclick=\"this.textContent='pressed'\">good</a><p id=out>before</p>\
         <script>const all=document.querySelectorAll('a');\
         const inside=document.createElement('div');inside.innerHTML='<b onclick=\"(\">kept</b>';\
         good.click();out.textContent='ran '+(all[0].onclick===null)+' '+good.textContent+' '\
         +inside.textContent;</script>"
    );
    let session = Session::new(source.as_bytes(), &Default::default()).unwrap();
    let page = crate::engine::render(&session.snapshot().unwrap(), 100).unwrap();
    assert!(
        page.text().contains("ran true pressed kept"),
        "{}",
        page.text()
    );
    // Forty of the same are told once.
    assert_eq!(session.warnings.len(), 1, "{:?}", session.warnings);
    assert!(session.warnings[0].contains("onclick skipped"));
}

/// The page as both layouts draw it, and its session.
fn drawn_both(session: &Session) -> [crate::engine::Page; 2] {
    let html = session.snapshot().unwrap();
    [false, true].map(|new_layout| {
        let mut parsed =
            crate::engine::ParsedDocument::parse(&html, crate::limits::ResourceMode::Standard)
                .unwrap();
        parsed.new_layout = new_layout;
        let none = Default::default();
        let sources = crate::css_import::Sources {
            raw: &none,
            expanded: &none,
        };
        let page =
            crate::engine::render_parsed(&parsed, 200, sources, "https://a.test/", &[]).unwrap();
        page.validate().unwrap();
        page
    })
}

#[test]
fn elements_that_scripts_made_into_buttons_have_a_number() {
    let long = "word ".repeat(80);
    let html = format!(
        "<div id=root><div role=button tabindex=0 id=go><b id=deep class=p>Go</b></div>\
         <div role=button aria-disabled=true>Off</div>\
         <div role=checkbox aria-checked=true>Remember</div>\
         <div role=switch aria-checked=false aria-label=Dark></div>\
         <div role=button><a href=/x>Inner</a></div>\
         <div role=button></div>\
         <div role=note>Note</div></div>\
         <style>.p{{cursor:url(x.png),pointer}}</style>\
         <div id=own class=p>Own</div><p id=quiet>Quiet</p><div id=long class=p>{long}</div><div id=wrap class=p><button>Real</button></div>\
         <p>Plain</p>\
         <script>const on=(id,f)=>document.getElementById(id).addEventListener('click',f);\
         on('root',e=>{{if(e.target.closest('#go'))go.textContent='Went';}});\
         for(const id of ['own','quiet','long','wrap','deep'])on(id,()=>{{}});</script>"
    );
    let mut session = Session::new(html.as_bytes(), &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    for page in drawn_both(&session) {
        // The older layout writes one more space before a name that is only spoken.
        let text = page.text().replace("  ", " ");
        for part in [
            "[1]Go",
            "[2][x] Remember",
            "[3][ ] Dark",
            "[4]Inner",
            "[5]Own",
            "[6]Real",
        ] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert_eq!(page.links.len(), 6, "{text}");
        assert!(page.links[0].click_only);
    }
    let node = drawn_both(&session)[1].links[0].node_id.unwrap();
    session.event(node, "click", None).unwrap();
    assert!(drawn_both(&session)[1].text().contains("[1]Went"));
}

#[test]
fn a_role_that_no_script_listens_to_has_no_number() {
    let session = Session::new(
        b"<div role=button>Dead</div><a role=button>Dead</a><script>1</script>",
        &Default::default(),
    )
    .unwrap();
    for page in drawn_both(&session) {
        assert!(page.links.is_empty(), "{}", page.text());
    }
}

#[test]
fn one_listener_for_the_whole_page_serves_what_shows_a_pointer() {
    let html = b"<style>.tab,.card,.card i{cursor:pointer}</style>\
        <div class=tab><b class=tab>Phones</b></div><div class=tab></div><div>Words</div>\
        <div class=card><i>Card</i> <a href=/x>link</a></div>\
        <div tabindex=0 id=own>Own</div><div tabindex=-1>Not reachable</div>\
        <script>document.addEventListener('click',e=>{const tab=e.target.closest('.tab');\
          if(tab)tab.textContent='Chosen';});own.onclick=()=>{};</script>";
    let mut session = Session::new(html, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    for page in drawn_both(&session) {
        let text = page.text();
        assert!(text.contains("[1]Phones"), "{text}");
        assert!(text.contains("[3]Own"), "{text}");
        assert_eq!(page.links.len(), 3, "{text}");
    }
    let node = drawn_both(&session)[1].links[0].node_id.unwrap();
    session.event(node, "click", None).unwrap();
    assert!(drawn_both(&session)[1].text().contains("[1]Chosen"));
}

#[test]
fn a_press_sends_what_a_pointer_does_and_then_the_click() {
    let html = b"<div id=menu role=button tabindex=0>Menu</div><p id=log></p>\
        <input id=field><button id=tool>Bold</button><button id=quiet>Quiet</button>\
        <script>const seen=[];let step=0;\
        const say=e=>{seen.push(e.type+':'+e.detail+':'+e.buttons+(e.isTrusted?'':'!')+(e.pointerType||''));\
          Promise.resolve().then(()=>{log.textContent=seen.join(' ')+' '+(++step);});};\
        for(const type of ['pointerdown','mousedown','pointerup','mouseup','click'])menu.addEventListener(type,say);\
        menu.addEventListener('pointerdown',e=>{menu.setPointerCapture(e.pointerId);\
          if(!menu.hasPointerCapture(1))throw new Error('capture');});\
        menu.addEventListener('click',()=>{if(menu.hasPointerCapture(1))throw new Error('released');\
          try{menu.setPointerCapture(1);}catch(e){seen.push(e.name);}});\
        tool.onmousedown=e=>e.preventDefault();tool.onclick=()=>{log.textContent=document.activeElement.id;};\
        quiet.onpointerdown=e=>e.preventDefault();\
        quiet.onmousedown=quiet.onmouseup=()=>{log.textContent='not quiet';};\
        quiet.onclick=()=>{log.textContent+=' clicked';};</script>";
    let mut session = Session::new(html, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let node = |session: &Session, id: &str| -> usize {
        let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
        let document = scraper::Html::parse_document(&html);
        let selector = scraper::Selector::parse(&format!("#{id}")).unwrap();
        let found = document.select(&selector).next().unwrap();
        found.attr("data-metis-node-id").unwrap().parse().unwrap()
    };
    let log = |session: &Session| drawn_both(session)[1].text();
    let press = |session: &mut Session, id: &str| {
        let target = node(session, id);
        session.event(target, "click", None).unwrap();
        assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    };
    press(&mut session, "menu");
    let text = log(&session);
    assert!(
        text.contains(
            "pointerdown:0:1mouse mousedown:1:1 pointerup:0:0mouse mouseup:1:0 click:1:0mouse \
             NotFoundError 5"
        ),
        "{text}"
    );
    // A toolbar button that keeps the caret in the field keeps it.
    press(&mut session, "field");
    press(&mut session, "tool");
    assert!(log(&session).contains("field"), "{}", log(&session));
    press(&mut session, "quiet");
    assert!(log(&session).contains("field clicked"), "{}", log(&session));
}

#[test]
fn escape_asks_the_page_and_then_closes_the_last_panel_or_dialog() {
    let html = b"<p id=log></p><div id=menu role=menu>Item</div><div id=panel popover>Panel</div>\
        <dialog id=box>Box<button>Inside</button></dialog><script>const seen=[],item=menu;\
        const say=text=>{seen.push(text);log.textContent=seen.join(' ');};\
        addEventListener('keyup',e=>say('up:'+e.key));\
        addEventListener('keydown',e=>{if(e.key!=='Escape' || e.keyCode!==27 || !e.isTrusted)throw new Error('key');\
          if(item.isConnected){item.remove();e.preventDefault();say('menu');}});\
        let keep=true;box.oncancel=e=>{if(keep){keep=false;e.preventDefault();say('kept');}};\
        box.onclose=()=>say('closed');\
        box.showModal();panel.showPopover();</script>";
    let mut session = Session::new(html, &Default::default()).unwrap();
    let state = |session: &Session| {
        let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
        let open = html.contains("<dialog") && html.contains(" open=");
        (html.contains("data-metis-popover"), open)
    };
    assert_eq!(state(&session), (true, true));
    assert!(
        session.event(0, "escape", None).unwrap(),
        "the page took it"
    );
    assert_eq!(state(&session), (true, true));
    assert!(!session.event(0, "escape", None).unwrap());
    assert_eq!(state(&session), (false, true));
    session.event(0, "escape", None).unwrap();
    assert_eq!(state(&session), (false, true));
    session.event(0, "escape", None).unwrap();
    session.tick(50).unwrap();
    assert_eq!(state(&session), (false, false));
    // Nothing is open any more.
    session.event(0, "escape", None).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 200).unwrap();
    let text = page.text();
    assert!(
        text.contains("menu up:Escape up:Escape kept up:Escape")
            && text.matches("closed").count() == 1,
        "{text}"
    );
}

#[test]
fn listener_methods_taken_off_their_object_act_on_the_window() {
    let mut session = Session::new(
        b"<p id=result>pending</p><script>
          const add=EventTarget.prototype.addEventListener, remove=EventTarget.prototype.removeEventListener;
          const fire=EventTarget.prototype.dispatchEvent;
          let heard=0; const listen=()=>heard++;
          add('ping',listen); add.call(null,'pong',listen);
          fire(new Event('ping')); window.dispatchEvent(new Event('pong'));
          remove('ping',listen); fire.call(undefined,new Event('ping'));
          let refused=0;
          for(const other of [{},1,'x'])try{add.call(other,'ping',listen)}catch(e){if(e instanceof TypeError)refused++}
          document.getElementById('result').textContent='heard '+heard+' refused '+refused;
        </script>",
        &Default::default(),
    )
    .unwrap();
    session.tick(100).unwrap();
    let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
    assert!(html.contains("heard 2 refused 3"), "{html}");
}
