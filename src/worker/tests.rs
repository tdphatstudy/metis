use super::*;
#[test]
fn failure_diagnostics_name_the_operation_and_hide_page_text() {
    use anyhow::Context;
    let error = Err::<(), _>(anyhow::anyhow!("secret page text <script>"))
        .context("JavaScript execution deadline exceeded (script 37 evaluation)")
        .context("DOM bootstrap failed")
        .unwrap_err();
    let message = failure_message("render", &error);
    assert_eq!(
        message,
        "Document operation failed or exceeded its limits (render: DOM bootstrap failed <- JavaScript execution deadline exceeded (script 37 evaluation))"
    );
    let opaque = anyhow::anyhow!("page-controlled\u{1b}[31m text");
    let message = failure_message("event", &opaque);
    assert!(message.contains("event: unclassified failure"));
    assert!(!message.contains("page-controlled"));
}
#[test]
fn failure_diagnostics_bound_context_length() {
    let long = format!("DOM {}", "x".repeat(400));
    let message = failure_message("tick", &anyhow::anyhow!(long));
    assert!(message.contains("tick: unclassified failure"));
}
#[test]
fn serialized_document_cannot_raise_trusted_worker_capacity() {
    use crate::limits::{Limits, ResourceMode};
    let request = RenderRequest {
        version: 1,
        html: "<p>page</p>".into(),
        width: 80,
        rows: 24,
        javascript: false,
        reader: false,
        pictures: false,
        script_sources: Default::default(),
        style_imports: Default::default(),
        resources: Default::default(),
        base_url: "https://fixture.invalid/".into(),
        csp: vec![],
        navigation_timing: None,
        storage: Default::default(),
        limits: Limits::expanded(),
        new_layout: false,
    };
    let serialized = serde_json::to_vec(&request).unwrap();
    let request: RenderRequest = serde_json::from_slice(&serialized).unwrap();
    assert!(validate_worker_request(&request, ResourceMode::Standard, 192).is_err());
    assert!(validate_worker_request(&request, ResourceMode::Expanded, 192).is_err());
    validate_worker_request(&request, ResourceMode::Expanded, 384).unwrap();
}
#[test]
fn failed_script_initialization_reports_bounded_cause_and_keeps_original_html() {
    let request = RenderRequest {
        version: 1,
        html: "<p>Original readable page</p><script>while(true){}</script>".into(),
        width: 80,
        rows: 24,
        javascript: true,
        reader: false,
        pictures: false,
        script_sources: Default::default(),
        style_imports: Default::default(),
        resources: Default::default(),
        base_url: "https://fixture.invalid/".into(),
        csp: vec![],
        navigation_timing: None,
        storage: Default::default(),
        limits: crate::limits::Limits {
            javascript_timeout_ms: 10,
            ..Default::default()
        },
        new_layout: false,
    };
    let mut document = Document::new(request).unwrap();
    assert!(document.vm.is_none());
    let page = document.page(80, false).unwrap().unwrap();
    assert!(page.text().contains("Original readable page"));
    let warning = page
        .warnings
        .iter()
        .find(|warning| {
            warning
                .starts_with("JavaScript failed or reached resource limit; showing original HTML")
        })
        .unwrap();
    assert!(
        warning.contains("JavaScript execution deadline exceeded"),
        "{warning}"
    );
    assert!(warning.len() < 300 && !warning.contains(['\n', '\t', '\x1b']));
}

