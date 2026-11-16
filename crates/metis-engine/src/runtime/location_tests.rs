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
    assert_eq!(request.base.as_deref(), Some("/assets/"));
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
