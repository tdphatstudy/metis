use super::*;

fn session(script: &str) -> Session {
    let html=format!("<button id='start'>Start port</button><p id='result'>Waiting for messages</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}</script>");
    let session = Session::new(html.as_bytes(), &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    session
}
fn text(session: &Session) -> String {
    crate::engine::render(&session.snapshot().unwrap(), 110)
        .unwrap()
        .text()
}
fn clean(session: &Session) {
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn channel_tasks_are_async_fifo_bidirectional_and_checkpoint_promises_between_messages() {
    let mut s = session(
        r#"
      const channel=new MessageChannel(),trace=[];const output=document.getElementById('result');
      check(channel.port1 instanceof MessagePort && channel.port1 instanceof EventTarget && channel.port1!==channel.port2,'real ports');
      channel.port1.onmessage=function(event){
        check(this===channel.port1 && event instanceof MessageEvent && event instanceof Event && event.isTrusted && event.target===this && event.currentTarget===this,'message identity and trust');
        check(event.origin==='' && event.lastEventId==='' && event.source===null && event.ports.length===0 && Object.isFrozen(event.ports) && !event.bubbles && !event.cancelable && !event.composed,'port event defaults');
        if(event.data===2)check(trace[trace.length-1]==='micro:1','microtasks before next message task');
        trace.push('one:'+event.data);if(event.data===1)channel.port1.postMessage('reply');
        Promise.resolve().then(()=>trace.push('micro:'+event.data));output.textContent=trace.join(',');
      };
      channel.port2.onmessage=function(event){trace.push('two:'+event.data);output.textContent=trace.join(',');};
      channel.port2.postMessage(1);channel.port2.postMessage(2);trace.push('sync');Promise.resolve().then(()=>trace.push('promise'));
      check(trace.join(',')==='sync','posting never dispatches synchronously');
    "#,
    );
    assert!(text(&s).contains("Waiting for messages"));
    assert!(s.has_timers().unwrap());
    for time in 1..=3 {
        s.tick(time).unwrap();
        clean(&s);
    }
    assert!(text(&s).contains("sync,promise,one:1,micro:1,one:2,micro:2,two:reply"));
    assert!(!s.has_timers().unwrap());
}

#[test]
fn queues_pause_until_start_and_setting_onmessage_even_null_enables_delivery() {
    let mut s = session(
        r#"
      const paused=new MessageChannel(),enabled=new MessageChannel(),output=document.getElementById('result');
      paused.port1.addEventListener('message',event=>output.textContent='Paused message delivered: '+event.data);
      paused.port1.onmessageerror=()=>{throw new Error('not a start operation');};paused.port2.postMessage('ready');
      enabled.port1.onmessage=null;enabled.port1.addEventListener('message',()=>output.textContent='Null handler enabled queue');enabled.port2.postMessage(null);
      document.getElementById('start').onclick=()=>paused.port1.start();
    "#,
    );
    s.tick(1).unwrap();
    assert!(text(&s).contains("Null handler enabled queue"));
    assert!(!s.has_timers().unwrap());
    let snapshot = s.snapshot().unwrap();
    let parsed = Html::parse_document(std::str::from_utf8(&snapshot).unwrap());
    let id = parsed
        .select(&Selector::parse("#start").unwrap())
        .next()
        .unwrap()
        .value()
        .attr("data-metis-node-id")
        .unwrap()
        .parse()
        .unwrap();
    s.event(id, "click", None).unwrap();
    assert!(s.has_timers().unwrap());
    s.tick(2).unwrap();
    clean(&s);
    assert!(text(&s).contains("Paused message delivered: ready"));
    assert!(!s.has_timers().unwrap());
}

#[test]
fn cloned_payloads_preserve_cycles_maps_sets_views_and_primitives_without_sharing_sender_data() {
    let mut s = session(
        r#"
      const channel=new MessageChannel(),shared={value:1},buffer=new ArrayBuffer(16),bytes=new Uint8Array(buffer);bytes[2]=42;
      const payload={a:shared,b:shared,buffer,view:new Uint8Array(buffer,2,4),dataView:new DataView(buffer,4,4),array:[,undefined,NaN,Infinity,-0,7n],date:new Date(123),regex:/ab/giu,plain:Object.create(null)};
      payload.self=payload;payload.map=new Map([[shared,payload]]);payload.set=new Set([shared]);payload.regex.lastIndex=9;
      Object.defineProperty(payload,'__proto__',{value:{safe:true},enumerable:true});Object.defineProperty(payload,'hidden',{value:8});payload[Symbol('ignored')]=9;
      let calls=0;channel.port1.onmessage=event=>{
        if(++calls===2){check(event.data===undefined,'undefined survives platform delivery');document.getElementById('result').textContent='Cloned graph verified';return;}
        const data=event.data;
        check(data!==payload && data.a!==shared && data.a===data.b && data.self===data && data.a.value===1,'cycles and repeated references');
        check(data.map instanceof Map && data.map.get(data.a)===data && data.set instanceof Set && data.set.has(data.a),'Map/Set references');
        check(data.buffer!==buffer && data.view.buffer===data.buffer && data.dataView.buffer===data.buffer && data.view.byteOffset===2 && data.view.length===4 && data.view[0]===42,'copied buffer and shared view topology');
        check(!(0 in data.array) && data.array[1]===undefined && Number.isNaN(data.array[2]) && data.array[3]===Infinity && Object.is(data.array[4],-0) && data.array[5]===7n,'holes and special primitive values');
        check(data.date.getTime()===123 && data.regex.source==='ab' && data.regex.flags==='giu' && data.regex.lastIndex===0,'Date and RegExp state');
        check(Object.getPrototypeOf(data)===Object.prototype && Object.getPrototypeOf(data.plain)===Object.prototype && Object.hasOwn(data,'__proto__') && data.__proto__.safe && !Object.hasOwn(data,'hidden') && Object.getOwnPropertySymbols(data).length===0,'ordinary properties without prototype pollution');
      };
      channel.port2.postMessage(payload);channel.port2.postMessage(undefined);shared.value=99;bytes[2]=88;payload.date.setTime(456);
    "#,
    );
    s.tick(1).unwrap();
    s.tick(2).unwrap();
    clean(&s);
    assert!(text(&s).contains("Cloned graph verified"));
}

#[test]
fn message_event_constructor_and_legacy_initialization_preserve_data_and_readonly_metadata() {
    let s = session(
        r#"
      const channel=new MessageChannel(),data={value:1},ports=[channel.port1],order=[];
      const options={get bubbles(){order.push('bubbles');return true;},get cancelable(){order.push('cancelable');return true;},get composed(){order.push('composed');return true;},get data(){order.push('data');return data;},get lastEventId(){order.push('id');return 'last';},get origin(){order.push('origin');return 'a\uD800b';},get ports(){order.push('ports');return ports;},get source(){order.push('source');return channel.port2;}};
      const event=new MessageEvent('message',options);ports.length=0;
      check(order.join(',')==='bubbles,cancelable,composed,data,id,origin,ports,source','dictionary members read once in WebIDL order');
      check(event.data===data && event.origin==='a\uFFFDb' && event.lastEventId==='last' && event.source===channel.port2 && event.ports[0]===channel.port1 && Object.isFrozen(event.ports) && !event.isTrusted,'constructor data and conversions');
      check(Object.prototype.toString.call(event)==='[object MessageEvent]','interface tag');
      for(const field of ['data','origin','lastEventId','source','ports'])reject(()=>{'use strict';event[field]=0;},'TypeError');
      reject(()=>new MessageEvent(),'TypeError');reject(()=>new MessageEvent('x',{source:{}}),'TypeError');reject(()=>new MessageEvent('x',{ports:[{}]}),'TypeError');reject(()=>new MessageEvent('x',{origin:Symbol()}),'TypeError');
      reject(()=>Object.getOwnPropertyDescriptor(MessageEvent.prototype,'data').get.call(Object.create(MessageEvent.prototype)),'TypeError');
      const legacy=document.createEvent('MessageEvent');reject(()=>channel.port1.dispatchEvent(legacy),'InvalidStateError');
      legacy.initMessageEvent('legacy',true,true,data,'example','id',window,[channel.port2]);
      channel.port1.addEventListener('legacy',event=>{event.initMessageEvent('changed',false,false,9);check(event.type==='legacy' && event.data===data && event.source===window,'legacy init ignored during dispatch');});
      channel.port1.dispatchEvent(legacy);legacy.initMessageEvent('after',false,false,9);check(legacy.data===9 && legacy.type==='after' && legacy.source===null && !legacy.isTrusted,'legacy reset after dispatch');
      document.getElementById('result').textContent='MessageEvent verified';
    "#,
    );
    assert!(text(&s).contains("MessageEvent verified"));
}

#[test]
fn invalid_or_oversized_messages_and_transfers_fail_without_enqueuing() {
    let mut s = session(
        r#"
      const channel=new MessageChannel(),port=channel.port2,buffer=new ArrayBuffer(8);let received=0;
      channel.port1.onmessage=event=>{check(++received===1 && event.data==='valid','failed messages were not queued');document.getElementById('result').textContent='Clone failure recovery';};
      for(const value of [()=>{},Symbol(),document,channel.port1,new Event('x')])reject(()=>port.postMessage(value),'DataCloneError');
      reject(()=>port.postMessage(),'TypeError');reject(()=>port.postMessage(1,7),'TypeError');reject(()=>port.postMessage(1,{transfer:null}),'TypeError');
      reject(()=>port.postMessage(1,[port]),'DataCloneError');reject(()=>port.postMessage(1,[buffer,buffer]),'DataCloneError');reject(()=>port.postMessage(1,[{}]),'DataCloneError');reject(()=>port.postMessage([buffer,()=>1],[buffer]),'DataCloneError');reject(()=>port.postMessage(1,[new ArrayBuffer(300000)]),'QuotaExceededError');check(buffer.byteLength===8,'a refused transfer does not detach');
      reject(()=>port.postMessage('x'.repeat(140000)),'QuotaExceededError');reject(()=>port.postMessage(new RegExp('a'.repeat(131100))),'QuotaExceededError');reject(()=>port.postMessage(new Array(5000)),'QuotaExceededError');
      let deep={};for(let index=0;index<70;index++)deep={next:deep};reject(()=>port.postMessage(deep),'QuotaExceededError');
      class Unsupported extends WeakMap{}
      for(const value of [new Unsupported(),new WeakSet(),new Blob(),Promise.resolve('ok')])
        reject(()=>port.postMessage(value),'NotSupportedError');
      class HasCallback {constructor(){this.callback=()=>42;}}
      reject(()=>port.postMessage(new HasCallback()),'DataCloneError');
      reject(()=>port.postMessage({get value(){throw new SyntaxError('getter');}}),'SyntaxError');
      port.postMessage('valid');
    "#,
    );
    s.tick(1).unwrap();
    clean(&s);
    assert!(text(&s).contains("Clone failure recovery"));
    assert!(!s.has_timers().unwrap());
}

#[test]
fn queue_count_and_byte_limits_recover_as_messages_are_consumed() {
    for (setup,count) in [
        ("const payload=null;for(let index=0;index<128;index++)channel.port2.postMessage(payload);reject(()=>channel.port2.postMessage(payload),'QuotaExceededError');",129),
        ("const payload='x'.repeat(60000);for(let index=0;index<8;index++)channel.port2.postMessage(payload);reject(()=>channel.port2.postMessage(payload),'QuotaExceededError');",9),
    ] {
        let mut s=session(&format!(r#"const channel=new MessageChannel();let count=0;channel.port1.onmessage=()=>{{if(++count===1)channel.port2.postMessage(payload);if(count==={count}){{channel.port1.close();channel.port2.close();document.getElementById('result').textContent='Queue quota recovered';}}}};{setup}"#));
        for time in 1..=count {s.tick(time).unwrap();}
        clean(&s);assert!(text(&s).contains("Queue quota recovered"));assert!(!s.has_timers().unwrap());
    }
}

#[test]
fn port_brands_channel_admission_and_close_cancel_incoming_but_preserve_posted_outbound_tasks() {
    let mut s = session(
        r#"
      const channels=[];for(let index=0;index<64;index++)channels.push(new MessageChannel());reject(()=>new MessageChannel(),'QuotaExceededError');
      channels[0].port1.close();channels[0].port2.close();const channel=new MessageChannel();
      reject(()=>new MessagePort(),'TypeError');reject(()=>MessageChannel(),'TypeError');
      reject(()=>Object.getOwnPropertyDescriptor(MessageChannel.prototype,'port1').get.call({}),'TypeError');
      const forged=Object.create(MessagePort.prototype);for(const name of ['postMessage','start','close'])reject(()=>MessagePort.prototype[name].call(forged,null),'TypeError');
      reject(()=>{'use strict';channel.port1=forged;},'TypeError');
      channel.port1.onmessage=()=>{throw new Error('Closed incoming task delivered');};
      channel.port2.onmessage=event=>{check(event.data==='outbound queued','new traffic after close was ignored');channel.port2.close();document.getElementById('result').textContent='Closed channel verified';};
      channel.port2.postMessage('cancelled incoming');channel.port1.postMessage('outbound queued');channel.port1.close();channel.port1.start();channel.port2.postMessage('ignored');reject(()=>channel.port1.postMessage(()=>{}),'DataCloneError');
      for(const item of channels){item.port1.close();item.port2.close();}
    "#,
    );
    s.tick(1).unwrap();
    clean(&s);
    assert!(text(&s).contains("Closed channel verified"));
    assert!(!s.has_timers().unwrap());
}

#[test]
fn looping_message_callback_cannot_swallow_the_worker_execution_deadline() {
    let mut s=session("const channel=new MessageChannel();channel.port1.onmessage=()=>{try{while(true){}}catch(error){}};channel.port2.postMessage(null);");
    let error = s.tick(1).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("JavaScript execution deadline exceeded"),
        "{error:#}"
    );
}

#[test]
fn message_ports_and_event_allocation_ignore_public_constructor_and_intrinsic_replacements() {
    let mut s = session(
        r#"
      const NativeChannel=MessageChannel,NativePort=MessagePort,NativeMessage=MessageEvent,channel=new MessageChannel();
      const get=WeakMap.prototype.get,set=WeakMap.prototype.set,has=WeakMap.prototype.has,create=Object.create,apply=Reflect.apply,parent=Object.getPrototypeOf(NativeMessage);let intercepted=0;
      const trap=()=>{intercepted++;throw new Error('Private message operation intercepted');};
      channel.port1.onmessage=event=>{
        try{check(event instanceof NativeMessage && event.data.value==='intact' && event.isTrusted && intercepted===0,'captured private operations and event identity');}
        finally{WeakMap.prototype.get=get;WeakMap.prototype.set=set;WeakMap.prototype.has=has;Object.create=create;Reflect.apply=apply;Object.setPrototypeOf(NativeMessage,parent);MessageChannel=NativeChannel;MessagePort=NativePort;MessageEvent=NativeMessage;}
        document.getElementById('result').textContent='Private message state verified';
      };
      WeakMap.prototype.get=WeakMap.prototype.set=WeakMap.prototype.has=trap;Object.create=trap;Reflect.apply=trap;
      Object.setPrototypeOf(NativeMessage,trap);MessageChannel=MessagePort=MessageEvent=trap;
      const another=new NativeChannel(),synthetic=new NativeMessage('synthetic',{source:another.port1,ports:[another.port2]});
      check(synthetic instanceof NativeMessage && synthetic.source===another.port1 && synthetic.ports[0]===another.port2 && !synthetic.isTrusted,'public constructor does not invoke mutable super');
      another.port1.close();another.port2.close();channel.port2.postMessage({value:'intact'});
      check(typeof __metisMessagingFactory==='undefined' && typeof __metisMessageCloneFactory==='undefined','private factories removed');
    "#,
    );
    s.tick(1).unwrap();
    clean(&s);
    assert!(text(&s).contains("Private message state verified"));
}

#[test]
fn callback_errors_do_not_stop_later_messages_or_reposting_and_diagnostics_are_bounded() {
    let mut s = session(
        r#"
      const first=new MessageChannel(),second=new MessageChannel();let count=0;
      first.port1.onmessage=()=>{throw new Error('message callback recovered');};
      second.port1.onmessage=event=>{check(event.data===++count,'remaining queue order');if(count<3)second.port2.postMessage(count+1);else document.getElementById('result').textContent='Message callback recovery';};
      first.port2.postMessage(null);second.port2.postMessage(1);
    "#,
    );
    for time in 1..=4 {
        s.tick(time).unwrap();
    }
    assert!(text(&s).contains("Message callback recovery"));
    assert_eq!(
        s.warnings,
        vec!["Event listener: message callback recovered"]
    );
    assert!(!s.has_timers().unwrap());
}

#[test]
fn closing_paused_ports_releases_queued_byte_quota_without_delivering_cancelled_data() {
    let mut s = session(
        r#"
      const paused=new MessageChannel(),payload='x'.repeat(60000);
      for(let index=0;index<8;index++)paused.port2.postMessage(payload);
      paused.port1.close();paused.port2.close();
      const next=new MessageChannel();next.port1.onmessage=event=>{check(event.data===payload,'new channel payload');document.getElementById('result').textContent='Closed queue quota recovered';};next.port2.postMessage(payload);
    "#,
    );
    s.tick(1).unwrap();
    clean(&s);
    assert!(text(&s).contains("Closed queue quota recovered"));
    assert!(!s.has_timers().unwrap());
}

#[test]
fn window_post_message_delivers_a_task_with_the_documents_origin_and_honours_the_target() {
    let mut s = session(
        r#"
      const output=document.getElementById('result'),seen=[];
      window.addEventListener('message',event=>{
        check(event instanceof MessageEvent && event.isTrusted && event.source===window && event.target===window,'window message identity');
        check(event.origin===location.origin && event.origin!=='','the origin is the documents');
        seen.push(JSON.stringify(event.data));output.textContent='got '+seen.join(',');
      });
      window.postMessage({a:[1,2]},'*');
      window.postMessage('same','/');
      window.postMessage('other','https://elsewhere.example');
      window.postMessage('options',{targetOrigin:'*'});
      check(seen.length===0,'posting never dispatches synchronously');
      reject(()=>window.postMessage(),'TypeError');
      reject(()=>window.postMessage('x','not a url'),'SyntaxError');
      reject(()=>window.postMessage(()=>1,'*'),'DataCloneError');
    "#,
    );
    for time in 1..=6 {
        s.tick(time).unwrap();
    }
    clean(&s);
    let rendered = text(&s);
    assert!(
        rendered.contains(r#"got {"a":[1,2]},"same","options""#),
        "{rendered}"
    );
    assert!(!rendered.contains("other"), "{rendered}");
}

#[test]
fn application_state_is_copied_as_plain_data_without_the_prototype() {
    let mut s = session(
        r#"
      class Route {
        constructor(){this.title='read';this.meta={id:3};this.self=this;}
        method(){throw Error('method called');}
        get inherited(){throw Error('prototype getter called');}
      }
      Object.defineProperty(Route.prototype,'constructor',{get(){throw Error('constructor read');}});
      const route=new Route();
      Object.defineProperty(route,'hidden',{value:()=>0});
      Object.defineProperty(route,'__proto__',{value:{token:1},enumerable:true});
      function verify(copy){
        check(Object.getPrototypeOf(copy)===Object.prototype && copy.method===undefined && copy.inherited===undefined,'plain data');
        check(copy!==route && copy.self===copy && copy.title==='read' && copy.meta.id===3 && copy.hidden===undefined,'independent graph');
        check(copy.__proto__.token===1 && copy.token===undefined,'own proto key');
      }
      verify(structuredClone(route));
      history.replaceState(route,'');
      const channel=new MessageChannel();
      channel.port1.onmessage=e=>{
        verify(e.data);
        document.getElementById('result').textContent='Copied application route';
      };
      channel.port2.postMessage(route);
      route.meta.id=4;route.title='write';
      verify(history.state);
      let deep={};for(let i=0;i<68;i++)deep=Object.create(deep);
      reject(()=>structuredClone(deep),'QuotaExceededError');
      reject(()=>history.replaceState({bad:document.body},''),'DataCloneError');
      verify(history.state);
        "#,
    );
    s.tick(1).unwrap();
    clean(&s);
    assert!(text(&s).contains("Copied application route"));
}

#[test]
fn ports_and_buffers_change_hands_with_a_message() {
    let mut s = session(
        r#"
      const main=new MessageChannel(),side=new MessageChannel(),done=[];
      const buffer=new Uint8Array([1,2,3]).buffer,given=side.port2;
      side.port1.postMessage('early');
      main.port2.onmessage=event=>{
        const {port,bytes}=event.data;
        check(port instanceof MessagePort && port!==given && event.ports.length===1 && event.ports[0]===port,'the port arrives once');
        check(new Uint8Array(bytes).join()==='1,2,3','so do the bytes');
        port.onmessage=message=>{done.push(message.data);if(done.length===2)port.postMessage('answer');};
      };
      main.port1.postMessage({port:given,bytes:buffer},[given,buffer]);
      check(buffer.byteLength===0,'the buffer is gone here');
      given.onmessage=()=>{throw new Error('a port given away hears nothing');};
      given.postMessage('lost');
      reject(()=>main.port1.postMessage(0,[given]),'DataCloneError');reject(()=>main.port1.postMessage(0,[buffer]),'DataCloneError');
      side.port1.postMessage('late');
      side.port1.onmessage=event=>{check(event.data==='answer' && done.join()==='early,late','order '+done);seen();};
      let ready=0;const seen=()=>{if(++ready===2)document.getElementById('result').textContent='Everything changed hands';};
      const outer=new MessageChannel();
      window.addEventListener('message',event=>{if(event.data!=='init')return;event.ports[0].postMessage('from the window');});
      outer.port1.onmessage=event=>{check(event.data==='from the window','window');seen();};
      window.postMessage('init','*',[outer.port2]);
      const loop=new MessageChannel();loop.port1.postMessage('through itself',[loop.port2]);
      const own=new ArrayBuffer(4),copy=structuredClone({own},{transfer:[own]});check(own.byteLength===0 && copy.own.byteLength===4,'structuredClone');
      const frame=document.createElement('iframe');check(frame.sandbox.supports('allow-scripts') && !frame.sandbox.supports('allow-storage-access-by-user-activation'),'sandbox');
      reject(()=>document.body.classList.supports('a'),'TypeError');
    "#,
    );
    for _ in 0..12 {
        s.tick(1).unwrap();
    }
    clean(&s);
    assert!(
        text(&s).contains("Everything changed hands"),
        "{}",
        text(&s)
    );
}
