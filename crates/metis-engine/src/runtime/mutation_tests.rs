use super::*;

fn execute_case(fixture: &str, script: &str) -> (Vec<u8>, Vec<String>) {
    let source = format!(
        "<!doctype html>{fixture}<p id='mutation-result'>pending</p><script>\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};\
         {script}\
         </script>"
    );
    execute(source.as_bytes()).unwrap()
}

fn verify(fixture: &str, script: &str) {
    let (html, warnings) = execute_case(fixture, script);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation behavior verified"));
}

#[test]
fn text_content_updates_native_children_and_preserves_observer_batches() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'), live=host.childNodes;
        host.replaceChildren=()=>{throw Error('page override');};
        const observer=new MutationObserver(()=>{});
        observer.observe(host,{childList:true});
        host.textContent='first';
        const first=host.firstChild;
        host.textContent='second';
        const second=host.firstChild;
        host.textContent='';
        host.textContent='';
        const [add,replace,clear,...extra]=observer.takeRecords();
        check(!extra.length && add.addedNodes[0]===first && !add.removedNodes.length,'first insert');
        check(replace.addedNodes[0]===second && replace.removedNodes[0]===first,'single replacement record');
        check(!clear.addedNodes.length && clear.removedNodes[0]===second,'clear record');
        check(live===host.childNodes && !live.length && first.parentNode===null && second.parentNode===null,'live children');
        document.getElementById('mutation-result').textContent='Mutation behavior verified';
        "#,
    );
}

