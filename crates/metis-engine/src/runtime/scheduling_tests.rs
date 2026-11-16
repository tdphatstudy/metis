use super::*;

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
        check(Object.isFrozen(performance) && JSON.stringify(performance)==='{"timeOrigin":123456}','performance serialization');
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
