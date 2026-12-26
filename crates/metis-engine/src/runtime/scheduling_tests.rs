use super::*;

#[test]
fn queued_microtasks_share_promise_order_and_report_callback_errors() {
    let (html, warnings) = execute(
        br#"<p id="result">Pending</p><script>
        const steps=[];
        window.addEventListener('error',event=>{
            if(event.isTrusted && event.message==='microtask failure'){
                steps.push('error');
                event.preventDefault();
            }
        });
        Promise.resolve().then(()=>steps.push('promise'));
        queueMicrotask(function(){
            'use strict';
            if(this!==undefined)throw Error('invalid microtask receiver');
            steps.push('queued');
            queueMicrotask(()=>steps.push('nested'));
            throw Error('microtask failure');
        });
        try { queueMicrotask(null); throw Error('invalid microtask accepted'); }
        catch(error){ if(!(error instanceof TypeError))throw error; }
        Promise.resolve().then(()=>steps.push('remaining'));
        </script><script>
        document.getElementById('result').textContent=steps.join(' ');
        </script>"#,
    )
    .unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(String::from_utf8(html)
        .unwrap()
        .contains("promise queued error remaining nested"));
}

fn factory_case(script: &str) {
    let runtime = rquickjs::Runtime::new().unwrap();
    runtime.set_memory_limit(8 * 1024 * 1024);
    let context = rquickjs::Context::full(&runtime).unwrap();
    context.with(|ctx| {
        let source = format!(
            "(()=>{{const factory={};let time=0;const window={{}},errors=[];\
             const scheduler=factory({{now:()=>time,window,reportError:(error,kind)=>errors.push([error,kind]),timeOrigin:123456}});\
             const check=(condition,message)=>{{if(!condition)throw new Error(message);}};\
             const reject=(callback,name)=>{{let caught=false;try{{callback();}}catch(error){{caught=error.name===name;}}check(caught,'Expected '+name);}};\
             {script}}})()",
            include_str!("scheduling.js")
        );
        if let Err(error) = ctx.eval::<(), _>(source) {
            let exception = ctx.catch();
            panic!("{error}: {exception:?}");
        }
    });
}

#[test]
fn animation_frames_batch_defer_and_cancel_without_starving_siblings() {
    factory_case(
        r#"
        const trace=[];let nested=0,sibling=0;
        const canceled=scheduler.requestAnimationFrame(()=>trace.push('forbidden'));
        scheduler.cancelAnimationFrame(canceled);scheduler.cancelAnimationFrame(canceled);scheduler.cancelAnimationFrame(99999);
        scheduler.requestAnimationFrame(function(timestamp){
          check(this===window && arguments.length===1,'window receiver and timestamp argument');
          trace.push('first:'+timestamp);scheduler.cancelAnimationFrame(sibling);
          nested=scheduler.requestAnimationFrame(value=>trace.push('nested:'+value));
          check(scheduler.tick()===2,'recursive bridge frame is deferred');
        });
        sibling=scheduler.requestAnimationFrame(()=>trace.push('canceled sibling'));
        scheduler.requestAnimationFrame(timestamp=>trace.push('third:'+timestamp));
        check(scheduler.pending(),'animation work keeps worker pending');
        time=15;check(scheduler.tick()===3 && trace.length===0,'frame waits for deadline');
        time=16;check(scheduler.tick()===1 && trace.join(',')==='first:16,third:16','same frame timestamp and cancellation');
        check(nested>0,'nested scheduled');scheduler.tick();check(trace.length===2,'same tick cannot drain nested frame');
        time=31;scheduler.tick();check(trace.length===2,'nested frame waits next deadline');
        time=1000;scheduler.tick();check(trace.join(',')==='first:16,third:16,nested:1000' && !scheduler.pending(),'one frame after large clock jump');
        scheduler.requestAnimationFrame(()=>trace.push('canceled only'));scheduler.cancelAnimationFrame(nested+1);
        check(!scheduler.pending(),'last cancellation removes pending state');
        "#,
    );
}