#[test]
fn idle_timer_and_message_queues_publish_their_final_pending_state_without_dom_changes() {
    for script in [
        "setTimeout(()=>{},1);",
        "const channel=new MessageChannel();channel.port1.onmessage=()=>{};channel.port2.postMessage(null);",
    ] {
        let request=RenderRequest {
            version:1,html:format!("<p>Stable content</p><script>{script}</script>"),width:80, rows:24,javascript:true,
            reader: false,
            pictures: false,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: Default::default(),base_url:"https://fixture.invalid/".into(),navigation_timing:None,storage:Default::default(),csp:vec![],limits:Default::default(),
            new_layout: false,
        };
        let mut document=Document::new(request).unwrap();
        let first=document.page(80,false).unwrap().unwrap();
        assert!(first.has_timers,"{script}: {:?}",first.warnings);
        document.vm.as_mut().unwrap().tick(1).unwrap();
        let last=document.page(80,true).unwrap().expect("pending state change must reach broker");
        assert_eq!(first.lines,last.lines);assert!(!last.has_timers);
        let settled = document.page(80, true).unwrap().expect("settled page stops polling");
        assert!(!settled.has_timers);
    }
}
fn reflow_document(html: &str, javascript: bool) -> Document {
    Document::new(RenderRequest {
        version: 1,
        html: html.into(),
        width: 60,
        rows: 24,
        javascript,
        reader: false,
        pictures: false,
        script_sources: Default::default(),
        style_imports: Default::default(),
        resources: Default::default(),
        base_url: "https://fixture.invalid/".into(),
        navigation_timing: None,
        storage: Default::default(),
        csp: vec![],
        limits: Default::default(),
        new_layout: false,
    })
    .unwrap()
}

#[test]
fn stylesheet_responses_never_become_classic_or_module_script_sources() {
    let html = r#"<link rel=stylesheet href="/both"><script src="/both"></script>
        <script type="module">import '/both';</script>
        <p id="r">pending</p><script>document.getElementById('r').textContent=globalThis.label||'safe';</script>"#;
    let mut request = reflow_document("<p>initial</p>", false).request;
    request.html = html.into();
    request.javascript = true;
    request
        .resources
        .insert("/both".into(), "globalThis.label='stylesheet ran'".into());
    let mut doc = Document::new(request.clone()).unwrap();
    let page = doc.page(60, false).unwrap().unwrap();
    assert!(page.text().contains("safe"), "{:?}", page.lines);
    // A fresh broker request must be made for the import.
    let pending = doc
        .vm
        .as_mut()
        .unwrap()
        .take_script_http()
        .unwrap()
        .unwrap();
    assert_eq!(pending.target, "https://fixture.invalid/both");
    assert!(pending.script.unwrap().module);
    drop(doc);
    request
        .script_sources
        .insert("/both".into(), "globalThis.label='script ran'".into());
    let mut doc = Document::new(request).unwrap();
    let page = doc.page(60, false).unwrap().unwrap();
    assert!(page.text().contains("script ran"), "{:?}", page.lines);
}

#[test]
fn markup_that_cannot_run_script_is_recognised_conservatively() {
    for quiet in [
        "<p>Turn on = off</p>",
        "<p>Python=3 and icon=2</p>",
        "<a href='/javascripture'>x</a><p class=on>y</p>",
        "<p data-on=1 title='on'>z</p>",
        "<p>ok <style>p{color:red}</style></p>",
        "",
    ] {
        assert!(!may_run_script(quiet), "{quiet}");
    }
    for scripted in [
        "<script>1</script>",
        "<SCRIPT src=a.js></SCRIPT>",
        "<svg><script>1</script></svg>",
        "<noscript>x</noscript>",
        "<form><BUTTON>Go</BUTTON></form>",
        "<details><SUMMARY>Read more</SUMMARY>Body</details>",
        "<body onload=init()>",
        "<a href='#' ONCLICK = 'go()'>x</a>",
        "<img src=x onerror\n=boom()>",
        "<div title=a/onmouseover=boom()>",
        "<a href='JavaScript:void(0)'>x</a>",
        "<a href=\"x\"onfocus=a()>x</a>",
    ] {
        assert!(may_run_script(scripted), "{scripted}");
    }
}

#[test]
fn script_free_pages_skip_the_vm_and_render_like_the_static_path() {
    let html = "<h1>Title</h1><p>Plain <a href='/x'>link</a> text</p><ul><li>One</li><li>Two</li></ul><form action='/s'><input name=q><input type=submit value=Go></form>";
    let mut quiet = reflow_document(html, true);
    assert!(quiet.vm.is_none() && !quiet.request.javascript);
    let page = quiet.page(60, false).unwrap().unwrap();
    let mut off = reflow_document(html, false);
    let expected = off.page(60, false).unwrap().unwrap();
    assert_eq!(page.lines, expected.lines);
    assert_eq!(page.links.len(), 2, "the link and the form");
    assert!(page.warnings.is_empty() && !page.has_timers);
    // Resizing still works without a VM.
    let wide = quiet.page(100, true).unwrap().unwrap();
    assert!(wide.text().contains("Plain"));
    for scripted in [
        "<p>Hi</p><script>document.title='t'</script>",
        "<button onclick=\"document.title='t'\">Go</button>",
        "<p>Hi</p><noscript>Enable JavaScript</noscript>",
        "<form><button>Go</button></form>",
    ] {
        let document = reflow_document(scripted, true);
        assert!(
            document.vm.is_some() && document.request.javascript,
            "{scripted}"
        );
    }
}

