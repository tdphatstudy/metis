use super::*;

/// MIME types are ASCII case-insensitive. Apply the same allowlist to
/// initial script requests, cached responses and runtime module imports.
/// These are the names the HTML standard reads as JavaScript; servers still
/// send the old ones, and every browser runs them.
pub(super) fn javascript_mime(mime: &str) -> bool {
    metis_engine::javascript_type(mime.trim())
}

pub(super) fn cors_grants_origin(headers: &reqwest::header::HeaderMap, origin: &str) -> bool {
    let mut values = headers
        .get_all(reqwest::header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .iter();
    let allowed = values.next().and_then(|value| value.to_str().ok());
    values.next().is_none() && allowed.is_some_and(|value| value == "*" || value == origin)
}
/// Whether the server lets a page of `document` use what it answered without being asked
/// (`Cross-Origin-Resource-Policy`). Servers that say nothing allow it, as on the web.
pub(super) fn resource_policy_allows(
    headers: &reqwest::header::HeaderMap,
    document: &url::Url,
    answer: &url::Url,
) -> bool {
    if document.origin() == answer.origin() {
        return true;
    }
    let said = |wanted: &str| {
        headers
            .get_all("cross-origin-resource-policy")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .any(|value| value.trim() == wanted)
    };
    let site = |url: &url::Url| {
        url.host_str()
            .map(crate::cookies::registrable)
            .map(str::to_owned)
    };
    // What arrives securely is not for a page that did not.
    let same_site = site(document) == site(answer)
        && !(document.scheme() == "http" && answer.scheme() == "https");
    !said("same-origin") && (!said("same-site") || same_site)
}
/// Credentialed requests need an exact origin and an explicit opt-in.
pub(super) fn cors_grants(
    headers: &reqwest::header::HeaderMap,
    origin: &str,
    credentialed: bool,
) -> bool {
    if !cors_grants_origin(headers, origin) {
        return false;
    }
    let single = |name| {
        let mut values = headers.get_all(name).iter();
        let value = values.next().and_then(|value| value.to_str().ok());
        values.next().is_none().then_some(value).flatten()
    };
    !credentialed
        || (single(reqwest::header::ACCESS_CONTROL_ALLOW_ORIGIN) == Some(origin)
            && single(reqwest::header::ACCESS_CONTROL_ALLOW_CREDENTIALS) == Some("true"))
}
/// Headers another origin must approve before they are sent to it.
pub(super) fn needs_preflight(name: &str, value: &str) -> bool {
    match name {
        "range" => false,
        "accept" => {
            value.len() > 128 || value.bytes().any(|byte| b"\"():<>?@[\\]{}".contains(&byte))
        }
        // What an HTML form could send without asking.
        "content-type" => {
            value.len() > 128
                || !matches!(
                    value
                        .split(';')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase()
                        .as_str(),
                    "application/x-www-form-urlencoded" | "multipart/form-data" | "text/plain"
                )
        }
        _ => true,
    }
}
pub(super) fn preflight_grants(
    headers: &reqwest::header::HeaderMap,
    origin: &str,
    credentialed: bool,
    requested: &[&str],
) -> bool {
    let allowed = headers
        .get_all(reqwest::header::ACCESS_CONTROL_ALLOW_HEADERS)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .collect::<Vec<_>>();
    cors_grants(headers, origin, credentialed)
        && requested.iter().all(|name| {
            allowed.iter().any(|entry| {
                entry.eq_ignore_ascii_case(name)
                    || (!credentialed && *entry == "*" && *name != "authorization")
            })
        })
}
pub(super) fn transport_failure(error: &anyhow::Error) -> Option<String> {
    let mut transport = false;
    let mut status = None;
    for cause in error.chain().take(16) {
        if let Some(error) = cause.downcast_ref::<reqwest::Error>() {
            transport = true;
            if error.is_timeout() {
                return Some("Request timed out".into());
            }
            status = status.or(error.status());
        }
        if let Some(error) = cause.downcast_ref::<std::io::Error>() {
            transport = true;
            if error.kind() == std::io::ErrorKind::TimedOut {
                return Some("Request timed out".into());
            }
        }
    }
    status
        .map(|status| format!("HTTP {}", status.as_u16()))
        .or_else(|| transport.then(|| "Request failed".into()))
}
/// A cancelled transfer may still be waiting on a blocking read. Stop at
/// the next chunk instead of buffering the rest of the old tab's response.
pub(super) struct Body<R> {
    pub(super) reader: R,
    pub(super) cancelled: Option<Arc<std::sync::atomic::AtomicBool>>,
}
pub(super) fn read_active(
    response: reqwest::blocking::Response,
    limit: usize,
    consumed: &mut usize,
    activity: Option<&Activity>,
    cancelled: Option<Arc<std::sync::atomic::AtomicBool>>,
) -> Result<String> {
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let encoding = resource_encoding(content_type);
    let bytes = read_active_bytes(
        Body {
            reader: response,
            cancelled,
        },
        limit,
        consumed,
        activity,
    )?;
    let (decoded, _, _) = encoding.decode(&bytes);
    *consumed = (*consumed).max(decoded.len().min(limit));
    if decoded.len() > limit {
        bail!("Decoded resource exceeds byte limit");
    }
    // A borrowed result means the bytes were already valid UTF-8: take them over
    // instead of copying, so a large script is not held twice while it is read.
    if matches!(decoded, std::borrow::Cow::Borrowed(_)) {
        drop(decoded);
        if let Ok(text) = String::from_utf8(bytes) {
            return Ok(text);
        }
        bail!("Resource decoding failed");
    }
    Ok(decoded.into_owned())
}
/// A document's text, and whether it was cut. One that is larger than `limit` is read on up to
/// what `more` allows, and what fits is kept: the start of a page is worth more than an error.
pub(super) fn read_document(
    content_type: &str,
    mut body: impl Read,
    limit: usize,
    more: impl FnOnce() -> usize,
) -> Result<(String, bool)> {
    let mut bytes = Vec::new();
    let mut limit = limit;
    body.by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        limit = limit.max(more());
        body.take((limit + 1).saturating_sub(bytes.len()) as u64)
            .read_to_end(&mut bytes)?;
    }
    let mut cut = bytes.len() > limit;
    bytes.truncate(limit);
    let (decoded, _, _) = resource_encoding(content_type).decode(&bytes);
    let mut text = match decoded {
        std::borrow::Cow::Owned(text) => text,
        // Valid UTF-8 as it is: take it over instead of holding it twice.
        std::borrow::Cow::Borrowed(_) => {
            String::from_utf8(bytes).context("Resource decoding failed")?
        }
    };
    if text.len() > limit {
        cut = true;
        text.truncate(text.floor_char_boundary(limit));
    }
    // The cut can go through a character.
    if cut && text.ends_with('\u{fffd}') {
        text.pop();
    }
    Ok((text, cut))
}
pub(super) fn resource_encoding(content_type: &str) -> &'static encoding_rs::Encoding {
    content_type
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            name.eq_ignore_ascii_case("charset")
                .then(|| {
                    encoding_rs::Encoding::for_label(
                        value.trim().trim_matches(['\'', '"']).as_bytes(),
                    )
                })
                .flatten()
        })
        .unwrap_or(encoding_rs::UTF_8)
}
/// Marks that a transfer is making progress; a transfer that stays silent for
/// `STALL` is abandoned even though its own request ceiling is much longer.
#[derive(Clone)]
pub(super) struct Activity {
    pub(super) base: std::time::Instant,
    pub(super) last: Arc<std::sync::atomic::AtomicU64>,
}
impl Activity {
    pub(super) fn new() -> Self {
        Self {
            base: std::time::Instant::now(),
            last: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }
    pub(super) fn touch(&self) {
        self.last.store(
            self.base.elapsed().as_millis() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    pub(super) fn idle(&self) -> std::time::Duration {
        self.base
            .elapsed()
            .saturating_sub(std::time::Duration::from_millis(
                self.last.load(std::sync::atomic::Ordering::Relaxed),
            ))
    }
}
pub(super) const STALL: std::time::Duration = std::time::Duration::from_secs(10);
/// Runs a blocking transfer step on its own thread and gives up when it goes
/// silent. The blocking HTTP client has no per-read timeout, so the abandoned
/// thread ends at the request's own ceiling instead of holding the document.
pub(super) fn guarded<T: Send + 'static>(
    stall: std::time::Duration,
    job: impl FnOnce(&Activity) -> T + Send + 'static,
) -> Result<T> {
    let activity = Activity::new();
    let shared = activity.clone();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(job(&shared));
    });
    loop {
        match receiver.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(value) => return Ok(value),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if activity.idle() > stall {
                    bail!("Request timed out");
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("Request failed"),
        }
    }
}
pub(super) fn read_active_bytes(
    response: impl Read,
    limit: usize,
    consumed: &mut usize,
    activity: Option<&Activity>,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut taken = response.take((limit + 1) as u64);
    let result = match activity {
        None => taken.read_to_end(&mut bytes).map(|_| ()),
        Some(activity) => (|| {
            let mut chunk = [0u8; 65536];
            loop {
                let n = taken.read(&mut chunk)?;
                if n == 0 {
                    return Ok(());
                }
                bytes.extend_from_slice(&chunk[..n]);
                activity.touch();
            }
        })(),
    };
    // Failed and truncated reads still spend the document's byte budget.
    *consumed = bytes.len().min(limit);
    result?;
    if bytes.len() > limit {
        bail!("Resource exceeds byte limit");
    }
    Ok(bytes)
}
pub(super) fn read_image(
    response: reqwest::blocking::Response,
    cancelled: Option<Arc<std::sync::atomic::AtomicBool>>,
) -> Result<Vec<u8>> {
    let limit = metis_engine::media::MAX_ENCODED;
    if response.content_length().is_some_and(|n| n > limit as u64) {
        bail!("Image exceeds 4 MiB encoded limit");
    }
    let mut bytes = Vec::new();
    Body {
        reader: response,
        cancelled,
    }
    .take((limit + 1) as u64)
    .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        bail!("Image exceeds 4 MiB encoded limit");
    }
    Ok(bytes)
}
pub(super) fn read_video(
    response: reqwest::blocking::Response,
    cancelled: Option<Arc<std::sync::atomic::AtomicBool>>,
) -> Result<Vec<u8>> {
    if response
        .content_length()
        .is_some_and(|n| n > crate::video::MAX_ENCODED as u64)
    {
        bail!("Video exceeds 16 MiB preview limit");
    }
    let mut bytes = Vec::with_capacity(crate::video::MAX_ENCODED + 1);
    Body {
        reader: response,
        cancelled,
    }
    .take((crate::video::MAX_ENCODED + 1) as u64)
    .read_to_end(&mut bytes)?;
    if bytes.len() > crate::video::MAX_ENCODED {
        bail!("Video exceeds 16 MiB preview limit");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::{javascript_mime, read_document};
    use std::io::Read;

    #[test]
    fn scripts_run_under_every_name_the_standard_gives_javascript() {
        for mime in [
            "text/javascript",
            "Application/X-JavaScript",
            " text/x-javascript ",
            "text/javascript1.5",
        ] {
            assert!(javascript_mime(mime), "{mime}");
        }
        for mime in [
            "",
            "text/html",
            "text/plain",
            "application/json",
            "application/octet-stream",
            "text/javascript2.0",
            "text/javascript; charset=utf-8",
        ] {
            assert!(!javascript_mime(mime), "{mime}");
        }
    }

    #[test]
    fn a_document_over_the_limit_keeps_its_start() {
        let read = |kind: &str, bytes: &[u8], limit, more| {
            read_document(kind, bytes, limit, || more).unwrap()
        };
        let utf8 = "text/html; charset=utf-8";
        assert_eq!(read(utf8, b"abcd", 4, 9), ("abcd".into(), false));
        assert_eq!(read(utf8, b"abcde", 4, 4), ("abcd".into(), true));
        // The larger budget is asked for once, and read on from where the first one ended.
        assert_eq!(read(utf8, b"abcdefgh", 4, 8), ("abcdefgh".into(), false));
        assert_eq!(read(utf8, b"abcdefghi", 4, 8), ("abcdefgh".into(), true));
        // A budget that shrank meanwhile does not take back what was read.
        assert_eq!(read(utf8, b"abcde", 4, 1), ("abcd".into(), true));
        // The cut goes through a character.
        assert_eq!(read(utf8, "Việt".as_bytes(), 4, 4), ("Vi".into(), true));
        // Text that grows when it is decoded is held to the same limit.
        let latin = "text/html; charset=iso-8859-1";
        assert_eq!(read(latin, &[0xe9; 4], 4, 4), ("éé".into(), true));
        assert_eq!(read(latin, &[0xe9; 4], 5, 5), ("éé".into(), true));
    }

    #[test]
    fn a_document_that_breaks_off_is_still_an_error() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::ConnectionReset.into())
            }
        }
        let body = b"start".chain(Broken);
        assert!(read_document("text/html", body, 100, || 100).is_err());
    }
}