#[test]
fn animation_callback_errors_and_limits_are_observable_and_recoverable() {
    factory_case(
        r#"
        reject(()=>scheduler.requestAnimationFrame('string'),'TypeError');
        reject(()=>scheduler.requestAnimationFrame({handleEvent(){}}),'TypeError');
        const handles=[];let completed=0;
        for(let i=0;i<100;i++)handles.push(scheduler.requestAnimationFrame(()=>{if(i<99)throw new Error('failure '+i);completed++;}));
        reject(()=>scheduler.requestAnimationFrame(()=>{}),'RangeError');
        scheduler.cancelAnimationFrame(handles[0]);
        scheduler.requestAnimationFrame(()=>completed++);
        time=16;check(scheduler.tick()===0 && completed===2 && errors.length===98,'exceptions continue within bounded batch');
        check(errors.every(entry=>entry[1]==='Timer callback'),'bounded reporter context');
        scheduler.requestAnimationFrame(()=>completed++);time=32;scheduler.tick();check(completed===3,'quota recovers after drain');
        "#,
    );
}

#[test]
fn performance_uses_supplied_origin_and_monotonic_vm_time() {
    factory_case(
        r#"
        const performance=scheduler.performance;
        check(performance.timeOrigin===123456 && performance.now()===0,'supplied time origin and zero start');
        time=50.25;check(performance.now()===50.25,'fractional timing');
        time=12;check(performance.now()===50.25,'backwards clock cannot regress performance');
        time=51;let stamp=-1;scheduler.requestAnimationFrame(value=>stamp=value);time=67;scheduler.tick();
        check(stamp===performance.now() && stamp===67,'animation timestamp shares performance clock');
        check(JSON.stringify(performance)==='{"timeOrigin":123456}','performance serialization');
        check(performance.mark===undefined && performance.measure===undefined,'unsupported timing APIs stay absent');
        reject(()=>factory({now:()=>0,window,reportError:()=>{},timeOrigin:Infinity}),'TypeError');
        "#,
    );
}

#[test]
fn animation_scheduler_captures_intrinsics_before_page_code() {
    factory_case(
        r#"
        let called=false;
        scheduler.requestAnimationFrame(()=>called=true);
        Map.prototype.get=Map.prototype.delete=Map.prototype.forEach=Map.prototype.set=()=>{throw new Error('page replaced map intrinsic');};
        Reflect.apply=()=>{throw new Error('page replaced apply');};
        time=16;scheduler.tick();check(called && !scheduler.pending(),'captured scheduling intrinsics');
        "#,
    );
}