#[test]
fn failed_snapshot_keeps_only_the_last_complete_layout() {
    let mut document = reflow_document(
        r#"<main>Shell</main><script>
        const root=document.querySelector('main');
        root.innerHTML='<a href="/result">Loaded result</a>';
        setTimeout(()=>{
          root.textContent='Broken partial output';
          let node=root;
          for(let i=0;i<270;i++) node=node.appendChild(document.createElement('div'));
        },1);
    </script>"#,
        true,
    );
    let first = document.page(60, false).unwrap().unwrap();
    assert!(first.text().contains("Loaded result"));
    document.vm.as_mut().unwrap().tick(4).unwrap();
    let retained = document.page(60, true).unwrap().unwrap();
    assert!(document.vm.is_none() && !retained.has_timers);
    assert_eq!(retained.lines, first.lines);
    assert!(retained
        .warnings
        .iter()
        .any(|w| w.contains("showing last rendered page")));
    let resized = document.page(100, false).unwrap().unwrap();
    assert_eq!(resized.links[0].target, "/result");
    assert!(!resized.text().contains("Broken") && !resized.text().contains("Shell"));
    assert_eq!(document.parses, 1);
}

#[test]
fn failed_first_snapshot_uses_original_html() {
    let mut document = reflow_document(
        r#"<main>Original</main><script>
        let node=document.querySelector('main');node.textContent='Incomplete';
        for(let i=0;i<270;i++)node=node.appendChild(document.createElement('div'));
    </script>"#,
        true,
    );
    let page = document.page(60, false).unwrap().unwrap();
    assert!(page.text().contains("Original") && !page.text().contains("Incomplete"));
    assert!(document.vm.is_none() && !page.has_timers);
    assert!(page
        .warnings
        .iter()
        .any(|w| w.contains("showing original HTML")));
}

#[test]
fn summary_toggles_only_its_body_and_hides_fixed_actions_across_reflow() {
    let mut document = reflow_document(
        r#"<details><p>Before</p><summary>Languages</summary>
            <img src='/icon.png' alt='Icon'><a href='/one'>First</a>
            <details><summary>More</summary>Nested text</details>
            <summary>Extra</summary><h2>Translated pages</h2>
            <div style="position:fixed;right:0;bottom:0"><a href='/help'>Help</a></div>
            </details><p>Article</p>"#,
        true,
    );
    let first = document.page(60, false).unwrap().unwrap();
    let id = first.links[0].node_id.unwrap();
    let check_closed = |page: &engine::Page| {
        assert_eq!(page.links.len(), 1);
        assert!(page.links[0].click_only && page.text().contains("[1]+ Languages"));
        assert!(!page.text().contains("Before") && !page.text().contains("Extra"));
        assert!(page.images.is_empty() && page.dock.is_none());
        assert!(page.headings.is_empty());
    };
    check_closed(&first);
    assert!(!document
        .vm
        .as_mut()
        .unwrap()
        .event(id, "click", None)
        .unwrap());
    let open = document.page(60, true).unwrap().unwrap();
    assert!(open.text().contains("[1]- Languages") && open.text().contains("Before"));
    assert!(open.text().contains("Extra") && !open.text().contains("Nested text"));
    assert_eq!(open.headings.len(), 1);
    assert!(open.lines[open.headings[0]].contains("Translated pages"));
    assert_eq!(open.images.len(), 1);
    assert!(open.dock.is_some());
    assert_eq!(open.links.len(), 4);
    assert_eq!(open.links[1].target, "/one");
    let nested = open.links[2].node_id.unwrap();
    document
        .vm
        .as_mut()
        .unwrap()
        .event(nested, "click", None)
        .unwrap();
    assert!(document
        .page(45, false)
        .unwrap()
        .unwrap()
        .text()
        .contains("Nested text"));
    document
        .vm
        .as_mut()
        .unwrap()
        .event(id, "click", None)
        .unwrap();
    check_closed(&document.page(45, true).unwrap().unwrap());
}

