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
        "(prefers-color-scheme: light)",
        "(prefers-color-scheme: dark)",
        "not (prefers-color-scheme: dark)",
        "not (prefers-color-scheme: sepia)",
        "(prefers-color-scheme)",
        "(hover: hover)",
        "(hover)",
        "not (hover)",
        "(hover: none) and (pointer: fine)",
        "(-webkit-min-device-pixel-ratio: 2), (min-resolution: 192dpi)",
        "(-webkit-min-device-pixel-ratio: 1)",
        "(min-resolution: .5x)",
        "(min-resolution: 1px)",
        "(min-aspect-ratio: 2 / 1)",
        "(1/1 < aspect-ratio <= 4)",
        "(min-color: 8) and (monochrome: 0)",
        "(min-device-width: 1000px)",
        "((width > 700px) and (not (width > 900px)))",
        "(width > 700px) and (height > 1px) or (width)",
        "((width > 700px) and (height > 9999px)) or (width < 700px)",
        "screen and (not (hover))",
        "screen and (width) or (height)",
        "screen or (width)",
        "speech",
        "not speech",
        "only (width)",
        "(width) (height)",
        "(unknown) or (width)",
        "(unknown) and (width)",
        "not (unknown)",
        "not style(--x: 1)",
        "((((width))))",
        "(((((((((((((((((((width)))))))))))))))))))",
        "(",
        "not",
        "and (width)",
        "(width: 80 0px)",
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
      for(let index=1;index<4096;index++)matchMedia('screen');reject(()=>matchMedia('screen'),'QuotaExceededError');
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