#[test]
fn animation_frames_are_wired_into_session_ticks_and_bounded_diagnostics() {
    let mut session = Session::new(
        br#"<p id='animation-result'>pending</p><script>
        const result=document.getElementById('animation-result');let calls=0;
        const canceled=requestAnimationFrame(()=>result.textContent='forbidden');cancelAnimationFrame(canceled);
        for(let i=0;i<40;i++)requestAnimationFrame(()=>{throw new Error('animation failure '+i);});
        requestAnimationFrame(function(timestamp){
          if(this!==window || timestamp!==performance.now() || !Number.isFinite(performance.timeOrigin))throw new Error('animation clock/receiver');
          result.textContent='Frame one '+(++calls);
          requestAnimationFrame(()=>result.textContent='Frame two '+(++calls));
        });
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    assert!(session.has_timers().unwrap());
    session.tick(16).unwrap();
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Frame one 1"));
    assert!(session.has_timers().unwrap());
    assert_eq!(session.warnings.len(), 33, "{:?}", session.warnings);
    assert!(session
        .warnings
        .iter()
        .any(|warning| warning.contains("Additional callback errors omitted: 8")));
    session.tick(32).unwrap();
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Frame two 2"));
    assert!(!session.has_timers().unwrap());
}

#[test]
fn looping_animation_callback_cannot_swallow_execution_deadline() {
    let mut session = Session::new(
        b"<script>requestAnimationFrame(()=>{while(true){}});</script>",
        &Default::default(),
    )
    .unwrap();
    assert!(session.tick(16).is_err());
}

#[test]
fn a_timer_scheduled_by_a_timer_runs_on_the_next_turn() {
    let source = br#"<p>Timer fixture</p><script>
      let peer=false,microtask=false;
      setTimeout(()=>{
        setTimeout(()=>{document.title=peer && microtask?'Nested on next turn':'Nested too early';},0);
        Promise.resolve().then(()=>{microtask=true;});
      },0);
      setTimeout(()=>{peer=true;},0);
    </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    let initial = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert!(initial.title.is_empty());
    assert!(session.has_timers().unwrap());
    session.tick(1).unwrap();
    let next = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(next.title, "Nested on next turn");
}

#[test]
fn expanded_timer_turns_collect_cycles_before_the_heap_cap() {
    let source = br#"<p>Heap fixture</p><script>
      let turns=0;
      setInterval(()=>{
        for(let i=0;i<40;i++){
          const cycle=Array(4000).fill(i);
          cycle[0]=cycle;
        }
        document.title='Turn '+(++turns);
      },1);
    </script>"#;
    let limits = crate::limits::Limits {
        javascript_memory_mb: 12,
        ..crate::limits::Limits::expanded()
    };
    let mut session = Session::new_policy(
        source,
        &Default::default(),
        "https://fixture.invalid/",
        &[],
        &limits,
    )
    .unwrap();
    for time in 1..=20 {
        // Simulate a previous allocation burst raising QuickJS's next GC
        // threshold above this profile's hard allocation limit.
        session._runtime.set_gc_threshold(usize::MAX);
        session.tick(time).unwrap();
    }
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "Turn 20");
}

#[test]
fn excess_due_timers_remain_pending_across_ticks() {
    let source = br#"<p>Timer batch fixture</p><script>
      let callbacks=0;
      for(let i=0;i<18;i++)setTimeout(()=>{document.title=String(++callbacks);},1);
    </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    for (time, expected) in [(1, "8"), (2, "16"), (3, "18")] {
        session.tick(time).unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, expected);
        assert_eq!(session.has_timers().unwrap(), time < 3);
    }
}

#[test]
fn background_microtask_backlog_yields_between_worker_ticks() {
    let source = br#"<p>Promise fixture</p><script>
      setTimeout(()=>{
        let completed=0;
        function job(){
          document.title=String(++completed);
          if(completed<65)Promise.resolve().then(job);
        }
        Promise.resolve().then(job);
      },1);
      setTimeout(()=>{document.title='Timer after '+document.title;},2);
    </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    for (time, expected) in [(1, "32"), (2, "64"), (3, "65"), (4, "Timer after 65")] {
        session.tick(time).unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, expected);
        assert_eq!(session.has_timers().unwrap(), time < 4);
    }
}

#[test]
fn expired_microtask_slice_keeps_pending_jobs_for_next_tick() {
    let mut session = Session::new(b"<p>Microtask fixture</p>", &Default::default()).unwrap();
    session.context.with(|ctx| {
        ctx.eval::<(), _>("Promise.resolve().then(()=>{document.title='Resumed job';});")
            .unwrap();
        assert!(!Session::drain_background_jobs(&ctx, Instant::now(), &mut 32).unwrap());
    });
    assert!(session.has_timers().unwrap());
    assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .title
        .is_empty());
    session.tick(1).unwrap();
    assert_eq!(
        crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .title,
        "Resumed job"
    );
}

#[test]
fn timer_admission_uses_the_trusted_resource_mode_limit() {
    let source = br#"<script>
      if(typeof __metisTimerLimit!=='undefined')throw Error('exposed worker settings');
      const ids=[];
      for(let i=0;i<257;i++){
        try{ids.push(setTimeout(()=>{},100000));}
        catch(error){if(error.name!=='RangeError')throw error;break;}
      }
      clearTimeout(ids[0]);
      const extra=setTimeout(()=>{},100000);clearTimeout(extra);
      document.title=String(ids.length);
    </script>"#;
    for (limits, expected) in [
        (crate::limits::Limits::default(), "100"),
        (crate::limits::Limits::expanded(), "256"),
    ] {
        let session = Session::new_policy(
            source,
            &Default::default(),
            "https://fixture.invalid/",
            &[],
            &limits,
        )
        .unwrap();
        assert!(session.warnings.is_empty(), "{:?}", session.warnings);
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, expected);
    }
}

