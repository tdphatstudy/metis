//! A foreground link may be intercepted and committed with pushState before
//! the new view exists. If its JavaScript runs out of heap or is stopped at its
//! deadline during that transition, open the link once as an ordinary document in this history slot.
use super::*;
use crate::protocol::{NavigationCommit, NavigationKind, Reply};
use std::time::{Duration, Instant};
use url::Url;

pub(super) struct Route {
    target: Url,
    committed: String,
    document: u64,
    realm: u64,
    start: Instant,
}

impl Route {
    fn from_click(
        (href, source): (&str, &str),
        commits: &[NavigationCommit],
        cached: &Cached,
    ) -> Option<Self> {
        let [commit] = commits else { return None };
        if commit.kind != NavigationKind::PushState
            || !commit.same_document
            || commit.url != cached.url
        {
            return None;
        }
        let source = Url::parse(source).ok()?;
        let target = Url::parse(href).ok()?;
        let route = Url::parse(&commit.url).ok()?;
        http_url(&target).ok()?;
        // A script may remove trailing query fields from its displayed URL.
        // Never synthesize a new GET from that state. Only the original,
        // already selected link can be sent, with its full query intact.
        let matches = target == route
            || (route.query().is_some_and(|q| !q.is_empty())
                && target
                    .as_str()
                    .strip_prefix(route.as_str())
                    .is_some_and(|rest| rest.starts_with('&')));
        if !matches
            || source.origin() != target.origin()
            || target.fragment().is_some()
            || route.fragment().is_some()
            || source.path() == target.path()
        {
            return None;
        }
        Some(Self {
            target,
            committed: commit.url.clone(),
            document: cached.document,
            realm: cached.script_realm,
            start: Instant::now(),
        })
    }

    fn current(&self, cached: &Cached) -> bool {
        // Expanded sites may spend over 20 seconds running their initial route.
        // Time alone never authorizes a retry. A script failure is still required.
        let seconds = if cached.request.limits.mode == crate::limits::ResourceMode::Expanded {
            75
        } else {
            20
        };
        self.start.elapsed() < Duration::from_secs(seconds)
            && self.document == cached.document
            && self.realm == cached.script_realm
            && self.committed == cached.url
            && crate::csp::Policy::new(&cached.url, &cached.request.csp).script_navigation()
    }
}

impl Broker {
    pub(super) fn recover_route(
        &mut self,
        mut reply: Reply,
        link: Option<(&str, &str)>,
        width: usize,
        height: usize,
    ) -> Result<Reply> {
        if !reply.commits.is_empty() {
            self.recovery = link.filter(|_| reply.prevented).and_then(|selected| {
                Route::from_click(selected, &reply.commits, self.cache.get(&self.key)?)
            });
        }
        let Some(route) = self.recovery.take() else {
            return Ok(reply);
        };
        let Some(cached) = self.cache.get(&self.key).filter(|page| route.current(page)) else {
            return Ok(reply);
        };
        if cached.method != reqwest::Method::GET {
            return Ok(reply);
        }
        if !reply.page.as_ref().is_some_and(|page| page.script_failed) {
            self.recovery = Some(route);
            return Ok(reply);
        }
        // The page may have worked on its own view longer than automatic navigation is given.
        // This is the reader's own click, sent once, so it gets a new deadline but no new count.
        let steps = self.chains.get(&self.key.0).map_or(0, |chain| chain.0);
        self.chains.insert(self.key.0, (steps, Instant::now()));
        // Consume the activation before I/O. The ordinary navigation deadline,
        // cookie policy, CSP and worker limits still apply. No POST, media,
        // redirects or downloads can be initiated through this recovery.
        let transfer =
            self.prepare_transfer(route.target.as_str(), Some(&cached.url), None, true, false);
        let document = transfer.and_then(|request| request.without_redirects().run(None));
        let Ok(Document::Text(text)) = document else {
            return Ok(reply);
        };
        if !text.status.is_success() || !text.is_html || text.final_url != route.target {
            return Ok(reply);
        }
        let prior_posts = cached.script_posts.clone();
        let realm = cached.script_realm;
        let Outcome::Page(mut page) =
            self.render_document(Document::Text(text), width, height, true, None)?
        else {
            bail!("Expected a document during link recovery")
        };
        if let Some(current) = self.cache.get_mut(&self.key) {
            current.script_posts = prior_posts;
            current.script_realm = realm.saturating_add(1);
        }
        page.warnings.push(
            "Reopened the selected link after the previous page's scripts reached a limit".into(),
        );
        self.commits = reply.commits;
        self.commits.push(NavigationCommit {
            kind: NavigationKind::Reload,
            url: page.url.clone(),
            same_document: false,
        });
        reply.page = Some(*page);
        reply.navigation = self.navigation.take();
        reply.prevented = true;
        reply.commits = Vec::new();
        self.follow_navigation(reply, width, height)
    }
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