#[test]
fn disclosure_content_remains_readable_without_a_live_action() {
    let html = "<details><summary data-metis-node-id='3'>More</summary>Answer</details><details>Unlabelled</details>";
    for javascript in [false, true] {
        let mut doc = reflow_document(html, javascript);
        let page = doc.page(60, false).unwrap().unwrap();
        assert!(page.text().contains("Unlabelled"));
        let readable = if javascript {
            assert!(!page.text().contains("Answer"));
            doc.stop_script();
            doc.page(50, false).unwrap().unwrap()
        } else {
            page
        };
        assert!(readable.text().contains("Answer") && readable.links.is_empty());
    }
}

#[test]
fn click_reuses_simple_text_then_reparses_a_new_link() {
    let mut document = reflow_document(
        r#"<button>Change</button><p>Original</p><script>
          const label=document.querySelector('p');
          let count=0;
          document.querySelector('button').onclick=()=>{
            if (++count===1) label.textContent='Updated';
            else label.innerHTML='<a href="/next">Next</a>';
          };
        </script>"#,
        true,
    );
    let first = document.page(60, false).unwrap().unwrap();
    let target = first.links[0].node_id.unwrap();
    for (expected, parses) in [("Updated", 1), ("Next", 2)] {
        document
            .vm
            .as_mut()
            .unwrap()
            .event(target, "click", None)
            .unwrap();
        let page = document.page(60, true).unwrap().unwrap();
        assert!(page.text().contains(expected));
        assert_eq!(document.parses, parses);
        assert_eq!(page.links.len(), parses);
        if parses == 2 {
            assert_eq!(page.links[1].target, "/next");
            assert_ne!(page.links[1].node_id, Some(target));
        }
    }
}

#[test]
fn reflow_reuses_the_parse_but_rechecks_media_and_dom_changes() {
    let mut document = reflow_document(
        r#"<style>@media (max-width:640px){.wide{display:none}}</style>
            <a class=wide href="/a">Wide</a><p id="msg">Original</p>
            <script>setTimeout(()=>document.getElementById('msg').textContent='Changed',1)</script>"#,
        true,
    );
    let first = document.page(60, false).unwrap().unwrap();
    assert!(first.links.is_empty());
    let bytes = document.last_html.clone().unwrap();
    let wide = document.page(100, false).unwrap().unwrap();
    assert_eq!(wide.links.len(), 1);
    assert!(wide.text().contains("Original"));
    assert!(Rc::ptr_eq(&bytes, document.last_html.as_ref().unwrap()));
    assert_eq!(document.parses, 1);

    document.vm.as_mut().unwrap().tick(5).unwrap();
    let changed = document.page(100, true).unwrap().unwrap();
    assert!(changed.text().contains("Changed"));
    assert_eq!(document.parses, 1);
    document.advance(|_| anyhow::bail!("test failure"));
    let retained = document.page(60, false).unwrap().unwrap();
    assert!(retained.links.is_empty());
    assert!(retained.text().contains("Changed"));
    assert_eq!(document.parses, 1);
}

#[test]
fn static_reflow_only_retains_bounded_larger_trees_after_a_second_layout() {
    for (html, parses) in [
        ("<p>Stable</p>".to_owned(), 1),
        (format!("<p>Stable</p><!--{}-->", "x".repeat(512 * 1024)), 2),
        (format!("<p>Stable</p>{}", "<!---->".repeat(6000)), 2),
        (
            format!("<p>Stable</p><!--{}-->", "x".repeat(1536 * 1024)),
            3,
        ),
        (format!("<p>Stable</p>{}", "<!---->".repeat(32_000)), 3),
    ] {
        let mut document = reflow_document(&html, false);
        for width in [60, 100, 70] {
            assert!(document
                .page(width, false)
                .unwrap()
                .unwrap()
                .text()
                .contains("Stable"));
        }
        assert_eq!(document.parses, parses);
        assert!(document.last_html.is_none());
    }
}