#[test]
fn expired_callback_slice_preserves_due_timer_for_next_tick() {
    let mut session = Session::new(
        br#"<script>setTimeout(()=>{document.title='Timer resumed';},1);</script>"#,
        &Default::default(),
    )
    .unwrap();
    session.context.with(|ctx| {
        let bridge = session.bridge.clone().restore(&ctx).unwrap();
        Session::run_background_callbacks(&bridge, 1, Instant::now(), &session.deadline, || {
            Ok(true)
        })
        .unwrap();
    });
    assert!(session.has_timers().unwrap());
    assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .title
        .is_empty());
    session.tick(2).unwrap();
    assert_eq!(
        crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .title,
        "Timer resumed"
    );
}

#[test]
fn due_timers_run_in_order_with_a_microtask_checkpoint_between_them() {
    let mut session = Session::new(
        br#"<script>
          setTimeout(()=>Promise.resolve().then(()=>{document.title='Promise';}),1);
          setTimeout(()=>{document.title+=' before timer';},1);
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    session.tick(1).unwrap();
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "Promise before timer");
}

#[test]
fn frame_callbacks_wait_for_prior_jobs_including_a_yielded_checkpoint() {
    let mut session = Session::new(
        br#"<script>
        let firstStamp, count=0;
        requestAnimationFrame(stamp=>{
            firstStamp=stamp;
            for(let i=0;i<50;i++) Promise.resolve().then(()=>count++);
            queueMicrotask(()=>cancelAnimationFrame(cancelled));
        });
        const cancelled=requestAnimationFrame(()=>document.title='ran too soon');
        requestAnimationFrame(stamp=>document.title+='done '+count+' '+(stamp===firstStamp));
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    session.tick(16).unwrap();
    assert!(session.has_timers().unwrap());
    let first = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert!(first.title.is_empty(), "{}", first.title);
    for time in [32, 48, 64] {
        session.tick(time).unwrap();
    }
    let last = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(last.title, "done 50 true");
    assert!(!session.has_timers().unwrap());
}

#[test]
fn interrupted_animation_batch_resumes_with_its_original_timestamp() {
    factory_case(
        r#"
        const trace=[];
        for(let i=0;i<3;i++)scheduler.requestAnimationFrame(stamp=>trace.push(stamp));
        time=16;
        check(scheduler.startFrame() && scheduler.runFrameCallback(),'first frame callback');
        check(trace.join() === '16' && scheduler.pending(),'rest of frame pending');
        time=32;
        check(scheduler.startFrame() && scheduler.runFrameCallback(),'same batch resumes');
        check(!scheduler.runFrameCallback() && !scheduler.pending(),'frame completed');
        check(trace.join() === '16,16,16','stable frame timestamp');
        "#,
    );
}

#[test]
fn background_heap_recovery_preserves_later_timers_without_repeating_a_callback() {
    let mut session = Session::new(
        br#"<script>
        let calls=0;
        setTimeout(()=>{document.title=String(++calls);},1);
        setTimeout(()=>{document.title=String(++calls);},1);
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    session.context.with(|ctx| {
        let bridge = session.bridge.clone().restore(&ctx).unwrap();
        let original: rquickjs::Function = bridge.get("runDueTimer").unwrap();
        let wrap: rquickjs::Function = ctx
            .eval(
                r#"run=>{
                    let first=true;
                    return ()=>{
                        const result=run();
                        if(first){first=false;throw null;}
                        return result;
                    };
                }"#,
            )
            .unwrap();
        let wrapped: rquickjs::Function = wrap.call((original,)).unwrap();
        bridge.set("runDueTimer", wrapped).unwrap();
    });
    for (time, expected) in [(1, "1"), (2, "2")] {
        session.tick(time).unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, expected);
        assert_eq!(session.has_timers().unwrap(), time == 1);
    }
    assert!(session.warnings[0].contains("background heap pressure"));
}