#[test]
fn definite_sizes_update_observers_in_batches_without_reentrant_delivery() {
    let mut s = session(
        r#"
      const out=document.getElementById('result'),target=document.createElement('div'),trace=[];
      document.body.append(target);
      target.style.cssText='width:50%;height:3em';
      const observer=new ResizeObserver(function(entries,source){
        check(source===this && this===observer && entries.length===1,'identity');
        const [entry]=entries;
        check(entry instanceof ResizeObserverEntry && entry.target===target,'target');
        check(entry.contentRect instanceof DOMRectReadOnly && entry.contentBoxSize[0] instanceof ResizeObserverSize,'box types');
        check(entry.contentRect.width===target.offsetWidth && target.getClientRects().length===1,'width');
        check(entry.borderBoxSize[0].inlineSize===target.getBoundingClientRect().right,'right edge');
        check(target.clientWidth===entry.contentBoxSize[0].inlineSize && target.scrollHeight===entry.devicePixelContentBoxSize[0].blockSize,'client');
        trace.push(entry.contentRect.width+'x'+entry.contentRect.height);
        out.textContent=trace.join('/');
        if(trace.length===1){target.style.height='2em';target.style.height='20px';}
        if(trace.length===3)observer.disconnect();
      });
      observer.observe(target);observer.observe(target);
      check(trace.length===0 && document.documentElement.clientWidth===800,'no synchronous callback');
    "#,
        80,
    );
    // Session creation performs the first rendering turn after load.
    assert!(
        text(&s).contains("400x48") && !text(&s).contains("400x20"),
        "{} {:?}",
        text(&s),
        s.warnings
    );
    s.tick(200).unwrap();
    assert!(text(&s).contains("400x48/400x20"), "{:?}", s.warnings);
    s.tick(300).unwrap();
    assert!(
        !s.has_timers().unwrap(),
        "unchanged target must become idle"
    );
    s.resize(100, Some(20)).unwrap();
    assert!(s.has_timers().unwrap());
    s.tick(400).unwrap();
    s.set_viewport(120).unwrap();
    s.tick(500).unwrap();
    assert!(text(&s).contains("400x48/400x20/500x20") && !text(&s).contains("600x20"));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn resize_observations_enforce_targets_boxes_quotas_and_cancellation() {
    let mut s = session(
        r#"
        reject(()=>new ResizeObserver(),'TypeError');
        reject(()=>new ResizeObserverEntry(),'TypeError');
        const rejectCallback=()=>{throw new Error('unexpected delivery');};
        const ro=new ResizeObserver(rejectCallback),a=document.body;
        reject(()=>ro.observe({}),'TypeError');
        reject(()=>ro.observe(a,{box:'padding-box'}),'TypeError');
        reject(()=>ResizeObserver.prototype.disconnect.call({}),'TypeError');
        ro.observe(a,{box:'device-pixel-content-box'});
        ro.unobserve(a);
        for(let i=0;i<256;i++)ro.observe(document.createElement('div'));
        const other=new ResizeObserver(rejectCallback);
        reject(()=>other.observe(a),'QuotaExceededError');
        ro.disconnect();other.observe(a);other.disconnect();
        check(!('__metisViewportObservers' in window),'no bootstrap handle');
    "#,
        80,
    );
    s.tick(20).unwrap();
    assert!(
        s.warnings.is_empty() && !s.has_timers().unwrap(),
        "{:?}",
        s.warnings
    );
}

#[test]
fn intersection_batches_leave_the_xhr_limit_intact_and_do_not_repeat_targets() {
    let mut s = session(
        r#"
        const out=document.getElementById('result'),seen=new Set();
        const pending=[];
        const observer=new IntersectionObserver(entries=>{
          for(const entry of entries){
            check(entry instanceof IntersectionObserverEntry && !seen.has(entry.target),'one delivery');
            seen.add(entry.target);
            const req=new XMLHttpRequest();
            req.open('GET','/prefetch/'+entry.target.id);req.send();
          }
          out.textContent='Viewed '+seen.size;
        });
        for(let i=0;i<12;i++){
          const a=document.createElement('a');
          a.id='item'+i;document.body.append(a);observer.observe(a);pending.push(a);
        }
        observer.unobserve(pending[11]);
        queueMicrotask(()=>observer.observe(pending[0]));
    "#,
        80,
    );
    let mut sent = 0;
    for step in 1..=4 {
        s.tick(step * 100).unwrap();
        let mut requests = Vec::new();
        while let Some(r) = s.take_script_http().unwrap() {
            requests.push(r);
        }
        assert!(requests.len() <= 8, "too many transfers at once");
        for request in requests {
            sent += 1;
            s.complete_script_http(&crate::protocol::ScriptHttpResult {
                id: request.id,
                status: 200,
                status_text: "OK".into(),
                url: request.target,
                ..Default::default()
            })
            .unwrap();
        }
    }
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    assert_eq!(sent, 11);
    assert!(text(&s).contains("Viewed 11"));
}

/// Tells a session where the elements with these ids are, in cells.
fn place(s: &mut Session, places: &[(&str, [u32; 4])]) {
    let html = String::from_utf8(s.snapshot().unwrap()).unwrap();
    let document = scraper::Html::parse_document(&html);
    let boxes: Vec<_> = places
        .iter()
        .map(|(id, [x, y, width, height])| {
            let selector = scraper::Selector::parse(&format!("[id='{id}']")).unwrap();
            let element = document.select(&selector).next().unwrap();
            crate::engine::ElementBox {
                node: element.attr("data-metis-node-id").unwrap().parse().unwrap(),
                x: *x,
                y: *y,
                width: *width,
                height: *height,
            }
        })
        .collect();
    s.placed(&boxes).unwrap();
}

#[test]
fn scripts_measure_the_last_layout_and_what_they_changed_since() {
    let mut s = session(
        r#"
        document.body.id='body';
        document.body.insertAdjacentHTML('beforeend',
            '<div id=rel style="position:relative"><b id=in>in</b><i id=empty style="display:block"></i></div><u id=off style="display:none">x</u>');
        const el=id=>document.getElementById(id),seen=[];
        new ResizeObserver(list=>{for(const e of list)seen.push(e.target.id+' '+e.contentRect.width+'x'+e.contentRect.height);}).observe(el('rel'));
        addEventListener('scroll',()=>{result.textContent='scrolled '+scrollY+' '+el('in').getBoundingClientRect().top;});
        window.read=()=>{
            const r=el('in').getBoundingClientRect();
            return [r.left,r.top,r.width,r.height,el('in').offsetLeft,el('in').offsetTop,el('in').offsetParent.id,
                el('rel').offsetWidth,el('rel').clientHeight,el('empty').offsetWidth,el('empty').offsetTop,
                el('off').offsetWidth,el('off').offsetParent,document.elementFromPoint(55,50)?.id].join(' ');
        };
        setTimeout(()=>{result.textContent=read();},50);
        setTimeout(()=>{el('rel').style.width='300px';result.textContent=el('rel').offsetWidth+' | '+seen;},100);
        setTimeout(()=>{el('in').style.display='none';result.textContent='gone '+el('in').offsetWidth+' '+el('in').offsetParent;},200);
        "#,
        80,
    );
    let places = [
        ("body", [0, 0, 80, 40]),
        ("rel", [4, 2, 60, 5]),
        ("in", [5, 3, 2, 1]),
    ];
    place(&mut s, &places);
    s.tick(60).unwrap();
    let measured = text(&s);
    let expected = "50 48 20 16 10 16 rel 600 80 600 32 0 in";
    assert!(measured.contains(expected), "{measured} {:?}", s.warnings);
    // A size set since the layout counts at once; observers were told the laid out one.
    s.tick(110).unwrap();
    let now = text(&s);
    assert!(
        now.contains("300 | ") && now.contains("rel 600x80"),
        "{now}"
    );
    // Scrolling moves what is measured from the top of the screen, and the page hears of it.
    assert!(s.follows_scroll().unwrap());
    s.scrolled(2).unwrap();
    assert!(text(&s).contains("scrolled 32 16"), "{}", text(&s));
    // Something hidden since has no box, whatever the layout said.
    s.tick(210).unwrap();
    assert!(text(&s).contains("gone 0 "), "{}", text(&s));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn a_page_that_answers_every_layout_with_another_size_comes_to_rest() {
    let mut s = session(
        "document.body.id='body';let n=0;new ResizeObserver(()=>{n++;result.textContent='told '+n;}).observe(document.body);",
        80,
    );
    for round in 0..100 {
        place(&mut s, &[("body", [0, 0, 80, 1 + round % 2])]);
        s.tick(20 * (round + 1)).unwrap();
    }
    let told: u32 = text(&s)
        .split_once("told ")
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap();
    assert!((2..=20).contains(&told), "{told}");
}

#[test]
fn observers_follow_the_reader_once_the_place_on_the_page_is_known() {
    let mut s = session(
        r#"
        document.body.id='body';
        document.body.insertAdjacentHTML('beforeend','<div id=top>t</div><div id=end></div>');
        const log=[];
        const io=new IntersectionObserver(list=>{
            for(const e of list)log.push(e.target.id+(e.isIntersecting?'+':'-')+e.boundingClientRect.top);
            result.textContent='log '+log.join(' ');
        });
        for(const id of ['top','end'])io.observe(document.getElementById(id));
        "#,
        80,
    );
    let rows = 24;
    place(
        &mut s,
        &[
            ("body", [0, 0, 80, 400]),
            ("top", [0, 0, 80, 1]),
            ("end", [0, 399, 80, 1]),
        ],
    );
    s.tick(20).unwrap();
    // Nobody reads yet, as when a page is printed: everything counts as seen.
    let before = text(&s);
    assert!(
        before.contains("top+") && before.contains("end+"),
        "{before}"
    );
    assert!(!before.contains('-'), "{before}");
    assert!(s.follows_scroll().unwrap());
    // The reader is at the top: the end is far away.
    s.scrolled(0).unwrap();
    s.tick(40).unwrap();
    let start = text(&s);
    assert!(start.contains(&format!("end-{}", 399 * 16)), "{start}");
    assert!(!start.contains("top-"), "{start}");
    // Near the end: it is seen, and the top is not any more.
    s.scrolled(400 - rows).unwrap();
    s.tick(60).unwrap();
    let last = text(&s);
    assert!(
        last.contains("top-") && last.matches("end+").count() == 2,
        "{last}"
    );
    // Nothing changed: nothing is told again.
    s.tick(80).unwrap();
    assert_eq!(text(&s), last);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn a_list_that_watches_its_own_new_end_does_not_load_all_of_itself() {
    let mut s = session(
        r#"
        document.body.id='body';
        let count=0;
        const io=new IntersectionObserver(list=>{
            for(const e of list)if(e.isIntersecting){io.unobserve(e.target);more();}
        });
        function more(){
            const end=document.createElement('p');end.id='e'+(++count);
            document.body.append(end);io.observe(end);
            result.textContent='has '+count;
        }
        more();
        "#,
        80,
    );
    let mut at = 0;
    let mut turn = |s: &mut Session| {
        at += 20;
        let count: u32 = text(s)
            .split_once("has ")
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let ids: Vec<String> = (1..=count).map(|n| format!("e{n}")).collect();
        let mut places = vec![("body", [0, 0, 80, count * 40])];
        places.extend(
            ids.iter()
                .zip(1..)
                .map(|(id, n)| (id.as_str(), [0, n * 40 - 1, 80, 1])),
        );
        place(s, &places);
        s.scrolled(0).unwrap();
        s.tick(at).unwrap();
        count
    };
    let counts: Vec<u32> = (0..20).map(|_| turn(&mut s)).collect();
    let last = *counts.last().unwrap();
    // Two screens ahead, and a little for what was seen before the reader's place was known.
    assert!((2..=4).contains(&last) && counts[10] == last, "{counts:?}");
}

#[test]
fn the_top_of_the_page_does_not_wait_for_all_that_another_observer_watches() {
    let mut s = session(
        r#"
        document.body.id='body';
        document.body.insertAdjacentHTML('beforeend','<img id=late><img id=photo><div id=rest>'+'<i></i>'.repeat(200));
        const far=new IntersectionObserver(()=>{}),log=[];
        const photos=new IntersectionObserver(list=>{
            for(const e of list)log.push(e.target.id);
            result.textContent='log '+log.join(' ');
        });
        setTimeout(()=>{
            for(const i of document.querySelectorAll('i'))far.observe(i);
            photos.observe(late);photos.observe(photo);
        },10);
        "#,
        80,
    );
    place(
        &mut s,
        &[
            ("body", [0, 0, 80, 400]),
            ("photo", [0, 2, 20, 5]),
            ("rest", [0, 100, 80, 20]),
            ("late", [0, 90, 20, 5]),
        ],
    );
    s.tick(20).unwrap();
    s.tick(40).unwrap();
    assert!(text(&s).contains("log photo late"), "{}", text(&s));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}