#[test]
fn larger_tree_reuse_preserves_responsive_layout_and_respects_worker_memory() {
    let html = format!(
        "<style>@media (max-width:640px){{a{{display:none}}}}</style><a href='/a'>Action</a>{}",
        "<!---->".repeat(6000)
    );
    for (budget, parses) in [(192, 2), (128, 3)] {
        let mut doc = reflow_document(&html, false);
        doc.request.limits.worker_memory_mb = budget;
        for (width, links) in [(60, 0), (100, 1), (64, 0)] {
            let page = doc.page(width, false).unwrap().unwrap();
            assert_eq!(page.links.len(), links);
            assert_eq!(page.text().contains("Action"), links == 1);
        }
        assert_eq!(doc.parses, parses);
    }
}

#[test]
fn heavy_changing_pages_are_throttled_but_light_ones_are_not() {
    let request = RenderRequest {
        version: 1,
        html: "<p id=a>one</p><script>setInterval(()=>{document.getElementById('a').textContent=String(Math.random())},1);</script>".into(),
        width: 80, rows:24,
        javascript: true,
        reader: false,
        pictures: false,
        script_sources: Default::default(),
        style_imports: Default::default(),
        resources: Default::default(),
        base_url: "https://fixture.invalid/".into(),
        navigation_timing: None,
        storage: Default::default(),
        csp: vec![],
        limits: Default::default(),
        new_layout: false,
    };
    let mut document = Document::new(request).unwrap();
    assert!(document.page(80, false).unwrap().unwrap().has_timers);
    // A page that cost a lot to produce is not re-sent until twice that
    // time has passed...
    document.last_page_cost = Duration::from_millis(400);
    document.last_page_end = Some(Instant::now());
    document.vm.as_mut().unwrap().tick(5).unwrap();
    assert!(document.page(80, true).unwrap().is_none());
    // ...and once it has, the changed page goes out.
    document.last_page_end = Some(Instant::now() - Duration::from_millis(900));
    assert!(document.page(80, true).unwrap().is_some());
    // Cheap pages are never held back.
    document.last_page_cost = Duration::from_millis(5);
    document.last_page_end = Some(Instant::now());
    document.vm.as_mut().unwrap().tick(10).unwrap();
    assert!(document.page(80, true).unwrap().is_some());
}

#[test]
fn a_background_tab_does_not_advance_the_document_clock() {
    let mut doc = reflow_document("<p>Idle</p>", false);
    let start = doc.started;
    let second = Duration::from_secs(1);
    doc.set_suspended(true, start + second);
    doc.set_suspended(true, start + 3 * second);
    doc.set_suspended(false, start + 5 * second);
    doc.set_suspended(false, start + 6 * second);
    assert_eq!(doc.started, start + 4 * second);
    assert!(doc.paused_at.is_none());
}

#[test]
fn standalone_edits_require_live_enabled_controls_and_keep_event_order() {
    let html = r#"
        <input placeholder="Write here">
        <input disabled><input readonly><input type="HIDDEN" value="hidden-token">
        <input type="PASSWORD" value="masked-token">
        <input form="owned"><form id="owned"><input name="inside"></form>
        <fieldset disabled><input></fieldset><div inert><input></div>
        <select multiple><option>no</option></select>
        <select><optgroup disabled><option>not allowed</option></optgroup></select>
        <p id="out">waiting</p>
        <script>
          const node=document.querySelector('input'),log=[];
          const native=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value');
          Object.defineProperty(node,'value',{get:native.get,set(){throw new Error('script setter')}});
          for(const name of ['focus','beforeinput','input','change','keydown','keypress','keyup'])
            node.addEventListener(name,e=>{
              if(!e.isTrusted)throw new Error('untrusted');
              if(name==='beforeinput' && e.data==='reject'){ e.preventDefault(); return; }
              log.push(name);
              if(name==='input' && (!(e instanceof InputEvent)||e.data!==node.value))
                throw new Error('input mismatch');
              if(name==='keyup')document.getElementById('out').textContent=log.join(',')+' '+e.key+' '+node.value;
            });
        </script>"#;
    let mut doc = reflow_document(html, true);
    let page = doc.page(110, false).unwrap().unwrap();
    assert_eq!(page.controls.len(), 2, "{:?}", page.controls);
    assert!(!page.text().contains("hidden-token"));
    assert!(!page.text().contains("masked-token"));
    let id = page.controls[0].node_id.unwrap();
    let vm = doc.vm.as_mut().unwrap();
    assert!(vm.edit_control(id, "password", "wrong").unwrap());
    assert!(vm.edit_control(id, "text", "reject").unwrap());
    assert!(!vm.edit_control(id, "text", "Việt").unwrap());
    let page = doc.page(110, false).unwrap().unwrap();
    assert!(page.warnings.is_empty(), "{:?}", page.warnings);
    assert!(
        page.text()
            .contains("focus,beforeinput,input,change,keydown,keypress,keyup Enter Việt"),
        "{}",
        page.text()
    );
    assert_eq!(page.controls[0].value, "Việt");
    let mut off = reflow_document("<input data-metis-node-id=3>", false);
    let page = off.page(80, false).unwrap().unwrap();
    assert!(page.links.is_empty() && page.controls.is_empty());
}