#[test]
fn a_stylesheet_a_script_adds_is_requested_and_answered_with_load_or_error() {
    let mut session = Session::new(
        br#"<title>-</title><script>
        const add=(href,cross)=>{const link=document.createElement('link');link.rel='Preload StyleSheet';
          if(cross)link.crossOrigin='';
          link.onload=()=>{document.title+=' load '+href;};link.onerror=()=>{document.title+=' error '+href;};
          link.href=href;document.head.appendChild(link);};
        add('a.css');add('b.css',true);
        const detached=document.createElement('link');detached.rel='stylesheet';detached.href='no.css';
        const other=document.createElement('link');other.rel='icon';other.href='i.png';document.head.append(other);
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    for (target, status) in [("a.css", 200), ("b.css", 0)] {
        let request = session.take_script_http().unwrap().unwrap();
        assert_eq!(request.target, target);
        assert!(request.stylesheet.is_some() && request.script.is_none());
        assert_eq!(request.allow_cors, target == "b.css");
        request.validate().unwrap();
        let result = crate::protocol::ScriptHttpResult {
            id: request.id,
            status,
            url: if status == 0 {
                String::new()
            } else {
                "https://example.test/a.css".into()
            },
            text: if status == 0 {
                String::new()
            } else {
                "p{display:none}".into()
            },
            ..Default::default()
        };
        session.complete_script_http(&result).unwrap();
    }
    assert!(session.take_script_http().unwrap().is_none());
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "- load a.css error b.css");
    assert_eq!(
        session.loaded_styles,
        [("a.css".to_owned(), "p{display:none}".to_owned())]
    );
}

#[test]
fn requests_made_at_once_wait_their_turn_up_to_a_limit() {
    let mut session = Session::new(
        br#"<script>
        let sent=0,refused='';
        try{for(let i=0;i<40;i++){const x=new XMLHttpRequest();x.open('GET','/'+i);x.send();sent++;}}
        catch(e){refused=e.name;}
        document.title=sent+' '+refused;
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "32 QuotaExceededError");
    let mut taken = 0;
    while session.take_script_http().unwrap().is_some() {
        taken += 1;
    }
    assert_eq!(taken, 32);
}

#[test]
fn heap_pressure_while_completing_a_request_is_recovered_once() {
    let mut session = Session::new(
        br#"<script>
        for(let i=0;i<3;i++){const x=new XMLHttpRequest();x.open('GET','/'+i);
          x.onload=()=>{document.title=x.responseText;};x.send();}
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    session.context.with(|ctx| {
        let bridge = session.bridge.clone().restore(&ctx).unwrap();
        let original: rquickjs::Function = bridge.get("completeScriptHttp").unwrap();
        let wrap: rquickjs::Function = ctx
            .eval("run=>{let calls=0;return value=>{run(value);if(++calls!==1)throw null;};}")
            .unwrap();
        let wrapped: rquickjs::Function = wrap.call((original,)).unwrap();
        bridge.set("completeScriptHttp", wrapped).unwrap();
    });
    let mut outcomes = Vec::new();
    for name in ["first", "second", "third"] {
        let request = session.take_script_http().unwrap().unwrap();
        let result = crate::protocol::ScriptHttpResult {
            id: request.id,
            status: 200,
            url: "https://example.test/".into(),
            text: name.into(),
            ..Default::default()
        };
        outcomes.push(session.complete_script_http(&result).is_ok());
    }
    // The second completion runs out of memory and is tolerated; failing again is reported.
    assert_eq!(outcomes, [true, true, false]);
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "third");
    assert!(session.warnings[0].contains("background heap pressure"));
}

