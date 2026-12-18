use super::*;

impl Broker {
    pub(super) fn navigation_target(
        cached: &Cached,
        request: &crate::protocol::NavigationRequest,
    ) -> Result<url::Url> {
        request.validate()?;
        let policy = crate::csp::Policy::new(&cached.url, &cached.request.csp);
        if !cached.request.javascript || !policy.script_navigation() {
            bail!("Script navigation blocked by document policy");
        }
        let document = url::Url::parse(&cached.url)?;
        let base = request
            .base
            .as_ref()
            .and_then(|value| document.join(value).ok())
            .filter(|url| http_url(url).is_ok() && policy.base(url))
            .unwrap_or_else(|| document.clone());
        let target = if request.kind == crate::protocol::NavigationKind::Reload {
            document
        } else {
            base.join(&request.target)?
        };
        http_url(&target)?;
        crate::protocol::LocationParts::new(target.as_str())?;
        Ok(target)
    }
    pub(super) fn same_document(a: &str, b: &str) -> bool {
        let (Ok(mut a), Ok(mut b)) = (url::Url::parse(a), url::Url::parse(b)) else {
            return false;
        };
        a.set_fragment(None);
        b.set_fragment(None);
        a == b
    }
    pub(super) fn follow_navigation(
        &mut self,
        mut reply: crate::protocol::Reply,
        width: usize,
        height: usize,
    ) -> Result<crate::protocol::Reply> {
        while let Some(navigation) = reply.navigation.take() {
            // Script requests suppress a link's default action even if admission fails.
            reply.prevented = true;
            let result = (|| -> Result<()> {
                let cached = self
                    .cache
                    .get(&self.key)
                    .context("Missing navigation document")?
                    .clone();
                let target = Self::navigation_target(&cached, &navigation)?;
                let chain = self
                    .chains
                    .entry(self.key.0)
                    .or_insert((0, std::time::Instant::now()));
                if chain.0 >= 9 || chain.1.elapsed() > std::time::Duration::from_secs(20) {
                    bail!("Automatic navigation limit exceeded");
                }
                chain.0 += 1;
                let same_document = navigation.kind != crate::protocol::NavigationKind::Reload
                    && Self::same_document(&cached.url, target.as_str());
                let next = if same_document {
                    let mut next =
                        self.worker_command(crate::protocol::Command::CommitLocation {
                            parts: Box::new(crate::protocol::LocationParts::new(target.as_str())?),
                            width,
                        })?;
                    let current = self
                        .cache
                        .get_mut(&self.key)
                        .context("Missing navigation document")?;
                    current.url = target.to_string();
                    current.request.base_url = target.to_string();
                    if let Some(page) = &mut next.page {
                        page.url = target.to_string();
                    }
                    next
                } else {
                    let document = self
                        .prepare_transfer(target.as_str(), Some(&cached.url), None, true, true)?
                        .run(None)?;
                    // A script reload keeps the view; a new address starts with the full page.
                    self.reader_next = navigation.kind == crate::protocol::NavigationKind::Reload
                        && cached.request.reader;
                    let outcome =
                        self.render_document(document, width, height, cached.request.javascript)?;
                    match outcome {
                        Outcome::Page(page) => crate::protocol::Reply {
                            id: 0,
                            page: Some(*page),
                            frame: None,
                            prevented: true,
                            error: None,
                            navigation: self.navigation.take(),
                            script_http: Vec::new(),
                            import_targets: Vec::new(),
                            commits: Vec::new(),
                        },
                        Outcome::Download(response) => {
                            if !crate::csp::Policy::new(&cached.url, &cached.request.csp).download()
                            {
                                bail!("Download blocked by sandbox policy");
                            }
                            self.download = Some(response);
                            return Ok(());
                        }
                        _ => bail!("Script navigation to media preview unsupported"),
                    }
                };
                self.commits.push(crate::protocol::NavigationCommit {
                    kind: navigation.kind,
                    url: next
                        .page
                        .as_ref()
                        .map(|page| page.url.clone())
                        .unwrap_or_else(|| target.to_string()),
                    same_document,
                });
                reply = next;
                Ok(())
            })();
            if let Err(error) = result {
                let warning = format!(
                    "Navigation blocked: {}",
                    if error.downcast_ref::<reqwest::Error>().is_some() {
                        "Request failed".into()
                    } else {
                        crate::clean(&error.to_string())
                    }
                );
                if let Some(cached) = self.cache.get_mut(&self.key) {
                    if !cached.warnings.contains(&warning) && cached.warnings.len() < 100 {
                        cached.warnings.push(warning.clone());
                    }
                }
                if let Some(page) = &mut reply.page {
                    page.warnings.push(warning);
                }
                break;
            }
            if self.download.is_some() {
                break;
            }
        }
        reply.prevented |= !self.commits.is_empty();
        reply.commits = self.take_commits();
        self.save_cookies(reply.page.as_mut());
        Ok(reply)
    }
    pub fn begin_load(
        &mut self,
        address: &str,
        width: usize,
        height: usize,
        initiator: Option<&str>,
        submission: Option<Submission>,
    ) -> Result<Load> {
        self.chains
            .insert(self.key.0, (0, std::time::Instant::now()));
        self.commits.clear();
        self.download = None;
        if submission.is_none() {
            if let Some(old_key) = self
                .cache
                .iter()
                .find(|((id, _), cached)| {
                    *id == self.key.0
                        && Self::same_document(&cached.url, address)
                        && cached.url != address
                })
                .map(|(k, _)| *k)
            {
                let parts = crate::protocol::LocationParts::new(address)?;
                if let Some(cached) = self.cache.remove(&old_key) {
                    self.cache.insert(self.key, cached);
                }
                if let Some((key, _)) = &mut self.active {
                    if *key == old_key {
                        *key = self.key;
                    }
                }
                let mut reply = self.worker_command(crate::protocol::Command::CommitLocation {
                    parts: Box::new(parts),
                    width,
                })?;
                if let Some(current) = self.cache.get_mut(&self.key) {
                    current.url = address.into();
                    current.request.base_url = address.into();
                }
                if let Some(page) = &mut reply.page {
                    page.url = address.into();
                }
                let reply = self.follow_navigation(reply, width, height)?;
                self.commits = reply.commits;
                return Ok(Load::Fragment(Box::new(
                    reply.page.context("Missing fragment page")?,
                )));
            }
        }
        let downloads_allowed = initiator.is_none()
            || self
                .cache
                .iter()
                .filter(|((id, _), _)| *id == self.key.0)
                .all(|(_, cached)| {
                    crate::csp::Policy::new(&cached.request.base_url, &cached.request.csp)
                        .download()
                });
        Ok(Load::Fetch(Box::new(self.prepare_transfer(
            address,
            initiator,
            submission,
            false,
            downloads_allowed,
        )?)))
    }
    pub fn finish_load(
        &mut self,
        document: Result<Document>,
        width: usize,
        height: usize,
        javascript: bool,
    ) -> Result<Outcome> {
        self.commits.clear();
        self.download = None;
        let result =
            document.and_then(|document| self.render_document(document, width, height, javascript));
        if matches!(&result, Ok(Outcome::Download(_))) {
            // A download does not replace the current document or its VM.
            if let Some(old_key) = self.images.keys().copied().find(|key| key.0 == self.key.0) {
                if let Some(image) = self.images.remove(&old_key) {
                    self.images.insert(self.key, image);
                }
            }
            let old_key = self.cache.keys().copied().find(|key| key.0 == self.key.0);
            if let Some(old_key) = old_key {
                if let Some(cached) = self.cache.remove(&old_key) {
                    self.cache.insert(self.key, cached);
                }
                if let Some((key, _)) = &mut self.active {
                    if *key == old_key {
                        *key = self.key;
                    }
                }
            }
        }
        match result {
            Ok(Outcome::Page(page)) => {
                let reply = crate::protocol::Reply {
                    id: 0,
                    page: Some(*page),
                    frame: None,
                    prevented: false,
                    error: None,
                    navigation: self.navigation.take(),
                    script_http: Vec::new(),
                    import_targets: Vec::new(),
                    commits: Vec::new(),
                };
                let reply = self.follow_navigation(reply, width, height)?;
                self.commits = reply.commits;
                Ok(Outcome::Page(Box::new(
                    reply.page.context("Missing navigation page")?,
                )))
            }
            other => {
                self.save_cookies(None);
                other
            }
        }
    }
}