#[test]
fn standalone_changes_recheck_ownership_and_cannot_target_removed_nodes() {
    let mut doc = reflow_document(
        r#"
        <textarea>first</textarea>
        <select><option>one</option><option disabled>two</option></select>
        <input type=checkbox><script>
          const text=document.querySelector('textarea'),box=document.querySelector('input');
          text.addEventListener('beforeinput',()=>text.remove());
          document.querySelector('select').add(new Option('Three','three'));
          const native=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'checked');
          Object.defineProperty(box,'checked',{get:native.get,set(){throw new Error('script setter')}});
          box.addEventListener('change',()=>document.title='changed '+box.checked);
        </script>"#,
        true,
    );
    let mut page = doc.page(80, false).unwrap().unwrap();
    assert_eq!(page.controls.len(), 3);
    let ids: Vec<_> = page.controls.iter().map(|f| f.node_id.unwrap()).collect();
    let vm = doc.vm.as_mut().unwrap();
    assert!(vm.edit_control(ids[0], "textarea", "second").unwrap());
    assert!(vm.edit_control(ids[0], "textarea", "third").unwrap());
    assert!(vm.edit_control(ids[1], "select", "two").unwrap());
    assert!(!vm.edit_control(ids[1], "select", "three").unwrap());
    assert!(!vm.edit_control(ids[2], "checkbox", "on").unwrap());
    page.links.clear();
    assert!(page.validate().is_err());
    let mut page = doc.page(80, false).unwrap().unwrap();
    assert!(page.warnings.is_empty(), "{:?}", page.warnings);
    assert_eq!(page.title, "changed true");
    assert_eq!(page.controls.len(), 2);
    assert_eq!(page.controls[0].value, "three");
    assert!(page.controls[1].checked && page.text().contains("Three"));
    page.controls[0].options.clear();
    assert!(page.validate().is_err());
}

#[test]
fn css_and_script_reflow_share_both_viewport_dimensions() {
    let mut doc = reflow_document(
        r#"
        <style>
        #compact { display:none }
        @media screen and (400px <= width < 1000px) and (height > 30em) {
            #compact { display:block } #wide { display:none }
        }
        </style>
        <div id=compact>Portrait content</div><div id=wide>Landscape content</div>
        <p id=dims></p>
        <script>
          function measure(){document.getElementById('dims').textContent=innerWidth+' by '+innerHeight;}
          measure();window.addEventListener('resize',measure);
        </script>
        "#,
        true,
    );
    let page = doc.page(60, false).unwrap().unwrap();
    assert!(page.text().contains("Landscape content") && page.text().contains("600 by 384"));
    doc.request.rows = 50;
    let page = doc.page(60, false).unwrap().unwrap();
    assert!(
        page.text().contains("Portrait content") && page.text().contains("600 by 800"),
        "{}",
        page.text()
    );
    assert!(!page.text().contains("Landscape content"));
    let page = doc.page(100, false).unwrap().unwrap();
    assert!(page.text().contains("Landscape content") && page.text().contains("1000 by 800"));
}

