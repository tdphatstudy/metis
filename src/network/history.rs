//! Mirror only the addresses of entries in the active document. Its state
//! objects stay inside the sandbox and disappear when the realm is dropped.
use super::*;
use crate::protocol::NavigationKind;

const MAX_ENTRIES: usize = 32;

#[derive(Clone, Default)]
pub(super) struct DocumentHistory {
    entries: Vec<Arc<str>>,
    position: usize,
}

impl DocumentHistory {
    pub(super) fn matches(&self, delta: i8, target: &str) -> bool {
        delta != 0
            && self
                .position
                .checked_add_signed(isize::from(delta))
                .and_then(|index| self.entries.get(index))
                .is_some_and(|url| url.as_ref() == target)
    }

    pub(super) fn updated(
        &self,
        current: &str,
        kind: NavigationKind,
        target: &str,
    ) -> Result<Self> {
        let mut next = self.clone();
        if next.entries.is_empty() {
            next.entries.push(Arc::from(current));
        }
        if next.entries[next.position].as_ref() != current {
            bail!("History no longer matches the active document");
        }
        match kind {
            NavigationKind::TraverseState { delta } => {
                if !self.matches(delta, target) {
                    bail!("Unknown history destination");
                }
                next.position = next
                    .position
                    .checked_add_signed(isize::from(delta))
                    .context("Invalid history position")?;
            }
            NavigationKind::ReplaceState | NavigationKind::Replace => {
                next.entries[next.position] = Arc::from(target);
            }
            NavigationKind::Assign if current == target => {}
            NavigationKind::PushState | NavigationKind::Assign => {
                next.entries.truncate(next.position + 1);
                if next.entries.len() == MAX_ENTRIES {
                    if kind == NavigationKind::PushState {
                        bail!("History storage limit exceeded");
                    }
                    // A fragment link remains usable at the state storage cap.
                    next.entries.remove(0);
                }
                next.entries.push(Arc::from(target));
                next.position = next.entries.len() - 1;
            }
            NavigationKind::Reload => bail!("Cannot reload within a document"),
        }
        Ok(next)
    }
}

impl Broker {
    pub(super) fn commit_in_document(
        &mut self,
        target: &str,
        kind: NavigationKind,
        width: usize,
    ) -> Result<crate::protocol::Reply> {
        let cached = self
            .cache
            .get(&self.key)
            .context("Missing navigation document")?;
        let parts = crate::protocol::LocationParts::new(target)?;
        if parts.href != target
            || url::Url::parse(&cached.url)?.origin() != url::Url::parse(target)?.origin()
            || (!kind.history() && !Self::same_document(&cached.url, target))
        {
            bail!("Invalid same-document destination");
        }
        let active = self
            .active
            .as_ref()
            .is_some_and(|(key, _)| *key == self.key);
        if !active && kind.history() {
            bail!("History needs a live document");
        }
        let history = if active {
            cached.history.clone()
        } else {
            DocumentHistory::default()
        };
        let updated = history.updated(&cached.url, kind, target)?;
        let mut next = self.worker_command(crate::protocol::Command::CommitLocation {
            parts: Box::new(parts),
            kind,
            width,
        })?;
        let current = self
            .cache
            .get_mut(&self.key)
            .context("Missing navigation document")?;
        current.history = updated;
        current.url = target.to_owned();
        current.request.base_url = target.to_owned();
        if let Some(page) = &mut next.page {
            page.url = target.to_owned();
        }
        Ok(next)
    }
}
