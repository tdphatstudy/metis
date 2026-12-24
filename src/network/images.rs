use super::*;

impl Broker {
    pub(super) fn image_frame(
        &mut self,
        bytes: &[u8],
        columns: usize,
        rows: usize,
    ) -> Result<metis_engine::media::Frame> {
        let command = crate::protocol::Command::Image {
            request: metis_engine::media::ImageRequest::new(
                bytes,
                columns.clamp(1, 240) as u32,
                rows.clamp(1, 80) as u32,
            )?,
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
        use base64::Engine;
        let target = url::Url::parse(address)?;
        let cached = self
            .cache
            .get(&self.key)
            .context("No current document for image preview")?;
        let policy = crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp);
        if !policy.image(&target) {
            bail!("Image blocked by document policy");
        }
        let bytes = if target.scheme() == "data" {
            if address.len() > 131072 {
                bail!("Inline image exceeds byte limit");
            }
            let (header, data) = address.split_once(',').context("Invalid inline image")?;
            if !header.starts_with("data:image/") || !header.ends_with(";base64") {
                bail!("Unsupported inline image encoding");
            }
            base64::engine::general_purpose::STANDARD.decode(data)?
        } else {
            http_url(&target)?;
            let document = url::Url::parse(&cached.url)?;
            if private_network_blocked(&document, &target) {
                bail!("Image blocked: a public page cannot reach the local network");
            }
            let jar = Arc::new(self.cookies.fork(Some(&cached.url), false));
            let redirect_policy = policy.clone();
            let redirect_document = document.clone();
            let same_origin = document.origin() == target.origin();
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
                    || !redirect_policy.image(next)
                    || private_network_blocked(&redirect_document, next)
                {
                    bail!("Image redirect blocked");
                }
                Ok(())
            })
            .send();
            self.save_cookies(None);
            read_image(result?.response.error_for_status()?, None)?
        };
        self.remember_image(bytes, address.into(), columns, rows)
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
