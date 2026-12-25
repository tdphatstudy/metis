use super::*;

/// The bytes of a `data:` address that is not in base64.
fn unescape(data: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(data.len());
    let mut rest = data.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let digit = |at: usize| tail.get(at).and_then(|d| (*d as char).to_digit(16));
        if let (b'%', Some(high), Some(low)) = (first, digit(0), digit(1)) {
            bytes.push((high * 16 + low) as u8);
            rest = &tail[2..];
        } else {
            bytes.push(first);
            rest = tail;
        }
    }
    bytes
}

impl Broker {
    pub(super) fn image_frame(
        &mut self,
        bytes: &[u8],
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let (width, height) = crate::graphics::canvas(columns, rows);
        let command = crate::protocol::Command::Image {
            request: metis_engine::media::ImageRequest::new(bytes, width, height)?,
        };
        let reply = if self.cache.contains_key(&self.key) {
            self.command(command)?
        } else {
            self.suspend();
            crate::worker::Worker::spawn(&self.limits)?.request(command)?
        };
        reply.frame.context("Image decoder returned no frame")
    }
    pub(super) fn remember_image(
        &mut self,
        bytes: Vec<u8>,
        url: String,
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let frame = self.image_frame(&bytes, columns, rows)?;
        self.images.retain(|(id, _), _| *id != self.key.0);
        self.images.insert(self.key, (Arc::new(bytes), url));
        while self.images.len() > 5 {
            self.images.pop_first();
        }
        Ok(frame)
    }
    pub fn resize_image(
        &mut self,
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let (bytes, _) = self
            .images
            .get(&self.key)
            .context("Image is no longer cached")?
            .clone();
        self.image_frame(&bytes, columns, rows)
    }
    pub fn preview_image(
        &mut self,
        address: &str,
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let bytes = match self.image_source(address)? {
            pictures::Source::Bytes(bytes) => bytes,
            pictures::Source::Fetch(exchange) => {
                let result = exchange.send();
                self.save_cookies(None);
                read_image(result?.response.error_for_status()?, None)?
            }
        };
        self.remember_image(bytes, address.into(), columns, rows)
    }
    /// Everything the current document's policy and the browser's own rules say about a picture
    /// is decided here, before anything is asked for.
    fn image_source(&self, address: &str) -> Result<pictures::Source> {
        use base64::Engine;
        let target = url::Url::parse(address)?;
        let cached = self
            .cache
            .get(&self.key)
            .context("No current document for image preview")?;
        let policy = crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp);
        // An `<svg>` in the page is markup: `img-src` says nothing about it, and it loads nothing.
        // A page that writes such an address itself could as well have written the element.
        let drawing = address.starts_with(metis_engine::engine::DRAWING);
        if !drawing && !policy.image(&target) {
            bail!("Image blocked by document policy");
        }
        if target.scheme() == "data" {
            if address.len() > 131072 {
                bail!("Inline image exceeds byte limit");
            }
            let (header, data) = address.split_once(',').context("Invalid inline image")?;
            if !header.starts_with("data:image/") {
                bail!("Unsupported inline image encoding");
            }
            if !header.ends_with(";base64") {
                return Ok(pictures::Source::Bytes(unescape(data)));
            }
            return Ok(pictures::Source::Bytes(
                base64::engine::general_purpose::STANDARD.decode(data)?,
            ));
        }
        http_url(&target)?;
        let document = url::Url::parse(&cached.url)?;
        if private_network_blocked(&document, &target) {
            bail!("Image blocked: a public page cannot reach the local network");
        }
        let jar = Arc::new(self.cookies.fork(Some(&cached.url), false));
        let same_origin = document.origin() == target.origin();
        Ok(pictures::Source::Fetch(Box::new(
            Exchange::new(
                self.clients.for_document(&document, true),
                reqwest::Method::GET,
                target,
                std::time::Duration::from_secs(10),
            )
            .cookies(jar)
            .logins(self.logins_for(same_origin))
            .follow(move |next| {
                if http_url(next).is_err()
                    || !policy.image(next)
                    || private_network_blocked(&document, next)
                {
                    bail!("Image redirect blocked");
                }
                Ok(())
            }),
        )))
    }
    /// Check the pictures a page wants to show, and hand them over for loading elsewhere.
    pub fn picture_jobs(&self, wanted: Vec<pictures::Wanted>) -> Vec<pictures::Job> {
        wanted
            .into_iter()
            .take(pictures::MOST)
            .map(|wanted| pictures::Job {
                key: self.key,
                source: self.image_source(&wanted.address).ok(),
                wanted,
            })
            .collect()
    }
    pub fn prefer_pictures(&mut self, pictures: bool) {
        self.show_pictures = pictures;
    }
    /// A picture on another origin never causes that origin's login to be sent.
    fn logins_for(&self, same_origin: bool) -> Arc<auth::Credentials> {
        if same_origin {
            self.logins.clone()
        } else {
            Arc::default()
        }
    }
    pub fn preview_video(
        &mut self,
        address: &str,
        columns: usize,
        rows: usize,
    ) -> Result<Arc<crate::video::Clip>> {
        let target = url::Url::parse(address)?;
        http_url(&target)?;
        let cached = self
            .cache
            .get(&self.key)
            .context("No current document for video preview")?;
        let policy = crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp);
        if !policy.media(&target) {
            bail!("Video blocked by document policy");
        }
        let document = url::Url::parse(&cached.url)?;
        if private_network_blocked(&document, &target) {
            bail!("Video blocked: a public page cannot reach the local network");
        }
        let redirects = policy.clone();
        let redirect_document = document.clone();
        let same_origin = document.origin() == target.origin();
        let jar = Arc::new(self.cookies.fork(Some(&cached.url), false));
        let result = Exchange::new(
            self.clients.for_document(&document, true),
            reqwest::Method::GET,
            target,
            std::time::Duration::from_secs(10),
        )
        .cookies(jar)
        .logins(self.logins_for(same_origin))
        .follow(move |next| {
            if http_url(next).is_err()
                || !redirects.media(next)
                || private_network_blocked(&redirect_document, next)
            {
                bail!("Video redirect blocked");
            }
            Ok(())
        })
        .send();
        self.save_cookies(None);
        let response = result?.response.error_for_status()?;
        let mime = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("");
        if !mime.starts_with("video/")
            && !matches!(mime, "application/octet-stream" | "application/ogg" | "")
        {
            bail!("Resource is not a video");
        }
        let bytes = read_video(response, None)?;
        crate::video::decode(&bytes, columns, rows)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn inline_addresses_are_unescaped_without_failing_on_stray_signs() {
        assert_eq!(super::unescape("%3Csvg a%3d1%3e"), b"<svg a=1>");
        assert_eq!(super::unescape("50%, %4 %zz%"), b"50%, %4 %zz%");
    }
}
