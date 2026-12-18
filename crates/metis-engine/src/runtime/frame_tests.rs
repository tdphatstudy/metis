use super::*;

/// Runs a script that stores its result in `#result`; failed checks become warnings.
fn run(headers: &[String], body: &str) -> (String, Vec<String>) {
    let html = format!(
        "<p id='result'>pending</p><div id='host'></div><script>
        const check=(value,message)=>{{if(!value)throw new Error(message);}};
        const frame=attributes=>{{const element=document.createElement('iframe');
            for(const [name,value] of Object.entries(attributes||{{}}))element.setAttribute(name,value);
            document.body.appendChild(element);return element;}};
        const done=()=>{{document.getElementById('result').textContent='verified';}};
        {body}</script>"
    );
    let mut session = Session::new_policy(
        html.as_bytes(),
        &Default::default(),
        "https://example.com/page",
        headers,
        &Default::default(),
    )
    .unwrap();
    for step in 1..=3 {
        session.tick(step * 100).unwrap();
    }
    let text = crate::engine::render(&session.snapshot().unwrap(), 100)
        .unwrap()
        .text();
    (text, session.warnings.clone())
}
fn verified(headers: &[String], body: &str) {
    let (text, warnings) = run(headers, body);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(text.contains("verified"), "{text}");
}

#[test]
fn blank_frame_window_is_a_separate_realm_with_unpatched_built_ins() {
    verified(
        &[],
        r#"
        String.prototype.patched=1;Array.prototype.patched=1;window.pageGlobal=1;
        const element=frame(),view=element.contentWindow;
        check(view && view!==window && element.contentWindow===view,'one stable window');
        check(view.String!==String && view.Object!==Object && view.Array!==Array,'own built-ins');
        check(view.String.prototype.patched===undefined && view.Array.prototype.patched===undefined,'unpatched');
        check(view.pageGlobal===undefined && !('document' in view),'no parent globals or document');
        check(view.window===view && view.self===view && view.frames===view && view.globalThis===view,'self references');
        check(view.parent===window && view.top===window && view.frameElement===element && view.length===0,'embedding');
        check(view.location.href==='about:blank' && view.location.origin===location.origin,'blank address');
        check(view.navigator===navigator && view.performance===performance && view.console===console,'shared services');
        check(element.contentDocument===null,'no frame document');
        check(view.String.fromCharCode(79,75)==='OK' && view.eval('typeof String.prototype.patched')==='undefined','evaluation');
        view.shared=1;check(window.shared===undefined,'writes stay inside the frame');
        view.setTimeout(done,10);"#,
    );
}

#[test]
fn only_connected_blank_frames_have_a_window_and_realms_are_bounded() {
    verified(
        &[],
        r#"
        check(document.createElement('iframe').contentWindow===null,'detached');
        for(const attributes of [{src:'https://example.com/a'},{src:'/a'},{src:'javascript:1'},{srcdoc:'<p>x'},{sandbox:''},{sandbox:'allow-scripts'}])
            check(frame(attributes).contentWindow===null,'not blank '+JSON.stringify(attributes));
        check(!('contentWindow' in document.createElement('div')),'other elements');
        const getter=Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype,'contentWindow').get;
        try{getter.call(document.body);throw new Error('accepted');}catch(error){check(error instanceof TypeError,'brand');}
        const elements=[{},{src:'about:blank'},{src:''},{sandbox:'allow-scripts allow-same-origin'}].map(frame);
        const views=elements.map(element=>element.contentWindow);
        check(views.every(Boolean) && new Set(views).size===4,'four separate windows');
        check(frame().contentWindow===null,'no fifth realm');
        const first=views[0],pristine=first.String;
        elements[0].remove();
        check(elements[0].contentWindow===null,'removed');
        check(first.String===pristine && first.String(7)==='7','a kept reference still works');
        check(frame().contentWindow===null,'a used realm is never handed out again');
        done();"#,
    );
}

#[test]
fn blank_frames_inherit_the_string_evaluation_policy() {
    verified(
        &["script-src 'unsafe-inline'".into()],
        r#"
        const view=frame().contentWindow;
        const blocked=action=>{try{action();return false;}catch(error){return /Content Security Policy/.test(error.message);}};
        check(blocked(()=>view.eval('1')),'frame eval');
        check(blocked(()=>view.Function('return 1')),'frame Function');
        check(blocked(()=>view.eval.call(null,'1')),'indirect frame eval');
        check(blocked(()=>view.Object.constructor('return 1')),'constructor reached through a frame built-in');
        check(blocked(()=>(function(){}).constructor('return 1')),'parent constructor still locked');
        done();"#,
    );
}

#[test]
fn code_running_in_a_blank_frame_is_still_interrupted() {
    let html = b"<p>before</p><script>const f=document.createElement('iframe');document.body.appendChild(f);f.contentWindow.eval('for(;;){}');</script>";
    let error = Session::new(html, &Default::default()).err().unwrap();
    assert!(format!("{error:#}").contains("deadline"), "{error:#}");
}

#[test]
fn a_prepared_runtime_provides_blank_frames() {
    prepare(&Default::default()).unwrap();
    verified(
        &[],
        "check(frame().contentWindow.Object!==Object,'realm');done();",
    );
}
