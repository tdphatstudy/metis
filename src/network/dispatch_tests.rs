use super::{bound_completed_downloads, dispatch_order};

#[test]
fn cancelled_document_body_stops_before_the_next_read() {
    use std::{
        io::Read,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    let mut body = super::Body {
        reader: &b"old page"[..],
        cancelled: Some(cancelled.clone()),
    };
    let mut first = [0; 3];
    body.read_exact(&mut first).unwrap();
    cancelled.store(true, Ordering::Release);
    assert_eq!(
        body.read(&mut first).unwrap_err().kind(),
        std::io::ErrorKind::ConnectionAborted
    );
    assert_eq!(body.reader, b" page");
}
#[test]
fn late_high_priority_download_evicts_lower_priority_bodies_and_preserves_charges() {
    let mut outputs = vec![
        None,
        Some((Ok("css".into()), 3)),
        Some((Ok("12345".into()), 5)),
    ];
    bound_completed_downloads(&mut outputs, 8);
    assert!(outputs[2].as_ref().unwrap().0.is_ok());
    outputs[0] = Some((Ok("script".into()), 6));
    bound_completed_downloads(&mut outputs, 8);
    assert!(outputs[0].as_ref().unwrap().0.is_ok());
    assert!(outputs[1].as_ref().unwrap().0.is_err());
    assert_eq!(outputs[1].as_ref().unwrap().1, 3);
    assert!(outputs[2].as_ref().unwrap().0.is_err());
    outputs[0] = Some((Err(anyhow::anyhow!("Resource integrity mismatch")), 6));
    bound_completed_downloads(&mut outputs, 8);
    assert_eq!(
        outputs[0]
            .as_ref()
            .unwrap()
            .0
            .as_ref()
            .unwrap_err()
            .to_string(),
        "Resource integrity mismatch"
    );
}

#[test]
fn stylesheets_start_downloading_before_scripts_in_document_order() {
    assert_eq!(
        dispatch_order(&[true, true, false, true, false]),
        vec![2, 4, 0, 1, 3]
    );
    assert!(dispatch_order(&[]).is_empty());
    assert_eq!(dispatch_order(&[true, true]), vec![0, 1]);
}
