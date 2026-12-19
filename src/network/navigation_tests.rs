use super::*;
use crate::protocol::{NavigationKind, NavigationRequest};
fn cached() -> Cached {
    Cached {
        status: reqwest::StatusCode::OK,
        request: RenderRequest {
            version: 1,
            html: String::new(),
            width: 80,
            rows: 24,
            javascript: true,
            reader: false,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: Default::default(),
            base_url: "https://document.invalid/dir/page?old=1#start".into(),
            csp: vec![],
            navigation_timing: None,
            limits: Default::default(),
        },
        url: "https://document.invalid/dir/page?old=1#start".into(),
        warnings: vec![],
        script_http_requests: 0,
        module_requests: 0,
        script_http_bytes: Default::default(),
        dynamic_script_bytes: Default::default(),
        document: 0,
        script_realm: 0,
        script_posts: Default::default(),
    }
}
fn request(target: &str, base: Option<&str>) -> NavigationRequest {
    NavigationRequest {
        kind: NavigationKind::Assign,
        target: target.into(),
        base: base.map(str::to_owned),
    }
}
#[test]
fn navigation_resolves_request_time_base_but_reload_uses_document_url() {
    let mut page = cached();
    assert_eq!(
        Broker::navigation_target(&page, &request("next", Some("/captured/")))
            .unwrap()
            .as_str(),
        "https://document.invalid/captured/next"
    );
    page.request.csp = vec!["base-uri 'none'".into()];
    assert_eq!(
        Broker::navigation_target(&page, &request("next", Some("https://other.invalid/")))
            .unwrap()
            .as_str(),
        "https://document.invalid/dir/next"
    );
    assert_eq!(
        Broker::navigation_target(
            &page,
            &NavigationRequest {
                kind: NavigationKind::Reload,
                target: String::new(),
                base: None
            }
        )
        .unwrap()
        .as_str(),
        page.url
    );
    assert!(Broker::same_document(
        &page.url,
        "https://document.invalid/dir/page?old=1#other"
    ));
    assert!(!Broker::same_document(
        &page.url,
        "https://document.invalid/dir/page?old=2#start"
    ));
}
#[test]
fn wrapped_transport_failures_classify_without_exposing_request_urls() {
    let timeout = anyhow::Error::new(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        "https://user:secret@example.com/private?token=hidden",
    ))
    .context("response body");
    assert_eq!(
        transport_failure(&timeout).as_deref(),
        Some("Request timed out")
    );
    let failure = anyhow::Error::new(std::io::Error::other(
        "https://user:secret@example.com/private?token=hidden",
    ));
    assert_eq!(
        transport_failure(&failure).as_deref(),
        Some("Request failed")
    );
    assert!(transport_failure(&anyhow::anyhow!("Resource exceeds byte limit")).is_none());
}
#[test]
fn discovery_metadata_cannot_remove_http_policies_or_exceed_policy_bounds() {
    let mut page = cached();
    page.request.csp = vec!["script-src 'none'; base-uri 'none'".into()];
    // A compromised discovery worker can return no policy, or a permissive
    // policy. Neither may discard the broker's actual HTTP response header.
    append_document_policies(&mut page.request.csp, &[]).unwrap();
    append_document_policies(&mut page.request.csp, &["script-src *; base-uri *".into()]).unwrap();
    assert!(Broker::navigation_target(&page, &request("/next", None)).is_err());
    let policy = crate::csp::Policy::new(&page.url, &page.request.csp);
    assert!(!policy.base(&url::Url::parse("https://document.invalid/forged/").unwrap()));
    assert!(!policy.resource(
        &url::Url::parse("https://document.invalid/forged.js").unwrap(),
        true,
        None
    ));
    let count = page.request.csp.len();
    append_document_policies(&mut page.request.csp, &["script-src *; base-uri *".into()]).unwrap();
    assert_eq!(page.request.csp.len(), count);
    assert!(append_document_policies(&mut page.request.csp, &["bad\npolicy".into()]).is_err());
    let mut full = (0..32)
        .map(|i| format!("script-src https://host{i}.invalid"))
        .collect();
    assert!(append_document_policies(&mut full, &["script-src *".into()]).is_err());
    assert_eq!(full.len(), 32);
}
#[test]
fn forged_navigation_cannot_bypass_disabled_scripts_csp_or_url_limits() {
    let mut page = cached();
    for target in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "data:text/html,bad",
        "https://user:secret@example.com/",
        "/bad\npath",
    ] {
        assert!(
            Broker::navigation_target(&page, &request(target, None)).is_err(),
            "{target}"
        );
    }
    assert!(Broker::navigation_target(&page, &request(&"é".repeat(4097), None)).is_err());
    page.request.javascript = false;
    assert!(Broker::navigation_target(&page, &request("/next", None)).is_err());
    page.request.javascript = true;
    for policy in [
        "script-src 'none'",
        "default-src 'none'",
        "sandbox",
        "sandbox allow-same-origin",
        "sandbox allow-scripts",
    ] {
        page.request.csp = vec![policy.into()];
        assert!(
            Broker::navigation_target(&page, &request("/next", None)).is_err(),
            "{policy}"
        );
    }
    page.request.csp = vec!["sandbox allow-scripts allow-same-origin".into()];
    assert!(Broker::navigation_target(&page, &request("/next", None)).is_ok());
}
