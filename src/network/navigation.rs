use super::*;
use crate::protocol::NavigationKind;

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
        if request.kind.history() {
            let target = url::Url::parse(&request.target)?;
            http_url(&target)?;
            if target.origin() != document.origin() {
                bail!("History must remain on the current origin");
            }
            return Ok(target);
        }
        let base = request_base(
            &document,
            &policy,
            request.document_url.as_deref(),
            request.base.as_deref(),
        )?;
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
        let mut history_steps = 0;
        let mut prevented = reply.prevented;
        while let Some(navigation) = reply.navigation.take() {
            // A Location request supersedes the clicked link. Changing History
            // alone leaves the default action to the event's preventDefault().
            prevented |= !navigation.kind.history();
            let result = (|| -> Result<()> {
                let cached = self
                    .cache
                    .get(&self.key)
                    .context("Missing navigation document")?;
                if navigation.kind == NavigationKind::Reload
                    && cached.method == reqwest::Method::POST
                {
                    bail!("A form result cannot be reloaded");
                }
                let target = Self::navigation_target(cached, &navigation)?;
                if navigation.kind.history() {
                    history_steps += 1;
                    if history_steps > 32 {
                        bail!("History change limit exceeded");
                    }
                } else {
                    let chain = self
                        .chains
                        .entry(self.key.0)
                        .or_insert((0, std::time::Instant::now()));
                    if chain.0 >= 9 || chain.1.elapsed() > std::time::Duration::from_secs(20) {
                        bail!("Automatic navigation limit exceeded");
                    }
                    chain.0 += 1;
                }
                let same_document = navigation.kind.history()
                    || (navigation.kind != NavigationKind::Reload
                        && navigation.form.is_none()
                        && Self::same_document(&cached.url, target.as_str()));
                let next = if same_document {
                    self.commit_in_document(target.as_str(), navigation.kind, width)?
                } else {
                    let downloads_allowed =
                        crate::csp::Policy::new(&cached.url, &cached.request.csp).download();
                    let document = self
                        .prepare_transfer(
                            target.as_str(),
                            Some(&cached.url),
                            navigation.form.as_ref().map(|form| Submission {
                                upload_field: None,
                                file: None,
                                source: cached.url.clone(),
                                method: form.method.clone(),
                                fields: form.fields.clone(),
                            }),
                            true,
                            downloads_allowed,
                        )?
                        .run(None)?;
                    // A script reload keeps the view; a new address starts with the full page.
                    self.reader_next = navigation.kind == crate::protocol::NavigationKind::Reload
                        && cached.request.reader;
                    let outcome = self.render_document(
                        document,
                        width,
                        height,
                        cached.request.javascript,
                        None,
                    )?;
                    match outcome {
                        Outcome::Page(page) => crate::protocol::Reply {
                            id: 0,
                            page: Some(*page),
                            frame: None,
                            prevented: true,
                            error: None,
                            navigation: self.navigation.take(),
                            script_http: Vec::new(),
                            sockets: Vec::new(),
                            import_targets: Vec::new(),
                            commits: Vec::new(),
                            storage: Default::default(),
                        },
                        Outcome::Download(response) => {
                            if !downloads_allowed {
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
        reply.prevented |= prevented;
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
        traversal: Option<i8>,
    ) -> Result<Load> {
        self.chains
            .insert(self.key.0, (0, std::time::Instant::now()));
        self.commits.clear();
        self.download = None;
        if submission.is_none() {
            let retained = self.cache.iter().find_map(|(key, cached)| {
                if key.0 != self.key.0 {
                    return None;
                }
                // A typed address or reload must never reuse a state entry just
                // because its URL happens to match. Traversal requires a live VM.
                if let Some(delta) = traversal {
                    if self
                        .active
                        .as_ref()
                        .is_some_and(|(active, _)| active == key)
                        && cached.history.matches(delta, address)
                    {
                        return Some((*key, NavigationKind::TraverseState { delta }));
                    }
                }
                (cached.url != address && Self::same_document(&cached.url, address))
                    .then_some((*key, NavigationKind::Assign))
            });
            if let Some((old_key, kind)) = retained {
                if let Some(cached) = self.cache.remove(&old_key) {
                    self.cache.insert(self.key, cached);
                }
                if let Some((key, _)) = &mut self.active {
                    if *key == old_key {
                        *key = self.key;
                    }
                }
                let reply = self.commit_in_document(address, kind, width)?;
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
        self.finish_load_early(document, width, height, javascript, None)
    }

    /// `finish_load` that can hand over the page before its scripts have run.
    pub fn finish_load_early(
        &mut self,
        document: Result<Document>,
        width: usize,
        height: usize,
        javascript: bool,
        early: Option<Early<'_>>,
    ) -> Result<Outcome> {
        self.commits.clear();
        self.download = None;
        let result = document
            .and_then(|document| self.render_document(document, width, height, javascript, early));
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
                // The tab provisionally recorded the requested address. Commit
                // the final HTTP URL before an inline push can move its cursor.
                // Otherwise Back would replay a redirect and restart the app.
                if self.navigation.is_some() {
                    self.commits.push(crate::protocol::NavigationCommit {
                        kind: NavigationKind::Replace,
                        url: page.url.clone(),
                        same_document: false,
                    });
                }
                let reply = crate::protocol::Reply {
                    id: 0,
                    page: Some(*page),
                    frame: None,
                    prevented: false,
                    error: None,
                    navigation: self.navigation.take(),
                    script_http: Vec::new(),
                    sockets: Vec::new(),
                    import_targets: Vec::new(),
                    commits: Vec::new(),
                    storage: Default::default(),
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
