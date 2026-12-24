use super::*;

pub(super) fn image_page(frame: &metis_engine::media::Frame, url: String) -> Page {
    Page {
        version: 1,
        title: format!(
            "Image · {} × {}",
            frame.original_width, frame.original_height
        ),
        lines: vec!["Image preview".into()],
        base_url: url.clone(),
        url,
        ..Default::default()
    }
}
pub(super) fn image_reply_none() -> crate::protocol::Reply {
    crate::protocol::Reply {
        id: 0,
        navigation: None,
        script_http: Vec::new(),
        sockets: Vec::new(),
        import_targets: Vec::new(),
        commits: Vec::new(),
        storage: Default::default(),
        page: None,
        frame: None,
        prevented: false,
        error: None,
    }
}
pub(super) fn image_reply(frame: metis_engine::media::Frame) -> crate::protocol::Reply {
    crate::protocol::Reply {
        id: 0,
        navigation: None,
        script_http: Vec::new(),
        sockets: Vec::new(),
        import_targets: Vec::new(),
        commits: Vec::new(),
        storage: Default::default(),
        page: None,
        frame: Some(frame),
        prevented: false,
        error: None,
    }
}
pub(super) fn request_media(
    tx: &mpsc::SyncSender<Request>,
    tab: &mut Tab,
    task: Task,
    url: String,
    width: usize,
    height: usize,
) -> bool {
    // A preview has no document in the broker to fetch media for.
    if tab.provisional {
        return false;
    }
    let mut request = Request::operation(tab, task, None);
    request.url = url;
    request.width = width;
    request.height = height;
    if tx.try_send(request).is_ok() {
        tab.outstanding += 1;
        tab.busy = true;
        true
    } else {
        false
    }
}
