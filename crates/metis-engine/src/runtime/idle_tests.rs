use super::*;
fn run(script: &str, ticks: u32) -> (String, Vec<String>) {
    let html = format!(
        "<p id='result'>pending</p><script>const check=(v,m)=>{{if(!v)throw new Error(m);}};{script}</script>"
    );
    let mut session = Session::new(html.as_bytes(), &Default::default()).unwrap();
    for step in 1..=ticks {
        session.tick(step * 100).unwrap();
    }
    let text = crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .text();
    (text, session.warnings.clone())
}
#[test]
fn idle_callbacks_run_with_a_deadline_and_can_be_cancelled() {
    let (text, warnings) = run(
        r#"
      const seen=[];
      const first=requestIdleCallback(d=>seen.push('first:'+d.didTimeout+':'+(d.timeRemaining()>0)));
      const gone=requestIdleCallback(()=>seen.push('cancelled'));
      requestIdleCallback(()=>seen.push('timeout'),{timeout:50});
      check(typeof first==='number' && first>0 && gone!==first,'distinct positive handles');
      cancelIdleCallback(gone);cancelIdleCallback(gone);cancelIdleCallback(99999);cancelIdleCallback();
      try{requestIdleCallback(null);throw new Error('accepted');}catch(e){check(e instanceof TypeError,'type error');}
      setTimeout(()=>{document.getElementById('result').textContent='idle '+seen.join(',')},1000);
    "#,
        20,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(text.contains("idle first:false:true,timeout"), "{text}");
    assert!(!text.contains("cancelled"), "{text}");
}
#[test]
fn idle_callback_queue_is_bounded() {
    let (text, warnings) = run(
        r#"
      let rejected=false;
      for(let i=0;i<200;i++){try{requestIdleCallback(()=>{});}catch(e){check(e instanceof RangeError,'range error');rejected=true;break;}}
      document.getElementById('result').textContent=rejected?'bounded':'unbounded';
    "#,
        1,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(text.contains("bounded"), "{text}");
}
