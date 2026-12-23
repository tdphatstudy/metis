//! These tests exercise the bridge in the existing sandboxed scripting realm.
//! End-to-end broker/global installation is covered separately by navigation.py.
use super::*;

fn verify(script: &str) {
    let initial = serde_json::json!({
        "href": "https://fixture.invalid:8443/dir/page?before=1#start",
        "origin": "https://fixture.invalid:8443",
        "protocol": "https:",
        "host": "fixture.invalid:8443",
        "hostname": "fixture.invalid",
        "port": "8443",
        "pathname": "/dir/page",
        "search": "?before=1",
        "hash": "#start",
    });
    let source = format!(
        "<!doctype html><p id='location-result'>pending</p><script nonce='trusted'>\
         const initial={initial};let base='../assets/';\
         const api=({factory})(DOMException,Event,initial,()=>base);\
         const check=(value,message)=>{{if(!value)throw new Error(message);}};\
         const reject=(action,name)=>{{try{{action();}}catch(error){{check(error.name===name,'Expected '+name+' got '+error.name);return;}}throw new Error('Missing '+name);}};\
         {script}\
         document.getElementById('location-result').textContent='Location bridge verified';\
         </script>",
        factory = include_str!("location.js"),
    );
    let session = Session::new_policy(
        source.as_bytes(),
        &Default::default(),
        "https://fixture.invalid:8443/dir/page?before=1#start",
        &["script-src 'nonce-trusted'".into()],
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text()
        .contains("Location bridge verified"));
}

#[test]
fn location_reads_committed_url_and_emits_typed_request_time_base_records() {
    verify(
        r#"
        check(api.location instanceof api.Location && Object.prototype.toString.call(api.location)==='[object Location]','Location identity');
        for(const name of ['href','origin','protocol','host','hostname','port','pathname','search','hash'])check(api.location[name]===initial[name],'initial '+name);
        check(String(api.location)===initial.href && !api.pending(),'stringifier/empty queue');
        initial.href='https://changed.invalid/';check(api.location.hostname==='fixture.invalid' && api.location.href.indexOf('/dir/page')>0,'metadata copied');
        check(api.location.assign('next?x=1#part')===undefined && api.pending(),'assign queues');
        base='/later/';let request=api.takeNavigation();
        check(request.kind==='assign' && request.target==='next?x=1#part' && request.base==='../assets/','request-time base snapshot');
        check(!api.pending() && api.takeNavigation()===null && Object.isFrozen(request),'drained immutable record');
        api.location.href={toString(){base='/converted/';return 'converted';}};
        request=api.takeNavigation();check(request.kind==='assign' && request.target==='converted' && request.base==='/converted/','conversion before base capture');
        api.location.replace('/final');request=api.takeNavigation();
        check(request.kind==='replace' && request.target==='/final','replace is distinct');
        api.location.reload();request=api.takeNavigation();
        check(request.kind==='reload' && request.target==='' && request.base===null,'reload ignores API base');
        check(api.location.href==='https://fixture.invalid:8443/dir/page?before=1#start','getters remain committed until broker accepts');
        "#,
    );
}

#[test]
fn location_rejects_forged_receivers_components_and_unbounded_requests() {
    verify(
        r#"
        reject(()=>new api.Location(),'TypeError');
        reject(()=>api.location.assign.call({},'/bad'),'TypeError');
        reject(()=>Object.getOwnPropertyDescriptor(api.location,'href').get.call({}),'TypeError');
        reject(()=>api.location.assign(),'TypeError');reject(()=>api.location.replace(),'TypeError');
        reject(()=>api.location.assign(Symbol('URL')),'TypeError');
        for(const key of ['protocol','host','hostname','port','pathname','search','hash'])reject(()=>{api.location[key]='changed';},'NotSupportedError');
        check(!api.pending(),'unsupported setters do not fake navigation');
        check(Object.getOwnPropertyDescriptor(api.location,'href').configurable===false && Object.getOwnPropertyDescriptor(api.location,'assign').writable===false,'unforgeable members');
        reject(()=>{ 'use strict';api.location.origin='https://changed.invalid';},'TypeError');
        api.location.assign('é'.repeat(4096));
        reject(()=>api.location.replace('é'.repeat(4097)),'QuotaExceededError');
        check(api.takeNavigation().target.length===4096,'invalid call retains previous valid request');
        for(let i=0;i<32;i++)api.location.assign('/'+i);
        reject(()=>api.location.assign('/extra'),'QuotaExceededError');
        check(api.takeNavigation().target==='/31','last valid request wins bounded queue');
        api.location.assign('\uD800');check(api.takeNavigation().target==='\uFFFD','USVString conversion');
        base='x'.repeat(8193);reject(()=>api.location.assign('/base-limit'),'QuotaExceededError');check(!api.pending(),'oversized base rejected');
        base=null;api.location.assign('/recovered');check(api.takeNavigation().target==='/recovered','quota reset after drain');
        "#,
    );
}

