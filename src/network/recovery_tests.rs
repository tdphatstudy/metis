use super::*;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

const SOURCE: &str = "https://app.invalid/results";

fn cached(url: &str) -> Cached {
    Cached {
        method: reqwest::Method::GET,
        history: Default::default(),
        status: reqwest::StatusCode::OK,
        challenge: None,
        request: RenderRequest {
            version: 1,
            html: String::new(),
            width: 80,
            rows: 24,
            javascript: true,
            reader: false,
            pictures: false,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: Default::default(),
            base_url: url.into(),
            csp: vec![],
            navigation_timing: None,
            storage: Default::default(),
            limits: Default::default(),
            new_layout: false,
        },
        url: url.into(),
        warnings: vec![],
        script_http_requests: 0,
        module_requests: 0,
        script_http_bytes: Default::default(),
        dynamic_script_bytes: Default::default(),
        document: 7,
        outgrown: false,
        script_realm: 3,
        script_posts: Default::default(),
    }
}

fn pushed(url: &str) -> NavigationCommit {
    NavigationCommit {
        kind: NavigationKind::PushState,
        url: url.into(),
        same_document: true,
    }
}

fn route(href: &str, committed: &str) -> Option<Route> {
    Route::from_click((href, SOURCE), &[pushed(committed)], &cached(committed))
}

#[test]
fn only_a_pushed_same_origin_link_becomes_a_recovery_route() {
    let exact = "https://app.invalid/watch?v=1";
    assert_eq!(route(exact, exact).unwrap().target.as_str(), exact);
    // The page dropped trailing query fields from the address it shows. The
    // request still goes to the link the user selected, with all of them.
    let full = "https://app.invalid/watch?v=1&pp=abc";
    let kept = route(full, exact).unwrap();
    assert_eq!(kept.target.as_str(), full);
    assert_eq!(kept.committed, exact);

    for (href, committed) in [
        (exact, "https://app.invalid/watch?v=2"),
        ("https://app.invalid/watch?v=12", exact),
        ("https://app.invalid/watch&x=1", "https://app.invalid/watch"),
        ("https://other.invalid/watch", "https://other.invalid/watch"),
        ("http://app.invalid/watch", "http://app.invalid/watch"),
        (
            "https://app.invalid/watch#part",
            "https://app.invalid/watch#part",
        ),
        (
            "https://app.invalid/results?page=2",
            "https://app.invalid/results?page=2",
        ),
        (
            "https://user:secret@app.invalid/watch",
            "https://user:secret@app.invalid/watch",
        ),
        ("javascript:void(0)", "javascript:void(0)"),
        ("/watch", "https://app.invalid/watch"),
    ] {
        assert!(route(href, committed).is_none(), "{href} -> {committed}");
    }
}

#[test]
fn any_other_history_activity_is_not_a_recovery_route() {
    let url = "https://app.invalid/watch";
    let from = |commits: &[NavigationCommit], page: &str| {
        Route::from_click((url, SOURCE), commits, &cached(page)).is_some()
    };
    assert!(from(&[pushed(url)], url));
    assert!(!from(&[], url));
    assert!(!from(&[pushed(url), pushed(url)], url));
    // The document no longer shows what was pushed.
    assert!(!from(&[pushed(url)], "https://app.invalid/elsewhere"));
    for kind in [
        NavigationKind::ReplaceState,
        NavigationKind::Assign,
        NavigationKind::Reload,
        NavigationKind::TraverseState { delta: -1 },
    ] {
        assert!(
            !from(
                &[NavigationCommit {
                    kind,
                    ..pushed(url)
                }],
                url
            ),
            "{kind:?}"
        );
    }
    let loaded = NavigationCommit {
        same_document: false,
        ..pushed(url)
    };
    assert!(!from(&[loaded], url));
}

#[test]
fn a_route_expires_with_its_document_realm_address_policy_and_age() {
    let url = "https://app.invalid/watch";
    let fresh = || route(url, url).unwrap();
    assert!(fresh().current(&cached(url)));
    let changes: [fn(&mut Cached); 4] = [
        |page| page.document += 1,
        |page| page.script_realm += 1,
        |page| page.url = "https://app.invalid/later".into(),
        |page| page.request.csp = vec!["script-src 'none'".into()],
    ];
    for (index, change) in changes.into_iter().enumerate() {
        let mut page = cached(url);
        change(&mut page);
        assert!(!fresh().current(&page), "change {index}");
    }
    let mut old = fresh();
    old.start = Instant::now()
        .checked_sub(Duration::from_secs(21))
        .expect("monotonic clock is older than the recovery window");
    assert!(!old.current(&cached(url)));
    let mut expanded = cached(url);
    expanded.request.limits.mode = crate::limits::ResourceMode::Expanded;
    assert!(old.current(&expanded));
    old.start = Instant::now().checked_sub(Duration::from_secs(76)).unwrap();
    assert!(!old.current(&expanded));
}

/// Answers every request with `response` and records the request lines.
fn server(response: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 4096];
            let n = stream.read(&mut request).unwrap_or(0);
            let line = String::from_utf8_lossy(&request[..n])
                .lines()
                .next()
                .unwrap_or_default()
                .to_owned();
            log.lock().unwrap().push(line);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (origin, seen)
}

