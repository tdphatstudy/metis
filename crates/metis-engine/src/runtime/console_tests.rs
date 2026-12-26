use super::*;

fn session(script: &str) -> Session {
    let html = format!("<p id=result>pending</p><script>{script}</script>");
    let mut session = Session::new(html.as_bytes(), &Default::default()).unwrap();
    session.tick(100).unwrap();
    session
}

#[test]
fn console_keeps_text_numbers_and_error_details() {
    let session = session(
        "console.log('ready', 3, true, null, undefined, 7n, Symbol('s'));
         console.warn(new TypeError('bad input'));
         console.error({secret: 1}, function named() {});
         console.assert(1 > 2, 'impossible'); console.assert(true, 'silent');
         console.table([1]); console.group('g'); console.groupEnd(); console.time(); console.timeEnd();
         setTimeout(() => console.info('later'), 10);",
    );
    let lines = session.console.join("\n");
    assert!(
        lines.contains("log: ready 3 true null undefined 7 Symbol(s)"),
        "{lines}"
    );
    assert!(lines.contains("warn: TypeError: bad input"), "{lines}");
    assert!(lines.contains("error: [object] [function]"), "{lines}");
    assert!(
        lines.contains("assert: impossible") && !lines.contains("silent"),
        "{lines}"
    );
    assert!(lines.contains("info: later"), "{lines}");
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn console_output_is_bounded() {
    let session = session(
        "console.log('x'.repeat(100000), 'y'.repeat(100000));
         for (let i = 0; i < 10000; i++) console.error('line', i);
         console.log('a\\nb\\u001b[31mc');",
    );
    assert_eq!(session.console.len(), 200);
    assert!(session
        .console
        .iter()
        .all(|line| line.chars().count() <= 500));
    assert_eq!(session.console[1], "error: line 0");
    assert!(
        session.console[199].contains("omitted"),
        "{}",
        session.console[199]
    );
    assert!(session.warnings.is_empty(), "{:?}", session.warnings);
}

#[test]
fn console_does_not_run_page_code_for_values() {
    let session = session(
        "let calls = 0;
         const trap = { toString() { calls++; throw new Error('no'); }, toJSON() { calls++; },
                        get stack() { calls++; return 'x'; } };
         console.log(trap);
         const broken = new Error('quiet');
         Object.defineProperty(broken, 'stack', { get() { throw new Error('no'); } });
         console.log(broken, 'after');
         Array.prototype.toJSON = () => 'not an array';
         String.prototype.slice = () => { throw new Error('no'); };
         console.log('text\\u001b]0;title\\u0007\\tend');
         document.getElementById('result').textContent = 'ran ' + calls;",
    );
    let lines = session.console.join("\n");
    assert!(
        session
            .console
            .iter()
            .all(|line| !line.chars().any(char::is_control)),
        "{lines}"
    );
    assert!(lines.contains("text") && lines.contains("after"), "{lines}");
    let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
    assert!(html.contains("ran 0"), "{html}");
}

#[test]
fn a_page_can_replace_what_the_console_does() {
    let session = session(
        "'use strict';
         const seen = [], original = console.log;
         console.log = (...words) => { seen.push(words.join(' ')); original.apply(console, words); };
         for (const name of ['debug', 'info']) console[name] = () => {};
         console.log('kept', 1); console.debug('dropped');
         console.extra = () => 'mine';
         const whole = console; console = { log() {} }; console.log('nowhere'); console = whole;
         document.getElementById('result').textContent =
             seen.join() + '|' + console.extra() + '|' + Object.prototype.toString.call(console);",
    );
    assert_eq!(session.console, ["log: kept 1"]);
    let html = String::from_utf8(session.snapshot().unwrap()).unwrap();
    assert!(html.contains("kept 1|mine|[object console]"), "{html}");
}

#[test]
fn a_rejection_nobody_claims_is_written_to_the_console() {
    let session = session(
        "Promise.reject(new TypeError('nobody waits'));
         Promise.reject('claimed later').catch(()=>{});
         addEventListener('unhandledrejection', event => {
             if (event.reason === 'the page deals with it') event.preventDefault();
         });
         Promise.reject('the page deals with it');",
    );
    let lines = session.console.join("\n");
    assert!(
        lines.contains("error: Uncaught (in promise) TypeError: nobody waits"),
        "{lines}"
    );
    assert!(!lines.contains("claimed later"), "{lines}");
    assert!(!lines.contains("deals with it"), "{lines}");
}