#[test]
fn attributes_batch_asynchronously_filter_and_deduplicate_overlapping_registrations() {
    verify(
        "<div id='host'><p id='child'>child</p></div>",
        r#"
        const host=document.getElementById('host'),child=document.getElementById('child');let calls=0,synchronous=true;
        const observer=new MutationObserver(function(records,actual){
          check(!synchronous && this===observer && actual===observer && records.length===3,'asynchronous callback identity/batch');calls++;
          check(records[0].oldValue===null && records[1].oldValue==='first' && records[2].oldValue==='first','old attribute values including equal-value write');
          for(const record of records){
            check(record instanceof MutationRecord && record.type==='attributes' && record.target===child && record.attributeName==='data-state' && record.attributeNamespace===null,'attribute record data');
            check(record.addedNodes.length===0 && record.removedNodes.length===0 && record.previousSibling===null && record.nextSibling===null,'attribute record non-child defaults');
          }
          observer.disconnect();check(calls===1 && child.getAttribute('data-state')===null,'single merged observer delivery');
          document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        observer.observe(host,{subtree:true,attributes:true,attributeOldValue:true,attributeFilter:['data-state']});
        observer.observe(child,{attributes:true,attributeFilter:['data-state']});
        child.setAttribute('DATA-STATE','first');child.setAttribute('data-state','first');child.removeAttribute('data-state');
        child.setAttribute('ignored','value');child.removeAttribute('missing');
        check(calls===0,'delivery must not run during setters');synchronous=false;
        "#,
    );
}

#[test]
fn character_data_changes_report_old_values_and_reach_rendered_dom() {
    verify(
        "<p id='host'>A😀B</p>",
        r#"
        const host=document.getElementById('host'),text=host.firstChild;
        const observer=new MutationObserver(records=>{
          check(records.length===4,'all CharacterData entry points observed');
          const expected=['A😀B','A😀B!','second','third'];
          for(let index=0;index<records.length;index++){
            const record=records[index];check(record.type==='characterData' && record.target===text && record.oldValue===expected[index],'character old value '+index);
            check(record.attributeName===null && record.attributeNamespace===null && record.addedNodes.length===0 && record.removedNodes.length===0,'character record defaults');
          }
          check(host.textContent==='Rendered observer text' && text instanceof Text,'actual DOM text retained');observer.disconnect();
          document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        observer.observe(host,{subtree:true,characterData:true,characterDataOldValue:true});
        text.appendData('!');text.nodeValue='second';text.data='third';text.textContent='Rendered observer text';
        "#,
    );
}

#[test]
fn fragment_insertions_removals_and_moves_keep_static_child_records() {
    verify(
        "<div id='host'><b id='anchor'>anchor</b></div><section id='other'></section>",
        r#"
        const host=document.getElementById('host'),anchor=document.getElementById('anchor'),other=document.getElementById('other');
        const first=document.createElement('i'),second=document.createElement('em'),fragment=document.createDocumentFragment();
        first.textContent='first';second.textContent='second';fragment.append(first,second);
        const observer=new MutationObserver(records=>{
          check(records.length===3,'fragment batch plus two removals');
          const inserted=records[0];check(inserted.type==='childList' && inserted.target===host && inserted.addedNodes.length===2 && inserted.addedNodes[0]===first && inserted.addedNodes[1]===second && inserted.removedNodes.length===0,'combined fragment insertion');
          check(inserted.previousSibling===null && inserted.nextSibling===anchor,'fragment insertion boundary');
          const removed=records[1];check(removed.removedNodes.length===1 && removed.removedNodes[0]===second && removed.previousSibling===first && removed.nextSibling===anchor,'removal boundaries');
          check(records[2].removedNodes[0]===first && records[2].previousSibling===null && records[2].nextSibling===anchor,'move source record');
          check(inserted.addedNodes.length===2 && inserted.addedNodes[0].parentNode===other && second.parentNode===null,'static identity list survives later tree changes');
          check(inserted.oldValue===null && inserted.attributeName===null && inserted.attributeNamespace===null,'child record defaults');
          reject(()=>{'use strict';inserted.target=other;},'TypeError');
          reject(()=>Object.getOwnPropertyDescriptor(MutationRecord.prototype,'type').get.call({}),'TypeError');
          observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        observer.observe(host,{childList:true});host.insertBefore(fragment,anchor);host.removeChild(second);other.append(first);
        "#,
    );
}

#[test]
fn replacement_operations_queue_combined_child_records() {
    verify(
        "<div id='host'><b id='old'>old</b><i id='tail'>tail</i></div>",
        r#"
        const host=document.getElementById('host'),old=document.getElementById('old'),tail=document.getElementById('tail');
        const replacement=document.createElement('strong'),first=document.createElement('p'),second=document.createElement('p');
        const observer=new MutationObserver(records=>{
          check(records.length===3,'each replacement operation queues a single child record');
          check(records[0].addedNodes.length===1 && records[0].addedNodes[0]===replacement && records[0].removedNodes.length===1 && records[0].removedNodes[0]===old && records[0].previousSibling===null && records[0].nextSibling===tail,'replaceChild combined record');
          check(records[1].addedNodes.length===2 && records[1].addedNodes[0]===first && records[1].addedNodes[1]===second && records[1].removedNodes.length===2 && records[1].removedNodes[0]===replacement && records[1].removedNodes[1]===tail,'replaceChildren combined record');
          check(records[1].previousSibling===null && records[1].nextSibling===null,'replaceChildren boundary defaults');
          check(records[2].addedNodes.length===0 && records[2].removedNodes.length===2 && records[2].removedNodes[0]===first && records[2].removedNodes[1]===second && host.childNodes.length===0,'empty replaceChildren removal');
          observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        observer.observe(host,{childList:true});host.replaceChild(replacement,old);host.replaceChildren(first,second);host.replaceChildren();
        "#,
    );
}

#[test]
fn subtree_fast_path_tracks_reobserve_disconnect_and_batch_detachment() {
    verify(
        "<div id='host'><b>one</b><i>two</i></div>",
        r#"
        const host=document.getElementById('host'),children=host.childNodes;
        const observer=new MutationObserver(()=>{throw new Error('records should be drained');});
        observer.observe(host,{attributes:true,subtree:true});
        observer.observe(host,{childList:true});
        const first=host.firstChild;first.remove();first.setAttribute('data-detached','ignored');
        check(observer.takeRecords().length===1,'reobserve removes old subtree registration');
        observer.observe(host,{attributes:true,childList:true,subtree:true});
        const second=host.firstChild;host.replaceChildren();second.setAttribute('data-detached','observed');
        let records=observer.takeRecords();
        check(host.childNodes===children && children.length===0 && second.parentNode===null,'batch removal preserves live collection and detaches nodes');
        check(records.length===2 && records[0].removedNodes[0]===second && records[1].target===second,'batch detachment retains transient subtree observations');
        observer.disconnect();
        const third=document.createElement('u');host.append(third);
        observer.observe(host,{attributes:true,subtree:true});third.remove();third.setAttribute('data-detached','again');
        records=observer.takeRecords();check(records.length===1 && records[0].target===third,'subtree registration recovers after disconnect');
        observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        "#,
    );
}

#[test]
fn take_records_disconnect_and_reobserve_change_delivery_without_leaving_old_options() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host');let calls=0;
        const observer=new MutationObserver(records=>{
          calls++;check(calls===1 && records.length===1 && records[0].attributeName==='data-final' && records[0].oldValue===null,'only new registration delivered');
          observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        observer.observe(host,{attributeOldValue:false});host.setAttribute('data-first','one');
        const taken=observer.takeRecords();check(taken.length===1 && taken[0].type==='attributes' && taken[0].oldValue===null && observer.takeRecords().length===0,'takeRecords drains static queue');
        observer.observe(host,{childList:true});host.setAttribute('data-first','two');check(observer.takeRecords().length===0,'reobserve replaces attributes option');
        host.append(document.createComment('pending child record'));observer.disconnect();check(observer.takeRecords().length===0,'disconnect discards queued records');
        host.setAttribute('data-final','before');observer.observe(host,{attributeFilter:['data-final']});host.removeAttribute('data-final');
        check(calls===0 && taken.length===1,'no synchronous or stale callback');
        "#,
    );
}

#[test]
fn observe_defaults_sequence_copying_and_invalid_calls_preserve_registration() {
    verify(
        "<div id='host'>text</div>",
        r#"
        const host=document.getElementById('host'),text=host.firstChild;
        reject(()=>new MutationObserver(),'TypeError');reject(()=>new MutationObserver({handleEvent(){}}),'TypeError');reject(()=>MutationObserver(()=>{}),'TypeError');reject(()=>new MutationRecord(),'TypeError');
        const observer=new MutationObserver(()=>{throw new Error('takeRecords should leave no callback work');});
        for(const receiver of [{},Object.create(MutationObserver.prototype),null]){
          reject(()=>MutationObserver.prototype.observe.call(receiver,host,{attributes:true}),'TypeError');
          reject(()=>MutationObserver.prototype.disconnect.call(receiver),'TypeError');reject(()=>MutationObserver.prototype.takeRecords.call(receiver),'TypeError');
        }
        reject(()=>observer.observe(),'TypeError');reject(()=>observer.observe({}, {attributes:true}),'TypeError');
        for(const options of [undefined,null,{},42,{subtree:true},{childList:true,attributes:false,attributeOldValue:true},{childList:true,attributes:false,attributeFilter:[]},{childList:true,characterData:false,characterDataOldValue:true},{attributeFilter:42},{attributeFilter:[Symbol()]}])reject(()=>observer.observe(host,options),'TypeError');
        const filter=['data-a'];observer.observe(host,{attributeFilter:filter});filter[0]='data-b';
        host.setAttribute('data-a','one');host.setAttribute('data-b','two');
        let records=observer.takeRecords();check(records.length===1 && records[0].attributeName==='data-a' && records[0].oldValue===null,'filter copied at observe and implied attributes');
        reject(()=>observer.observe(host,{attributes:false,attributeOldValue:true}),'TypeError');
        host.setAttribute('data-a','three');check(observer.takeRecords().length===1,'invalid reobserve preserves prior options');
        observer.observe(text,{characterDataOldValue:false});text.data='changed';records=observer.takeRecords();check(records.length===1 && records[0].type==='characterData' && records[0].oldValue===null,'characterDataOldValue false still implies characterData');
        observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        "#,
    );
}

#[test]
fn detached_subtree_mutations_survive_take_records_until_notification_then_expire() {
    verify(
        "<div id='host'><section id='branch'>original</section></div>",
        r#"
        const host=document.getElementById('host'),branch=document.getElementById('branch'),text=branch.firstChild;let calls=0;
        const observer=new MutationObserver(records=>{
          calls++;check(calls===1 && records.length===1 && records[0].type==='characterData' && records[0].target===text && records[0].oldValue==='detached','remaining detached record delivered');
          text.data='after-notification';check(observer.takeRecords().length===0,'transient registration removed before callback');
        });
        observer.observe(host,{subtree:true,childList:true,attributes:true,attributeOldValue:true,characterData:true,characterDataOldValue:true});
        branch.remove();text.data='detached';branch.setAttribute('data-detached','yes');
        const taken=observer.takeRecords();check(taken.length===3 && taken[0].type==='childList' && taken[0].removedNodes[0]===branch && taken[1].type==='characterData' && taken[1].oldValue==='original' && taken[2].type==='attributes','takeRecords includes removed subtree changes');
        text.data='after-take';
        Promise.resolve().then(()=>{
          text.data='after-checkpoint';check(calls===1 && observer.takeRecords().length===0 && text.ownerDocument===document && !text.isConnected,'detached observation expires at notification');
          observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        "#,
    );
}

#[test]
fn transient_subtree_registration_expires_even_without_a_childlist_record() {
    verify(
        "<div id='host'><p id='branch'>branch</p></div>",
        r#"
        const host=document.getElementById('host'),branch=document.getElementById('branch');let calls=0;
        const observer=new MutationObserver(records=>{
          calls++;check(calls===1 && records.length===1 && records[0].target===host,'only attached mutation after expiry delivered');
          observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        observer.observe(host,{attributes:true,subtree:true});branch.remove();
        Promise.resolve().then(()=>{
          branch.setAttribute('detached','ignored');check(calls===0 && observer.takeRecords().length===0,'removal-only checkpoint clears transients without callback');
          host.setAttribute('attached','observed');
        });
        "#,
    );
}

#[test]
fn creation_order_promise_order_and_reentrant_mutations_use_current_observer_queues() {
    verify(
        "<div id='first'></div><div id='second'></div>",
        r#"
        const first=document.getElementById('first'),second=document.getElementById('second'),trace=[];let firstCalls=0,secondCalls=0;
        const observerA=new MutationObserver(records=>{
          firstCalls++;trace.push('A'+firstCalls);check(records.length===1,'A gets one mutation per round');
          if(firstCalls===1){second.setAttribute('from-a','two');first.setAttribute('again','second round');}
          else{
            check(firstCalls===2 && secondCalls===1 && trace.join(',')==='promise-before,A1,B2,promise-after,A2','creation/microtask order: '+trace.join(','));
            observerA.disconnect();observerB.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';
          }
        });
        const observerB=new MutationObserver(records=>{secondCalls++;trace.push('B'+records.length);check(secondCalls===1 && records.length===2,'later observer includes mutation queued by earlier observer');});
        observerA.observe(first,{attributes:true});observerB.observe(second,{attributes:true});
        Promise.resolve().then(()=>trace.push('promise-before'));
        second.setAttribute('initial','one');first.setAttribute('initial','one');
        Promise.resolve().then(()=>trace.push('promise-after'));
        "#,
    );
}

#[test]
fn observer_callback_failure_is_reported_without_stopping_other_observers() {
    let (html, warnings) = execute_case(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host');
        const failed=new MutationObserver(()=>{throw new Error('observer failure recovered');});
        const continued=new MutationObserver(records=>{check(records.length===1 && records[0].target===host,'unrelated observer still receives record');failed.disconnect();continued.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';});
        failed.observe(host,{attributes:true});continued.observe(host,{attributes:true});host.setAttribute('trigger','one');
        "#,
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("observer failure recovered")),
        "{warnings:?}"
    );
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation behavior verified"));
}

#[test]
fn reflected_attributes_styles_and_text_split_use_the_same_observation_path() {
    verify(
        "<p id='host'>split text</p>",
        r#"
        const host=document.getElementById('host'),text=host.firstChild;
        const observer=new MutationObserver(()=>{throw new Error('drained observer should not be called');});
        observer.observe(host,{subtree:true,attributes:true,attributeOldValue:true,characterData:true,characterDataOldValue:true,childList:true});
        host.className='one';host.checked=true;host.style.color='lime';host.style.setProperty('background-color','navy');
        const tail=text.splitText(6),records=observer.takeRecords();
        check(records.length===6,'reflected attributes, style and split records');
        check(records[0].attributeName==='class' && records[1].attributeName==='checked' && records[2].attributeName==='style' && records[3].attributeName==='style','reflector attribute names');
        check(records[2].oldValue===null && records[3].oldValue.includes('color: lime'),'style old values');
        check(records[4].type==='childList' && records[4].addedNodes.item(0)===tail && records[4].addedNodes.item(99)===null && records[4].previousSibling===text,'split insertion record');
        check(records[5].type==='characterData' && records[5].oldValue==='split text' && text.data==='split ' && tail.data==='text','split data record order');
        observer.disconnect();check(host.textContent==='split text','split text remains renderable');
        document.getElementById('mutation-result').textContent='Mutation behavior verified';
        "#,
    );
}

#[test]
fn observer_registration_limits_are_atomic_and_recover_after_disconnect() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'),observers=[];
        for(let index=0;index<512;index++){const observer=new MutationObserver(()=>{});observer.observe(host,{attributes:true});observers.push(observer);}
        const spare=new MutationObserver(()=>{});reject(()=>spare.observe(host,{attributes:true}),'QuotaExceededError');
        for(const observer of observers)observer.disconnect();spare.observe(host,{attributes:true});spare.disconnect();
        const observer=new MutationObserver(()=>{}),nodes=[];
        for(let index=0;index<1024;index++){const node=document.createElement('p');nodes.push(node);observer.observe(node,{attributes:true});}
        reject(()=>observer.observe(host,{attributes:true}),'QuotaExceededError');
        nodes[0].setAttribute('first','1');nodes[1023].setAttribute('last','1');host.setAttribute('excluded','1');
        check(observer.takeRecords().length===2,'failed registration leaves earlier targets registered');observer.disconnect();
        observer.observe(host,{attributes:true});host.setAttribute('recovered','yes');check(observer.takeRecords().length===1,'registration budget recovered');observer.disconnect();
        let closed=false;const filter={*[Symbol.iterator](){try{for(let index=0;index<129;index++)yield 'data-'+index;}finally{closed=true;}}};
        reject(()=>observer.observe(host,{attributeFilter:filter}),'QuotaExceededError');check(closed,'filter iterator closed on quota');
        reject(()=>observer.observe(host,{attributeFilter:{length:2}}),'TypeError');
        observer.observe(host,{attributes:true});host.setAttribute('still-usable','yes');check(observer.takeRecords().length===1,'filter failure leaves observer usable');observer.disconnect();
        document.getElementById('mutation-result').textContent='Mutation behavior verified';
        "#,
    );
}

#[test]
fn pending_record_overflow_disables_only_affected_observer_and_reports_failure() {
    let (html, warnings) = execute_case(
        "<div id='host'></div><p id='other'>other</p>",
        r#"
        const host=document.getElementById('host'),other=document.getElementById('other');
        const overflow=new MutationObserver(()=>{throw new Error('overflow callback must not claim complete delivery');});overflow.observe(host,{attributes:true});
        for(let index=0;index<1025;index++)host.setAttribute('value',''+index);
        check(overflow.takeRecords().length===0 && host.getAttribute('value')==='1024','overflow drops incomplete queue, retains actual DOM mutation');
        reject(()=>overflow.observe(host,{attributes:true}),'QuotaExceededError');overflow.disconnect();
        const continued=new MutationObserver(records=>{check(records.length===1 && records[0].target===other,'unrelated observer still works');continued.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';});
        continued.observe(other,{attributes:true});other.setAttribute('continue','yes');
    "#,
    );
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("Mutation observer disabled")),
        "{warnings:?}"
    );
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation behavior verified"));
}

#[test]
fn retained_old_text_and_transient_overflow_remain_bounded_and_observable() {
    let (html, warnings) = execute_case(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'),text=new Text('X'.repeat(1048577));host.append(text);
        const old=new MutationObserver(()=>{throw new Error('oversized text record delivered');});old.observe(text,{characterDataOldValue:true});text.data='short';
        reject(()=>old.observe(text,{characterData:true}),'QuotaExceededError');check(old.takeRecords().length===0,'oversized old text released');
        const branches=[];for(let index=0;index<257;index++){const branch=document.createElement('p');host.append(branch);branches.push(branch);}
        const transient=new MutationObserver(()=>{throw new Error('overflowed transient delivery');});transient.observe(host,{subtree:true,attributes:true});
        for(const branch of branches)branch.remove();reject(()=>transient.observe(host,{attributes:true}),'QuotaExceededError');
        const fresh=new MutationObserver(()=>{});fresh.observe(host,{attributes:true});host.id='recovery';check(fresh.takeRecords().length===1,'transient budget released for unrelated observer');fresh.disconnect();
        document.getElementById('mutation-result').textContent='Mutation behavior verified';
    "#,
    );
    assert_eq!(
        warnings
            .iter()
            .filter(|warning| warning.contains("Mutation observer disabled"))
            .count(),
        2,
        "{warnings:?}"
    );
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation behavior verified"));
}

#[test]
fn observer_private_state_and_scheduling_survive_intrinsic_and_species_replacements() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'),nativeThen=Promise.prototype.then,nativeGet=WeakMap.prototype.get,nativeSet=WeakMap.prototype.set;
        const arrayConstructor=Object.getOwnPropertyDescriptor(Array.prototype,'constructor'),promiseConstructor=Object.getOwnPropertyDescriptor(Promise.prototype,'constructor');
        let intercepted=0;
        const observer=new MutationObserver(records=>{check(records.length===1 && records[0].target===host && intercepted===0,'intrinsic tampering did not expose private state');observer.disconnect();document.getElementById('mutation-result').textContent='Mutation behavior verified';});
        try{
          WeakMap.prototype.get=WeakMap.prototype.set=function(){intercepted++;throw new Error('private WeakMap intercepted');};
          Promise.prototype.then=function(){intercepted++;throw new Error('scheduler intercepted');};
          Object.defineProperty(Promise.prototype,'constructor',{configurable:true,value:{[Symbol.species]:function(){intercepted++;throw new Error('promise species intercepted');}}});
          Object.defineProperty(Array.prototype,'constructor',{configurable:true,value:{[Symbol.species]:function(){intercepted++;throw new Error('private array species intercepted');}}});
          observer.observe(host,{attributes:true});host.setAttribute('safe','yes');
          const drained=observer.takeRecords();check(drained.length===1,'private record drain');observer.disconnect();observer.observe(host,{attributes:true});host.setAttribute('again','yes');
          reject(()=>MutationObserver.prototype.observe.call(Object.create(MutationObserver.prototype),host,{attributes:true}),'TypeError');
        }finally{WeakMap.prototype.get=nativeGet;WeakMap.prototype.set=nativeSet;Promise.prototype.then=nativeThen;Object.defineProperty(Array.prototype,'constructor',arrayConstructor);Object.defineProperty(Promise.prototype,'constructor',promiseConstructor);}
        "#,
    );
}

#[test]
fn classic_script_microtask_checkpoint_runs_before_following_script_and_ready_event() {
    let source=br#"<p id='mutation-result'>pending</p><script>
        const trace=[],target=document.getElementById('mutation-result');
        const observer=new MutationObserver(()=>{trace.push('observer:'+document.readyState);observer.disconnect();});observer.observe(target,{attributes:true});
        target.setAttribute('trigger','yes');Promise.resolve().then(()=>trace.push('promise:'+document.readyState));
        </script><script>
        if(trace.join(',')!=='observer:loading,promise:loading')throw new Error('missing classic script checkpoint: '+trace.join(','));
        document.addEventListener('DOMContentLoaded',()=>{target.textContent='Mutation checkpoint verified';});
        </script>"#;
    let (html, warnings) = execute(source).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation checkpoint verified"));
}

#[test]
fn pending_child_node_references_are_bounded_before_vm_memory_exhaustion() {
    let source=br#"<div id='host'></div><p id='result'>pending</p><script>
      const host=document.getElementById('host'),template=document.createDocumentFragment();
      for(let index=0;index<1024;index++)template.appendChild(document.createTextNode('x'));
      const observer=new MutationObserver(()=>{throw new Error('Incomplete oversized reference queue delivered');});observer.observe(host,{childList:true});
      for(let index=0;index<17;index++){host.appendChild(template.cloneNode(true));host.replaceChildren();}
      let stopped=false;try{observer.observe(host,{childList:true});}catch(error){stopped=error.name==='QuotaExceededError';}
      if(!stopped || observer.takeRecords().length || host.childNodes.length)throw new Error('Reference budget not enforced');
      document.getElementById('result').textContent='Reference budget recovery';
      </script>"#;
    let session = Session::new_policy(
        source,
        &Default::default(),
        "https://fixture.invalid/",
        &[],
        &crate::limits::Limits::expanded(),
    )
    .unwrap();
    assert!(
        session
            .warnings
            .iter()
            .any(|warning| warning.contains("Mutation observer disabled")),
        "{:?}",
        session.warnings
    );
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Reference budget recovery"));
}

#[test]
fn looping_observer_cannot_swallow_document_execution_deadline() {
    let error = Session::new(
        br#"<p id='target'>safe fallback</p><script>
      const target=document.getElementById('target');
      const observer=new MutationObserver(()=>{try{while(true){}}catch(error){}});
      observer.observe(target,{attributes:true});target.setAttribute('trigger','yes');
      </script>"#,
        &Default::default(),
    )
    .err()
    .expect("looping observer must fail closed");
    assert!(
        error.to_string().contains("script 1 microtasks"),
        "{error:#}"
    );
}

#[test]
fn a_full_record_queue_does_not_disable_an_unrelated_empty_observer() {
    let (html, warnings) = execute_case(
        "<div id='busy'></div><div id='small'></div>",
        r#"
        const busy=document.getElementById('busy'), small=document.getElementById('small');
        const heavy=new MutationObserver(()=>{throw Error('overflowed batch delivered');});
        const light=new MutationObserver(records=>{
          check(records.length===1 && records[0].target===small,'unrelated record delivered');
          document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        heavy.observe(busy,{attributes:true});
        light.observe(small,{attributes:true});
        for(let i=0;i<1024;i++)busy.id='busy'+i;
        small.id='changed';
        reject(()=>heavy.observe(busy,{attributes:true}),'QuotaExceededError');
    "#,
    );
    assert_eq!(
        warnings,
        ["Mutation observer callback: Mutation observer disabled: queued record limit (1024)"]
    );
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation behavior verified"));
}

#[test]
fn overflow_during_delivery_can_release_a_later_observers_queue() {
    let (html, warnings) = execute_case(
        "<div id='busy'></div><div id='small'></div><div id='trigger'></div>",
        r#"
        const busy=document.getElementById('busy'), small=document.getElementById('small');
        const trigger=document.getElementById('trigger');
        const first=new MutationObserver(()=>{
          small.id='first-change';
          small.id='second-change';
        });
        const heavy=new MutationObserver(()=>{throw Error('overflowed callback delivered');});
        const light=new MutationObserver(records=>{
          check(records.length===2 && records.every(record=>record.target===small),'both light records delivered');
          document.getElementById('mutation-result').textContent='Mutation behavior verified';
        });
        first.observe(trigger,{attributes:true});
        heavy.observe(busy,{attributes:true});
        light.observe(small,{attributes:true});
        trigger.id='go';
        for(let i=0;i<1023;i++)busy.id='busy'+i;
    "#,
    );
    assert_eq!(
        warnings,
        ["Mutation observer callback: Mutation observer disabled: queued record limit (1024)"]
    );
    assert!(crate::engine::render(&html, 100)
        .unwrap()
        .text()
        .contains("Mutation behavior verified"));
}

#[test]
fn expanded_observer_admits_larger_batches_with_a_sufficient_heap() {
    let source = br#"<main id="host"></main><script>
      const host=document.getElementById('host');
      const observer=new MutationObserver(()=>{});
      observer.observe(host,{childList:true,attributes:true,subtree:true});
      for(let i=0;i<700;i++)host.appendChild(document.createElement('span'));
      host.replaceChildren();
      for(let i=0;i<4300;i++)host.id=String(i);
      const records=observer.takeRecords();
      if(records.length && (!(records[0] instanceof MutationRecord) ||
          records[700].removedNodes.length!==700 || records[records.length-1].attributeName!=='id')){
        throw Error('invalid materialized records');
      }
      document.title=String(records.length);
    </script>"#;
    for (memory, expected) in [(128, "5001"), (64, "0"), (32, "0")] {
        let limits = crate::limits::Limits {
            javascript_memory_mb: memory,
            ..crate::limits::Limits::expanded()
        };
        let session = Session::new_policy(
            source,
            &Default::default(),
            "https://fixture.invalid/",
            &[],
            &limits,
        )
        .unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, expected);
        assert_eq!(
            session.warnings.is_empty(),
            memory == 128,
            "{:?}",
            session.warnings
        );
    }
}

#[test]
fn mutation_node_lists_can_be_read_later_without_following_the_live_tree() {
    verify(
        "<div id='host'></div>",
        r#"
        const host=document.getElementById('host'), child=document.createElement('span');
        const observer=new MutationObserver(()=>{});
        observer.observe(host,{childList:true});
        host.appendChild(child);
        const [insertion]=observer.takeRecords();
        child.remove();
        const [removal]=observer.takeRecords();
        document.body.appendChild(child);
        check(insertion.addedNodes[0]===child && insertion.addedNodes.length===1,'delayed static insertion');
        check(removal.removedNodes.item(0)===child && removal.removedNodes.length===1,'delayed static removal');
        check(insertion.addedNodes===insertion.addedNodes,'stable list identity');
        try{insertion.addedNodes[0]=null;}catch{}insertion.addedNodes.length=0;
        check(insertion.addedNodes[0]===child && insertion.addedNodes.length===1 && insertion.removedNodes!==removal.addedNodes,'independent immutable lists');
        document.getElementById('mutation-result').textContent='Mutation behavior verified';
        "#,
    );
}

#[test]
fn detached_text_node_character_data_observer_delivers_in_a_microtask() {
    // Web component polyfills schedule microtasks by flipping the text of a
    // detached node observed with characterData.
    verify(
        "",
        r#"
        const node=document.createTextNode('');
        let hits=0, order=[];
        new MutationObserver(()=>{hits++;order.push('observer');}).observe(node,{characterData:true});
        node.textContent=1;
        node.textContent=2;
        Promise.resolve().then(()=>order.push('promise'));
        check(hits===0,'delivery must be asynchronous');
        setTimeout(()=>{
          check(hits===1,'one batched delivery, got '+hits);
          check(order[0]==='observer','observer before later promise: '+order);
          document.getElementById('mutation-result').textContent='Mutation behavior verified';
        },0);
        "#,
    );
}