fn exhausted(value: bool) -> Reply {
    let mut page = metis_engine::engine::render_with_policy(
        b"<p>old view</p>",
        80,
        &Default::default(),
        SOURCE,
        &[],
    )
    .unwrap();
    page.script_failed = value;
    Reply {
        id: 0,
        page: Some(page),
        frame: None,
        prevented: true,
        error: None,
        navigation: None,
        script_http: Vec::new(),
        sockets: Vec::new(),
        import_targets: Vec::new(),
        commits: Vec::new(),
        storage: Default::default(),
    }
}

/// A broker holding a document whose link was just pushed into history.
fn clicked(origin: &str, profile: &std::path::Path) -> Broker {
    let mut broker = Broker::new(profile, Default::default()).unwrap();
    let url = format!("{origin}/watch?v=1");
    let source = format!("{origin}/results");
    broker.cache.insert(broker.key, cached(&url));
    let mut click = exhausted(false);
    click.commits = vec![pushed(&url)];
    broker
        .recover_route(click, Some((&url, &source)), 80, 23)
        .unwrap();
    assert!(broker.recovery.is_some());
    broker
}

fn profile(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("metis-recovery-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn a_healthy_page_keeps_the_route_and_sends_nothing() {
    let (origin, seen) = server("HTTP/1.1 500 No\r\nContent-Length: 0\r\n\r\n");
    let directory = profile("healthy");
    let mut broker = clicked(&origin, &directory);
    broker
        .recover_route(exhausted(false), None, 80, 23)
        .unwrap();
    assert!(broker.recovery.is_some());
    assert!(seen.lock().unwrap().is_empty());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_click_the_page_did_not_cancel_is_not_remembered() {
    let directory = profile("unprevented");
    let mut broker = clicked("http://127.0.0.1:1", &directory);
    broker.recovery = None;
    let url = broker.cache[&broker.key].url.clone();
    let mut click = exhausted(false);
    click.prevented = false;
    click.commits = vec![pushed(&url)];
    broker
        .recover_route(click, Some((&url, "http://127.0.0.1:1/results")), 80, 23)
        .unwrap();
    assert!(broker.recovery.is_none());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn leaving_the_document_forgets_the_route() {
    let directory = profile("leave");
    let mut broker = clicked("http://127.0.0.1:1", &directory);
    broker.select(broker.key);
    assert!(broker.recovery.is_some());
    broker.select((broker.key.0, broker.key.1 + 1));
    assert!(broker.recovery.is_none());
    for leave in [
        |broker: &mut Broker| {
            broker.resume_tab(9);
        },
        |broker: &mut Broker| broker.suspend(),
    ] {
        let mut broker = clicked("http://127.0.0.1:1", &directory);
        leave(&mut broker);
        assert!(broker.recovery.is_none());
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn refused_recovery_responses_keep_the_old_page_and_are_not_retried() {
    for (name, response) in [
        (
            "redirect",
            "HTTP/1.1 302 Found\r\nLocation: /elsewhere\r\nContent-Length: 0\r\n\r\n",
        ),
        (
            "status",
            "HTTP/1.1 503 Busy\r\nContent-Type: text/html\r\nContent-Length: 0\r\n\r\n",
        ),
        (
            "text",
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nhi",
        ),
        (
            "attachment",
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Disposition: attachment\r\nContent-Length: 2\r\n\r\nhi",
        ),
    ] {
        let (origin, seen) = server(response);
        let directory = profile(name);
        let mut broker = clicked(&origin, &directory);
        let reply = broker.recover_route(exhausted(true), None, 80, 23).unwrap();
        assert!(reply.page.unwrap().lines.join("\n").contains("old view"), "{name}");
        assert!(broker.recovery.is_none(), "{name}");
        assert!(broker.download.is_none(), "{name}");
        broker.recover_route(exhausted(true), None, 80, 23).unwrap();
        assert_eq!(*seen.lock().unwrap(), ["GET /watch?v=1 HTTP/1.1"], "{name}");
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[test]
fn a_later_page_of_the_same_turn_keeps_the_script_failure() {
    let mut page = exhausted(true).page;
    super::super::replace_page(&mut page, None);
    super::super::replace_page(&mut page, exhausted(false).page);
    assert!(page.unwrap().script_failed);
}

#[test]
fn recovery_after_a_long_route_still_sends_the_link() {
    let (origin, seen) = server("HTTP/1.1 503 Busy\r\nContent-Length: 0\r\n\r\n");
    let directory = profile("slow");
    let mut broker = clicked(&origin, &directory);
    let earlier = Instant::now().checked_sub(Duration::from_secs(40)).unwrap();
    broker.chains.insert(broker.key.0, (3, earlier));
    broker.recover_route(exhausted(true), None, 80, 23).unwrap();
    assert_eq!(*seen.lock().unwrap(), ["GET /watch?v=1 HTTP/1.1"]);
    assert_eq!(broker.chains[&broker.key.0].0, 3);
    std::fs::remove_dir_all(directory).unwrap();
}
