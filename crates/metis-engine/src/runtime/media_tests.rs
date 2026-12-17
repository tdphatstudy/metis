use super::*;
fn session(script: &str, width: usize) -> Session {
    let html=format!("<p id='result'>Media pending</p><script>const check=(value,message)=>{{if(!value)throw new Error(message);}};const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};{script}</script>");
    let session = Session::new_policy_with_width(
        html.as_bytes(),
        &Default::default(),
        "https://fixture.invalid/",
        &[],
        &Default::default(),
        width,
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    session
}
fn text(s: &Session) -> String {
    crate::engine::render(&s.snapshot().unwrap(), 110)
        .unwrap()
        .text()
}
#[test]
fn match_media_agrees_with_supported_stylesheet_queries_and_initial_viewport() {
    let queries = [
        "",
        "screen",
        "all",
        "print",
        "not print",
        "only screen and (min-width:640px)",
        "(width:80ch)",
        "(width)",
        "(height)",
        "(width >= 800px)",
        "(37.5em <= width < 110ch)",
        "(1000px > width >= 80ch)",
        "(width = 800px)",
        "(width > 60ch)",
        "(width > = 60ch)",
        "(min-height:24em)",
        "(height <= 384px)",
        "(orientation:landscape)",
        "(orientation:portrait)",
        "(prefers-reduced-motion:reduce)",
        "(prefers-reduced-motion:no-preference)",
        "(640px > width < 960px)",
        "(invalid >= width)",
        "(0 <= width < 100000px)",
        "(width >= 30)",
        "(width >= 1vh)",
        "(max-width:79em)",
        "print, (min-width: 800px)",
        "(forced-colors: none)",
        "(forced-colors: active)",
        "not screen and (forced-colors: active)",
        "(unknown:1px)",
        "not screen and (unknown:1px)",
        "(min-width:0px) or (max-width:900px)",
        "SCREEN AND (WIDTH:80CH)",
        "screen /* comment */ and (min-width:640px)",
    ];
    for width in [60, 80, 110] {
        let values: Vec<_> = queries
            .iter()
            .map(|query| (*query, crate::css_rules::media(query, width)))
            .collect();
        let script=format!("check(innerWidth==={},'actual viewport width at script initialization');for(const [query,expected] of {}){{const list=matchMedia(query);check(list.matches===expected,'query '+query);check(list.media===query && list instanceof MediaQueryList && list instanceof EventTarget,'query identity');}}document.getElementById('result').textContent='Media matching verified';",width*10,serde_json::to_string(&values).unwrap());
        assert!(text(&session(&script, width)).contains("Media matching verified"));
    }
}
#[test]
fn viewport_changes_update_all_lists_then_deliver_trusted_events_and_microtasks() {
    let mut s = session(
        r#"
      const first=matchMedia('(min-width:640px)'),second=matchMedia('(max-width:639px)'),trace=[];let count=0;
      const legacy=function(event){check(this===first && event instanceof MediaQueryListEvent && event.isTrusted && event.target===first && event.currentTarget===first && event.media===first.media && event.matches===first.matches,'change event identity');check(second.matches!==first.matches,'all queries updated before callbacks');trace.push('legacy');};
      first.addListener(legacy);first.addEventListener('change',()=>trace.push('listener'));first.onchange=event=>{trace.push('handler');count++;Promise.resolve().then(()=>document.getElementById('result').textContent=(event.matches?'Wide ':'Compact ')+innerWidth+' events '+count+' '+trace.join(','));};
      check(!first.matches && second.matches,'initial narrow state');
    "#,
        60,
    );
    s.set_viewport(110).unwrap();
    assert!(text(&s).contains("Wide 1100 events 1 legacy,listener,handler"));
    s.set_viewport(100).unwrap();
    assert!(text(&s).contains("events 1"));
    s.set_viewport(60).unwrap();
    assert!(text(&s).contains("Compact 600 events 2"));
    s.set_viewport(60).unwrap();
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}
#[test]
fn media_interfaces_validate_receivers_callbacks_and_resource_admission() {
    let s = session(
        r#"
      const list=matchMedia('screen');reject(()=>new MediaQueryList(),'TypeError');reject(()=>matchMedia(),'TypeError');reject(()=>matchMedia(Symbol()),'TypeError');
      reject(()=>Object.getOwnPropertyDescriptor(MediaQueryList.prototype,'matches').get.call({}),'TypeError');reject(()=>MediaQueryList.prototype.addListener.call({},()=>{}),'TypeError');reject(()=>list.addListener(),'TypeError');
      reject(()=>{'use strict';list.matches=false;},'TypeError');reject(()=>{'use strict';list.media='print';},'TypeError');
      const event=new MediaQueryListEvent('change',{matches:1,media:123});check(event instanceof Event && event.matches && event.media==='123' && !event.isTrusted,'public event fields');
      reject(()=>new MediaQueryListEvent(),'TypeError');reject(()=>new MediaQueryListEvent('x',{media:Symbol()}),'TypeError');reject(()=>Object.getOwnPropertyDescriptor(MediaQueryListEvent.prototype,'matches').get.call({}),'TypeError');
      reject(()=>matchMedia('x'.repeat(4097)),'QuotaExceededError');
      for(let index=1;index<256;index++)matchMedia('screen');reject(()=>matchMedia('screen'),'QuotaExceededError');
      check(typeof __metisMediaFactory==='undefined' && typeof __metisViewportColumns==='undefined','private bootstrap removed');
      document.getElementById('result').textContent='Media validation verified';
    "#,
        80,
    );
    assert!(text(&s).contains("Media validation verified"));
}
#[test]
fn media_change_callback_cannot_swallow_viewport_execution_deadline() {
    let mut s=session("const list=matchMedia('(min-width:640px)');list.onchange=()=>{try{while(true){}}catch(error){}};",60);
    let error = s.set_viewport(110).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("JavaScript execution deadline exceeded"),
        "{error:#}"
    );
}

#[test]
fn height_changes_recompute_queries_before_dispatching_one_window_resize() {
    let mut s = session(
        r#"
        let resizes=0;
        const tall=matchMedia('(35em <= height < 80em)'),portrait=matchMedia('(orientation: portrait)');
        check(!tall.matches && innerHeight===384,'default document rows');
        check(typeof __metisViewportRows==='undefined','private bootstrap');
        window.onresize=event=>{
            check(event.target===window && event.isTrusted && event instanceof UIEvent,'resize event');
            check(screen.height===innerHeight && outerHeight===innerHeight && outerWidth===innerWidth,'window sizes');
            document.getElementById('result').textContent=[++resizes,innerWidth,innerHeight,tall.matches,
              portrait.matches,screen.orientation.type].join('/');
        };
    "#,
        60,
    );
    s.resize(60, Some(50)).unwrap();
    assert!(
        text(&s).contains("1/600/800/true/true/portrait-primary"),
        "{:?}",
        s.warnings
    );
    s.resize(60, Some(50)).unwrap();
    s.set_viewport(90).unwrap();
    assert!(text(&s).contains("2/900/800/true/false/landscape-primary"));
    s.resize(1000, Some(usize::MAX)).unwrap();
    assert!(text(&s).contains("3/2400/3840/false/true/portrait-primary"));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}