#[test]
fn same_document_commits_preserve_identity_and_produce_real_hash_events() {
    verify(
        r#"
        const before=api.location,source=api.location.href,stem=source.slice(0,source.indexOf('#'));
        const info=hash=>({...initial,href:stem+hash,hash:hash==='#'?'':hash});
        let event=api.commit(info('#done'));
        check(api.location===before && api.location.hash==='#done','same realm commit');
        check(event instanceof Event && event instanceof api.HashChangeEvent && event.type==='hashchange' && event.oldURL===source && event.newURL===stem+'#done','hash event fields');
        reject(()=>{'use strict';event.oldURL='changed';},'TypeError');
        check(api.commit(info('#done'))===null,'equal fragment does not fire');
        event=api.commit(info('#'));check(event.newURL===stem+'#' && api.location.hash==='','empty fragment serialized distinctly');
        event=api.commit(info(''));check(event.oldURL===stem+'#' && event.newURL===stem,'absent fragment distinct from empty');
        const saved=api.location.href;
        reject(()=>api.commit({...initial,href:'https://other.invalid/',host:'other.invalid',hostname:'other.invalid',origin:'https://other.invalid',port:'',pathname:'/',search:'',hash:''}),'SecurityError');
        check(api.location.href===saved,'failed commit keeps current state');
        const custom=new api.HashChangeEvent('hashchange',null);
        check(custom.oldURL==='' && custom.newURL==='' && !custom.bubbles && !custom.cancelable,'HashChangeEvent defaults');
        reject(()=>new api.HashChangeEvent(),'TypeError');
        "#,
    );
}

