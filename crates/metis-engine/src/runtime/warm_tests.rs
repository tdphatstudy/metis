use super::*;

const PAGE: &str = "<p id='result'>pending</p><script>\
    document.getElementById('result').textContent = 'ran ' + location.pathname + ' ' + typeof Intl.NumberFormat + ' ' + document.body.innerHTML.length;\
    </script>";

fn text(session: &Session) -> String {
    crate::engine::render(&session.snapshot().unwrap(), 80)
        .unwrap()
        .text()
}
fn hits() -> usize {
    WARM_HITS.with(Cell::get)
}
fn cold(limits: &crate::limits::Limits) -> String {
    let session = Session::new_policy(
        PAGE.as_bytes(),
        &Default::default(),
        "https://a.invalid/x",
        &[],
        limits,
    )
    .unwrap();
    text(&session)
}

#[test]
fn a_prepared_runtime_serves_the_next_document_like_a_cold_start() {
    let limits = crate::limits::Limits::default();
    let expected = cold(&limits);
    assert!(expected.contains("ran /x function"), "{expected}");
    let before = hits();
    prepare(&limits).unwrap();
    let warm = Session::new_policy(
        PAGE.as_bytes(),
        &Default::default(),
        "https://a.invalid/x",
        &[],
        &limits,
    )
    .unwrap();
    assert_eq!(hits(), before + 1, "the prepared runtime was used");
    assert_eq!(text(&warm), expected);
    assert!(warm.warnings.is_empty(), "{:?}", warm.warnings);
}

#[test]
fn a_prepared_runtime_is_used_once_and_never_leaks_into_another_document() {
    let limits = crate::limits::Limits::default();
    prepare(&limits).unwrap();
    let before = hits();
    let first = Session::new_policy(
        b"<p id='result'>a</p><script>globalThis.secret = 'first'; document.getElementById('result').textContent = 'first';</script>",
        &Default::default(),
        "https://a.invalid/",
        &[],
        &limits,
    )
    .unwrap();
    assert_eq!(hits(), before + 1);
    let second = Session::new_policy(
        b"<p id='result'>b</p><script>document.getElementById('result').textContent = typeof globalThis.secret;</script>",
        &Default::default(),
        "https://b.invalid/",
        &[],
        &limits,
    )
    .unwrap();
    assert_eq!(
        hits(),
        before + 1,
        "a runtime is never reused for a second document"
    );
    assert!(text(&first).contains("first"));
    assert!(text(&second).contains("undefined"), "{}", text(&second));
}

#[test]
fn a_runtime_prepared_under_other_limits_is_discarded() {
    let prepared = crate::limits::Limits::default();
    let mut other = prepared.clone();
    other.javascript_timeout_ms += 1;
    prepare(&prepared).unwrap();
    let before = hits();
    let session = Session::new_policy(
        PAGE.as_bytes(),
        &Default::default(),
        "https://a.invalid/x",
        &[],
        &other,
    )
    .unwrap();
    assert_eq!(hits(), before, "different limits must not reuse it");
    assert!(text(&session).contains("ran /x"));
    // The mismatched runtime was dropped, not kept for a later document.
    let again = Session::new_policy(
        PAGE.as_bytes(),
        &Default::default(),
        "https://a.invalid/x",
        &[],
        &prepared,
    )
    .unwrap();
    assert_eq!(hits(), before);
    assert!(text(&again).contains("ran /x"));
}

#[test]
fn invalid_limits_prepare_nothing() {
    let bad = crate::limits::Limits {
        javascript_memory_mb: 0,
        ..Default::default()
    };
    assert!(prepare(&bad).is_err());
    let before = hits();
    let limits = crate::limits::Limits::default();
    let session = Session::new_policy(
        PAGE.as_bytes(),
        &Default::default(),
        "https://a.invalid/x",
        &[],
        &limits,
    )
    .unwrap();
    assert_eq!(hits(), before);
    assert!(text(&session).contains("ran /x"));
}

#[test]
fn a_discarded_runtime_is_not_used() {
    let limits = crate::limits::Limits::default();
    prepare(&limits).unwrap();
    discard_prepared();
    let before = hits();
    let session = Session::new_policy(
        PAGE.as_bytes(),
        &Default::default(),
        "https://a.invalid/x",
        &[],
        &limits,
    )
    .unwrap();
    assert_eq!(hits(), before);
    assert!(text(&session).contains("ran /x"));
}