#[test]
fn reading_view_preserves_the_live_document_and_links_across_reflow() {
    let mut document = reflow_document(
        r#"<style>
        .columns { display:grid;grid-template-columns:1fr 1fr; width: 25ch }
        .only-wide { display:none } @media(min-width:600px){.only-wide{display:block}}
        </style>
        <header><a href='/home'>Navigation</a></header>
        <main class=columns><h1>Chapter title</h1>
         <nav><a href='/skip'>Menu</a></nav><aside>Promotion</aside>
         <div class=only-wide>Large viewport</div>
         <div style="position:fixed;right:0;bottom:0">Floating action</div>
         <p>Original content</p><button>Count</button><a href='/next'>Next</a>
        </main>
        <footer>Footer</footer>
        <script>let times=0;document.querySelector('button').onclick=()=>{
           document.querySelector('p').textContent='Counted '+(++times);
        };</script>"#,
        true,
    );
    let full = document.page(100, false).unwrap().unwrap();
    assert!(!full.reader && full.text().contains("Navigation"));
    assert!(full.dock.is_some(), "{:?}", full.lines);
    let id = full
        .links
        .iter()
        .find(|l| l.click_only)
        .unwrap()
        .node_id
        .unwrap();
    document.request.reader = true;
    let reading = document.page(100, false).unwrap().unwrap();
    assert!(
        reading.reader && reading.text().contains("Large viewport"),
        "{:?}",
        reading.lines
    );
    for omitted in [
        "Menu",
        "Promotion",
        "Navigation",
        "Floating action",
        "Footer",
    ] {
        assert!(!reading.text().contains(omitted), "{:?}", reading.lines);
    }
    assert_eq!(reading.headings.len(), 1);
    assert!(reading.dock.is_none());
    assert_eq!(reading.links.len(), 2);
    assert_eq!(reading.links[0].node_id, Some(id));
    assert_eq!(reading.links[1].target, "/next");
    assert_eq!(document.parses, 1);
    document
        .vm
        .as_mut()
        .unwrap()
        .event(id, "click", None)
        .unwrap();
    let narrow = document.page(38, false).unwrap().unwrap();
    assert!(narrow.reader && narrow.text().contains("Counted 1"));
    assert!(!narrow.text().contains("Large viewport"));
    document.request.reader = false;
    document
        .vm
        .as_mut()
        .unwrap()
        .event(id, "click", None)
        .unwrap();
    let restored = document.page(100, false).unwrap().unwrap();
    assert!(!restored.reader && restored.text().contains("Navigation"));
    assert!(
        restored.text().contains("Counted 2"),
        "{:?}",
        restored.lines
    );
    assert!(restored.dock.is_some());
}

#[test]
fn reader_requires_an_unambiguous_visible_landmark_and_stays_out_of_closed_content() {
    for fixture in [
        "<main hidden>Hidden</main>",
        "<div style='display:none'><main>Hidden</main></div>",
        "<template><article>Hidden</article></template>",
        "<main><aside>Promotion</aside></main>",
        "<article>First teaser</article><article>Another teaser</article>",
        "<details><summary>Open</summary><main>Hidden</main></details>",
    ] {
        let mut doc = reflow_document(&format!("<p>Normal page</p>{fixture}"), true);
        let page = doc.set_reader(70, true).unwrap().unwrap();
        assert!(!page.reader && !doc.request.reader, "{fixture}");
        assert!(
            page.text().contains("Normal page") && !page.text().contains("Hidden"),
            "{fixture}"
        );
    }
    for fixture in [
        "<article>Article</article>",
        "<section role='main'>Article</section>",
    ] {
        let mut doc = reflow_document(&format!("<p>Outer</p>{fixture}"), false);
        doc.request.reader = true;
        let page = doc.page(70, false).unwrap().unwrap();
        assert!(page.reader && page.text().contains("Article") && !page.text().contains("Outer"));
    }
}

#[test]
fn an_accepted_reader_choice_survives_a_landmark_that_comes_and_goes() {
    let mut document = reflow_document(
        r#"<style>@media(max-width:400px){main{display:none}}</style>
        <header>Navigation</header><main><p>Article</p></main>"#,
        false,
    );
    assert!(document.set_reader(100, true).unwrap().unwrap().reader);
    let narrow = document.page(38, false).unwrap().unwrap();
    assert!(!narrow.reader && narrow.text().contains("Navigation"));
    let wide = document.page(100, false).unwrap().unwrap();
    assert!(wide.reader && !wide.text().contains("Navigation"));
    assert!(!document.set_reader(100, false).unwrap().unwrap().reader);
    assert!(!document.page(100, false).unwrap().unwrap().reader);
}