#[test]
fn global_location_installation_uses_document_url_and_retains_realm_after_commit() {
    let mut session=Session::new_policy(br#"<base href='/assets/'><p id='out'>before</p><a id='go'>Go</a><script>
        if(location!==window.location || location!==document.location || document.URL!==location.href || location.pathname!=='/dir/page')throw new Error('installation');
        let count=0;addEventListener('hashchange',e=>document.getElementById('out').textContent='hash '+(++count)+' '+e.oldURL+' '+e.newURL);
        location='#initial';setTimeout(()=>document.location='/timer',50);
        </script>"#,&Default::default(),"https://fixture.invalid/dir/page",&[],&Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let request = session.take_navigation().unwrap().unwrap();
    assert_eq!(request.target, "#initial");
    assert_eq!(
        request.base.as_deref(),
        Some("https://fixture.invalid/assets/")
    );
    assert_eq!(
        request.document_url.as_deref(),
        Some("https://fixture.invalid/dir/page")
    );
    session
        .commit_location(
            &crate::protocol::LocationParts::new("https://fixture.invalid/dir/page#done").unwrap(),
        )
        .unwrap();
    assert!(String::from_utf8(session.snapshot().unwrap())
        .unwrap()
        .contains("hash 1 https://fixture.invalid/dir/page https://fixture.invalid/dir/page#done"));
    let denied = crate::protocol::LocationParts::new("https://other.invalid/").unwrap();
    assert!(session.commit_location(&denied).is_err());
    session.tick(50).unwrap();
    assert_eq!(session.take_navigation().unwrap().unwrap().target, "/timer");
}

#[test]
fn location_component_targets_use_the_committed_url_without_a_base_element() {
    let mut session = Session::new_policy(
        br#"<base href="/ignored/"><script>
          location.hash='#start';
          setTimeout(()=>{location.search='q=a b'},1);
          setTimeout(()=>{location.pathname='with spaces'},2);
          setTimeout(()=>{location.hash=''},3);
        </script>"#,
        &Default::default(),
        "https://fixture.invalid/dir/page?before=1#start",
        &[],
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(session.take_navigation().unwrap().is_none());
    for (time, target) in [
        (1, "https://fixture.invalid/dir/page?q=a%20b#start"),
        (2, "https://fixture.invalid/with%20spaces?before=1#start"),
        (3, "https://fixture.invalid/dir/page?before=1#"),
    ] {
        session.tick(time).unwrap();
        let request = session.take_navigation().unwrap().unwrap();
        assert_eq!(request.target, target);
        assert_eq!(request.base, None);
    }
}

#[test]
fn state_history_clones_entries_and_traverses_asynchronously() {
    let source = br#"<p id='out'>pending</p><script>
      const check=(condition,message)=>{if(!condition)throw Error(message)};
      const reject=(fn,name)=>{try{fn()}catch(e){check(e.name===name,e.name);return}throw Error('Missing '+name)};
      check(history instanceof History && history.length===1 && history.state===null,'initial history');
      const base=location.href, state={value:1};state.self=state;
      history.replaceState(state,'');
      state.value=99;
      check(history.state.value===1 && history.state.self===history.state,'private cloned state');
      history.pushState({value:2},'',base);
      history.state.value=3;
      reject(()=>history.pushState({bad:()=>{}},''),'DataCloneError');
      reject(()=>history.pushState({},'','https://other.invalid/'),'SecurityError');
      reject(()=>history.replaceState({},'','http://['),'SecurityError');
      reject(()=>History.prototype.back.call({}),'TypeError');
      reject(()=>new History(),'TypeError');
      check(history.length===2 && history.state.value===3,'failure atomicity');
      let visits=0;
      onpopstate=event=>{
        check(event.isTrusted && event instanceof PopStateEvent && event.state===history.state,'trusted traversal event');
        if(++visits===1){
          check(event.state.value===1 && location.href===base,'back restores state');
          history.forward();
        }else{
          check(event.state.value===2,'forward restores original clone');
          history.go(0);
          document.getElementById('out').textContent='History traversal verified';
        }
      };
      history.back();
      check(history.state.value===3 && visits===0,'traversal is asynchronous');
      </script>"#;
    let mut session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(session.has_timers().unwrap());
    use crate::protocol::NavigationKind::{PushState, TraverseState};
    for (i, expected) in [
        PushState,
        TraverseState { delta: -1 },
        TraverseState { delta: 1 },
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            session.tick((i - 1) as u32).unwrap();
        }
        let request = session.take_navigation().unwrap().unwrap();
        assert_eq!(request.kind, expected);
        let parts = crate::protocol::LocationParts::new(&request.target).unwrap();
        session.commit_navigation(&parts, request.kind).unwrap();
    }
    assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .text()
        .contains("History traversal verified"));
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    session.tick(2).unwrap();
    assert_eq!(
        session.take_navigation().unwrap().unwrap().kind,
        crate::protocol::NavigationKind::Reload
    );
    assert!(!session.has_timers().unwrap());
}

#[test]
fn history_can_return_to_the_original_url_in_the_same_turn() {
    let source = br#"<p id='out'>pending</p><script>
      const base=location.href;
      history.pushState({page:1},'','/app/route?x=1#top');
      history.replaceState({page:2},'','/other');
      history.pushState({page:3},'',base);
      history.pushState({page:4},'');
      history.pushState({page:5},'',null);
      document.getElementById('out').textContent='RESULT '+history.length+' '+history.state.page+' '+(location.href===base);
      </script>"#;
    let session = Session::new(source, &Default::default()).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    let text = crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .text();
    assert!(text.contains("RESULT 5 5 true"), "{text}");
}

