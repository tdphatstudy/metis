use super::*;

/// MIME types are ASCII case-insensitive. Apply the same allowlist to
/// initial script requests, cached responses and runtime module imports.
/// These are the names the HTML standard reads as JavaScript; servers still
/// send the old ones, and every browser runs them.
pub(super) fn javascript_mime(mime: &str) -> bool {
    [
        "text/javascript",
        "application/javascript",
        "application/x-javascript",
        "text/ecmascript",
        "application/ecmascript",
        "application/x-ecmascript",
        "text/javascript1.0",
        "text/javascript1.1",
        "text/javascript1.2",
        "text/javascript1.3",
        "text/javascript1.4",
        "text/javascript1.5",
        "text/jscript",
        "text/livescript",
        "text/x-javascript",
        "text/x-ecmascript",
    ]
    .iter()
    .any(|known| mime.trim().eq_ignore_ascii_case(known))
}

pub(super) fn cors_grants_origin(headers: &reqwest::header::HeaderMap, origin: &str) -> bool {
    let mut values = headers
        .get_all(reqwest::header::ACCESS_CONTROL_ALLOW_ORIGIN)
        .iter();
    let allowed = values.next().and_then(|value| value.to_str().ok());
    values.next().is_none() && allowed.is_some_and(|value| value == "*" || value == origin)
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
    use super::javascript_mime;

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
}