#[test]
fn native_promise_rejection_events_preserve_identity_and_skip_early_handlers() {
    let source = br#"<script>
      const reason={detail:'original'}, promise=Promise.reject(reason);
      const check=(ok,message)=>{if(!ok)throw Error(message);};
      Promise.reject('caught').catch(()=>{});
      const synthetic=new PromiseRejectionEvent('test',{promise,reason});
      check(synthetic.promise===promise && synthetic.reason===reason && !synthetic.isTrusted,'constructor');
      window.onunhandledrejection=event=>{
        check(event instanceof PromiseRejectionEvent && event.isTrusted && event.cancelable,'trusted rejection');
        check(event.promise===promise && event.reason===reason,'rejection identity');
        event.preventDefault();
        document.title='Unhandled delivered';
        setTimeout(()=>promise.catch(()=>{}),100);
      };
      window.onrejectionhandled=event=>{
        check(event.isTrusted && !event.cancelable && event.promise===promise && event.reason===reason,'late handler');
        document.title='Handled delivered';
      };
    </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    assert!(session.has_timers().unwrap());
    session.tick(1).unwrap();
    assert_eq!(
        crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .title,
        "Unhandled delivered"
    );
    session.tick(101).unwrap();
    assert_eq!(
        crate::engine::render(&session.snapshot().unwrap(), 80)
            .unwrap()
            .title,
        "Handled delivered"
    );
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn rejection_dispatch_heap_recovery_leaves_other_events_pending() {
    let mut session = Session::new(
        br#"<script>
        let seen='';
        window.onunhandledrejection=event=>{seen+=event.reason;document.title=seen;};
        Promise.reject('first');
        Promise.reject('second');
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    session.context.with(|ctx| {
        let bridge = session.bridge.clone().restore(&ctx).unwrap();
        let original: rquickjs::Function = bridge.get("promiseRejection").unwrap();
        let wrap: rquickjs::Function = ctx
            .eval(
                r#"notify=>{
                    let first=true;
                    return (...args)=>{
                        notify(...args);
                        if(first){first=false;throw null;}
                    };
                }"#,
            )
            .unwrap();
        let wrapped: rquickjs::Function = wrap.call((original,)).unwrap();
        bridge.set("promiseRejection", wrapped).unwrap();
    });
    for (time, expected) in [(1, "first"), (2, "firstsecond")] {
        session.tick(time).unwrap();
        let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
        assert_eq!(page.title, expected);
        assert_eq!(session.has_timers().unwrap(), time == 1);
    }
    assert!(session.warnings[0].contains("background heap pressure"));
}

#[test]
fn idle_ticks_reuse_the_snapshot_and_every_kind_of_mutation_invalidates_it() {
    let source = br#"<div id='box' class='a'>text</div><script>
      const box = document.getElementById('box');
      globalThis.steps = [
        () => box.setAttribute('data-x', '1'),
        () => box.removeAttribute('data-x'),
        () => { box.className = 'b'; },
        () => { box.firstChild.data = 'changed'; },
        () => box.append(document.createElement('i')),
        () => { box.innerHTML = '<b>inner</b>'; },
        () => { box.style.color = 'red'; },
        () => box.classList.add('c'),
        () => { document.title = 'titled'; },
        () => box.remove(),
      ];
      globalThis.step = n => steps[n]();
    </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    let first = session.snapshot().unwrap();
    let after_first = session.serializations.get();
    for _ in 0..5 {
        assert_eq!(session.snapshot().unwrap(), first);
    }
    assert_eq!(
        session.serializations.get(),
        after_first,
        "an unchanged document must not be serialized again"
    );
    let mut previous = first;
    for n in 0..10 {
        session.context.with(|ctx| {
            if ctx.eval::<(), _>(format!("step({n})")).is_err() {
                panic!("step {n}: {:?}", ctx.catch());
            }
        });
        let next = session.snapshot().unwrap();
        assert_ne!(next, previous, "mutation step {n} was not visible");
        previous = next;
    }
}

/// A page's clock that moves a millisecond every time it is read, so tests do not depend on
/// the speed of the machine.
fn steps() -> impl Fn() -> u32 {
    let clock = std::cell::Cell::new(100);
    move || {
        clock.set(clock.get() + 1);
        clock.get()
    }
}
const LONG: Duration = Duration::from_secs(20);

#[test]
fn a_tick_follows_chains_of_messages_timers_and_promises_to_their_end() {
    let mut session = Session::new(
        b"<p id=out>none</p><script>const out=document.getElementById('out'),seen=[];let left=40;\
             const channel=new MessageChannel();\
             channel.port1.onmessage=()=>{if(--left)channel.port2.postMessage(0);else{seen.push('messages');timers(30);}};\
             channel.port2.postMessage(0);\
             function timers(n){if(n)setTimeout(timers,0,n-1);else{seen.push('timers');promises();}}\
             async function promises(){for(let i=0;i<300;i++)await i;seen.push('promises');out.textContent=seen.join(' ');}</script>",
        &Default::default(),
    )
    .unwrap();
    session.tick_for(steps(), LONG).unwrap();
    let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
    assert!(
        html.contains("messages timers promises"),
        "{html} {:?}",
        session.warnings
    );
}

#[test]
fn a_tick_rests_when_nothing_is_due_and_never_outlasts_its_slice() {
    let page = |body: &str| {
        let html = format!(
            "<p id=out>0</p><script>let n=0;const out=document.getElementById('out');\
             function more(){{out.textContent=++n;{body}}}more();</script>"
        );
        Session::new(html.as_bytes(), &Default::default()).unwrap()
    };
    // Later timers and animation frames wait for their own time.
    for body in [
        "setTimeout(more,60000);",
        "if(n<1000)requestAnimationFrame(more);",
    ] {
        let mut session = page(body);
        let began = Instant::now();
        session.tick_for(|| 200, LONG).unwrap();
        assert!(began.elapsed() < LONG / 2, "{body}");
        assert!(session.has_timers().unwrap(), "{body}");
    }
    // A page that never comes to rest is stopped by the slice, and goes on in the next tick.
    for body in [
        "setTimeout(more,0);",
        "postMessage(0);if(n===1)addEventListener('message',more);",
        "Promise.resolve().then(more);",
    ] {
        let mut session = page(body);
        let began = Instant::now();
        session
            .tick_for(steps(), Duration::from_millis(30))
            .unwrap();
        assert!(began.elapsed() < LONG / 2, "{body}");
        assert!(session.has_timers().unwrap(), "{body}");
        // Without a slice a tick is the single turn it always was.
        session.tick_for(steps(), Duration::ZERO).unwrap();
        assert!(session.has_timers().unwrap(), "{body}");
    }
}

#[test]
fn fetch_does_not_go_through_what_a_page_put_on_xml_http_request() {
    let mut session = Session::new(
        br#"<title>-</title><script>
        const broken=()=>{throw new Error('a page wrapper ran')};
        for(const name of ['open','send','setRequestHeader','getAllResponseHeaders','abort'])XMLHttpRequest.prototype[name]=broken;
        for(const name of ['status','statusText','response','responseURL','responseType','withCredentials','onload','onerror'])
          Object.defineProperty(XMLHttpRequest.prototype,name,{get:broken,set:broken,configurable:true});
        Headers.prototype.append=broken;
        fetch('/data',{headers:{'x-test':'1'}})
          .then(answer=>answer.text().then(text=>{document.title=answer.status+' '+answer.headers.get('content-type')+' '+text}))
          .catch(error=>{document.title='failed '+error.message});
        </script>"#,
        &Default::default(),
    )
    .unwrap();
    let request = session.take_script_http().unwrap().unwrap();
    assert!(request.target.ends_with("/data"), "{}", request.target);
    assert_eq!(request.headers.get("x-test").map(String::as_str), Some("1"));
    let result = crate::protocol::ScriptHttpResult {
        id: request.id,
        status: 200,
        url: "https://example.test/data".into(),
        headers: [("content-type".to_owned(), "text/plain".to_owned())].into(),
        bytes_base64: Some("cGF5bG9hZA==".into()),
        ..Default::default()
    };
    session.complete_script_http(&result).unwrap();
    session.tick(100).unwrap();
    let page = crate::engine::render(&session.snapshot().unwrap(), 80).unwrap();
    assert_eq!(page.title, "200 text/plain payload");
}