#[test]
fn history_updates_script_metadata_immediately_and_commits_in_order() {
    use crate::protocol::{LocationParts, NavigationKind};
    let mut session = Session::new_policy(
        br#"
      <p id='msg'>pending</p><script>
      const out=document.getElementById('msg');
      function fail(){throw new Error('unexpected history state')}
      history.pushState({page:'a'},'','folder/a');
      history.replaceState({page:'b'},'','b?x=2#done');
      if(location.pathname!=='/folder/b' || history.state.page!=='b')fail();
      if(String(location)!==location.origin+'/folder/b?x=2#done' ||
          document.documentURI!==document.URL || document.URL!==location.href ||
          new URL('next',document.baseURI).pathname!=='/folder/next')fail();
      try{history.pushState({bad:()=>{}},'','/broken');fail();}catch(e){if(e.name!=='DataCloneError')throw e;}
      if(location.pathname!=='/folder/b')fail();
      function reject(value,expected){
        try{history.pushState({},'',value);fail();}catch(e){if(e.name!==expected)throw e;}
      }
      reject('http://fixture.invalid/','SecurityError');
      reject('https://user@fixture.invalid/','SecurityError');
      reject('https://fixture.invalid:4000/','SecurityError');
      reject('javascript:1','SecurityError');
      reject('blob:https://fixture.invalid/a','SecurityError');
      reject('/'+ 'x'.repeat(8192),'QuotaExceededError');
      if(history.length!==2 || history.state.page!=='b')fail();
      onhashchange=()=>out.textContent='unexpected hash';
      setTimeout(()=>{out.textContent+=' '+location.pathname+location.search+location.hash;},1);
      </script>"#,
        &Default::default(),
        "https://fixture.invalid/start",
        &[],
        &Default::default(),
    )
    .unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    for (kind, target) in [
        (
            NavigationKind::PushState,
            "https://fixture.invalid/folder/a",
        ),
        (
            NavigationKind::ReplaceState,
            "https://fixture.invalid/folder/b?x=2#done",
        ),
    ] {
        let request = session.take_navigation().unwrap().unwrap();
        assert_eq!(request.kind, kind);
        assert_eq!(request.target, target);
        assert!(request.base.is_none());
        session
            .commit_navigation(&LocationParts::new(target).unwrap(), kind)
            .unwrap();
        session.context.with(|ctx| {
            assert_eq!(
                ctx.eval::<String, _>("location.pathname").unwrap(),
                "/folder/b"
            );
        });
    }
    assert!(session.take_navigation().unwrap().is_none());
    assert!(session
        .commit_navigation(
            &LocationParts::new("https://other.invalid/").unwrap(),
            NavigationKind::ReplaceState
        )
        .is_err());
    assert!(session
        .commit_navigation(
            &LocationParts::new("https://fixture.invalid/other").unwrap(),
            NavigationKind::TraverseState { delta: -1 }
        )
        .is_err());
    session.tick(1).unwrap();
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
    assert!(crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .text()
        .contains("pending /folder/b?x=2#done"));
}

#[test]
fn request_snapshots_survive_base_replacement_new_routes_and_failed_reopen() {
    for (base, expected) in [
        ("assets/", "/dir/assets/"),
        ("https://name:password@fixture.invalid/wrong/", "/items/"),
        ("javascript:alert(1)", "/items/"),
        ("http://[", "/items/"),
    ] {
        let source = format!(
            r#"<base href="{base}"><script>
          history.pushState(null,'','/items/one');
          const tag=document.querySelector('base'), x=new XMLHttpRequest();
          const req=new Request('product');
          if(req.url!==location.origin+'{expected}product')throw Error('request URL');
          x.open('GET','stock');
          try{{ x.open('GET','https://user@fixture.invalid/'); throw Error('unexpected success'); }}
          catch(e){{ if(e.name!=='SyntaxError')throw e; }}
          history.replaceState(null,'','/cart/index');
          tag.href='/too-late/';
          if(req.clone().url!==req.url)throw Error('clone');
          x.send();
          fetch(req);
        </script>"#
        );
        let mut session = Session::new_policy(
            source.as_bytes(),
            &Default::default(),
            "https://fixture.invalid/dir/page",
            &[],
            &Default::default(),
        )
        .unwrap();
        assert!(session.warnings.is_empty(), "{:?}", session.warnings);
        for name in ["stock", "product"] {
            let request = session.take_script_http().unwrap().unwrap();
            request.validate().unwrap();
            if expected == "/dir/assets/" {
                assert_eq!(
                    request.base.as_deref(),
                    Some("https://fixture.invalid/dir/assets/")
                );
                assert_eq!(
                    request.document_url.as_deref(),
                    Some("https://fixture.invalid/items/one")
                );
                assert_eq!(request.target, name);
            } else {
                assert!(request.base.is_none() && request.document_url.is_none());
                assert_eq!(
                    request.target,
                    format!("https://fixture.invalid/items/{name}")
                );
            }
        }
        assert!(session.take_script_http().unwrap().is_none());
    }
}
