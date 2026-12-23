//! The addresses of the open tabs, kept in the profile so that a quit, a crash or a killed
//! terminal does not lose them. Nothing is reopened until the reader asks with F9.
use super::*;

/// Tab addresses in order, and which of them was in front.
#[derive(Clone, Debug, Default, PartialEq)]
struct Tabs {
    urls: Vec<String>,
    active: usize,
}

pub(super) struct Session {
    /// What the last session left, until it is restored.
    previous: Tabs,
    /// What this session stored last. A start without any page stores nothing, so opening
    /// Metis and leaving again keeps the earlier tabs.
    saved: Tabs,
}

impl Session {
    pub(super) fn open(db: &Connection) -> Result<Self> {
        db.execute_batch("CREATE TABLE IF NOT EXISTS session_tabs(position INTEGER PRIMARY KEY,url TEXT NOT NULL,active INTEGER NOT NULL)")?;
        let mut statement =
            db.prepare("SELECT url,active FROM session_tabs ORDER BY position LIMIT 64")?;
        let mut previous = Tabs::default();
        for row in
            statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))?
        {
            let (url, active) = row?;
            if let Ok(url) = crate::normalize_address(&url) {
                if active {
                    previous.active = previous.urls.len();
                }
                previous.urls.push(url);
            }
        }
        Ok(Self {
            previous,
            saved: Tabs::default(),
        })
    }
    /// The status line of a new session, empty when there is nothing to restore.
    pub(super) fn offer(&self) -> String {
        match self.previous.urls.len() {
            0 => String::new(),
            1 => "F9 restores the tab of the last session".into(),
            count => format!("F9 restores the {count} tabs of the last session"),
        }
    }
    pub(super) fn forget(&mut self, db: &Connection) -> Result<()> {
        self.store(db, Tabs::default())
    }
    fn store(&mut self, db: &Connection, tabs: Tabs) -> Result<()> {
        // Recorded first: a write that fails is reported once, not on every frame.
        self.saved = tabs;
        let transaction = db.unchecked_transaction()?;
        transaction.execute("DELETE FROM session_tabs", [])?;
        for (position, url) in self.saved.urls.iter().enumerate() {
            transaction.execute(
                "INSERT INTO session_tabs VALUES(?1,?2,?3)",
                params![position as i64, url, position == self.saved.active],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

/// The open tabs. A tab showing Home or Bookmarks counts as the page underneath it.
fn open_tabs(tabs: &[Tab], active: usize) -> Tabs {
    let mut open = Tabs::default();
    for (index, tab) in tabs.iter().enumerate() {
        let url = if tab.url.is_empty() {
            tab.history.get(tab.position)
        } else {
            Some(&tab.url)
        };
        if let Some(url) = url {
            if index == active {
                open.active = open.urls.len();
            }
            open.urls.push(url.clone());
        }
    }
    open
}

impl App<'_> {
    pub(super) fn save_session(&mut self) {
        let open = open_tabs(&self.tabs, self.active);
        if open != self.session.saved {
            if let Err(error) = self.session.store(self.db, open) {
                self.status = format!("Open tabs were not saved: {error:#}");
            }
        }
    }

    /// Bring back the last session beside the tabs that are already open. Only the tab in
    /// front loads now; the others load when they are first shown.
    pub(super) fn restore_session(&mut self) {
        let mut previous = std::mem::take(&mut self.session.previous);
        if previous.urls.is_empty() {
            self.status = "No earlier tabs to restore".into();
            return;
        }
        let current = &self.tabs[self.active];
        let blank = current.url.is_empty()
            && current.history.is_empty()
            && current.loading.is_none()
            && self.pending.is_none();
        let room = self.effective_limits.max_tabs - self.tabs.len() + usize::from(blank);
        if room == 0 {
            self.session.previous = previous;
            self.status = "Close a tab first, then press F9 again".into();
            return;
        }
        let total = previous.urls.len();
        let rest = previous.urls.split_off(room.min(total));
        let front = previous.active.min(previous.urls.len() - 1);
        let mut target = self.active;
        for (index, url) in previous.urls.iter().enumerate() {
            let mut tab = Tab {
                history: vec![url.clone()],
                url: url.clone(),
                page: message("This tab has not been loaded yet. Press r to load it."),
                asleep: true,
                ..Tab::default()
            };
            let place = if index == 0 && blank {
                tab.id = self.tabs[self.active].id;
                tab.generation = self.tabs[self.active].generation;
                self.tabs[self.active] = tab;
                self.active
            } else {
                tab.id = self.next_id;
                self.next_id += 1;
                self.tabs.push(tab);
                self.tabs.len() - 1
            };
            if index == front {
                target = place;
            }
        }
        self.status = if rest.is_empty() {
            format!("Restored tabs: {total}")
        } else {
            format!("Restored {room} of {total} tabs. Close some, then F9 restores the rest")
        };
        self.session.previous.urls = rest;
        if target == self.active
            || activate_tab(&self.tx, &self.tabs[target], None, &mut self.status)
        {
            self.active = target;
        }
        self.mode = Mode::Browse;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(url: &str) -> Tab {
        Tab {
            url: url.into(),
            history: vec![url.into()],
            ..Tab::default()
        }
    }

    #[test]
    fn a_blank_start_keeps_the_earlier_tabs_and_closing_every_page_clears_them() {
        let db = Connection::open_in_memory().unwrap();
        let mut first = Session::open(&db).unwrap();
        assert_eq!(first.offer(), "");
        let blank = open_tabs(&[Tab::default()], 0);
        assert_eq!(blank, first.saved, "a blank start has nothing to store");
        let mut built_in = tab("https://b.invalid/");
        built_in.url.clear();
        let tabs = [tab("https://a.invalid/"), Tab::default(), built_in];
        first.store(&db, open_tabs(&tabs, 2)).unwrap();
        let mut second = Session::open(&db).unwrap();
        assert_eq!(
            second.previous,
            Tabs {
                urls: vec!["https://a.invalid/".into(), "https://b.invalid/".into()],
                active: 1
            }
        );
        assert!(second.offer().contains("2 tabs"));
        second.forget(&db).unwrap();
        assert_eq!(Session::open(&db).unwrap().offer(), "");
    }

    #[test]
    fn stored_addresses_that_are_not_web_pages_are_ignored() {
        let db = Connection::open_in_memory().unwrap();
        Session::open(&db).unwrap();
        db.execute_batch("INSERT INTO session_tabs VALUES(0,'file:///etc/passwd',0),(1,'https://a.invalid/',1),(2,'javascript:x',0)").unwrap();
        let previous = Session::open(&db).unwrap().previous;
        assert_eq!(previous.urls, ["https://a.invalid/"]);
        assert_eq!(previous.active, 0);
    }
}
