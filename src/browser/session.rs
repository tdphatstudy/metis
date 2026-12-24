//! The addresses of the open tabs, kept in the profile so that a quit, a crash or a killed
//! terminal does not lose them. Nothing is reopened until the reader asks with F9.
use super::*;

/// Tab addresses in order, and which of them was in front.
#[derive(Clone, Debug, Default, PartialEq)]
struct Tabs {
    entries: Vec<(String, bool)>,
    active: usize,
}

pub(super) struct Session {
    /// What the last session left, until it is restored.
    previous: Tabs,
    /// What this session stored last. A start without any page stores nothing, so opening
    /// Metis and leaving again keeps the earlier tabs.
    saved: Tabs,
    /// The tabs of an earlier session, kept when a newer one replaced them.
    older: Tabs,
    /// The reader asked for the last session. Tabs that did not fit yet stay stored.
    asked: bool,
}

impl Session {
    pub(super) fn open(db: &Connection) -> Result<Self> {
        let transaction = db.unchecked_transaction()?;
        for table in ["session_tabs", "session_older"] {
            transaction.execute_batch(&format!(
                "CREATE TABLE IF NOT EXISTS {table}(position INTEGER PRIMARY KEY,url TEXT NOT NULL,active INTEGER NOT NULL,posted INTEGER NOT NULL DEFAULT 0)"
            ))?;
            let has_posted: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name='posted')",
                params![table],
                |row| row.get(0),
            )?;
            if !has_posted {
                transaction.execute_batch(&format!(
                    "ALTER TABLE {table} ADD COLUMN posted INTEGER NOT NULL DEFAULT 0"
                ))?;
            }
        }
        transaction.commit()?;
        Ok(Self {
            previous: read(db, "session_tabs")?,
            older: read(db, "session_older")?,
            saved: Tabs::default(),
            asked: false,
        })
    }
    /// The status line of a new session, empty when there is nothing to restore.
    pub(super) fn offer(&self) -> String {
        match self.previous.entries.len() {
            0 => String::new(),
            1 => "F9 restores the tab of the last session".into(),
            count => format!("F9 restores the {count} tabs of the last session"),
        }
    }
    /// What to store for the open tabs: they come first, then any still waiting for room.
    fn with_waiting(&self, mut open: Tabs) -> Tabs {
        if self.asked {
            open.entries.extend_from_slice(&self.previous.entries);
        }
        open
    }
    /// Clear both the persisted restore list and the in-memory F9 offers only
    /// after all writes succeed. Do not re-save tabs still waiting for room.
    pub(super) fn clear_history(
        &mut self,
        db: &Connection,
        tabs: &[Tab],
        active: usize,
        include_previous: bool,
    ) -> Result<()> {
        let transaction = db.unchecked_transaction()?;
        transaction.execute_batch(
            "DELETE FROM history;
             DELETE FROM page_metadata WHERE url NOT IN (SELECT url FROM bookmarks);",
        )?;
        let open = open_tabs(tabs, active);
        if include_previous {
            transaction.execute("DELETE FROM session_older", [])?;
            write(&transaction, "session_tabs", &open)?;
        }
        transaction.commit()?;
        if include_previous {
            self.previous = Tabs::default();
            self.older = Tabs::default();
            self.saved = open;
            self.asked = false;
        }
        Ok(())
    }

    /// Store nothing for the open tabs; tabs still waiting for room stay stored.
    pub(super) fn forget(&mut self, db: &Connection) -> Result<()> {
        let waiting = self.with_waiting(Tabs::default());
        self.store(db, waiting)
    }
    fn store(&mut self, db: &Connection, tabs: Tabs) -> Result<()> {
        // Recorded first: a write that fails is reported once, not on every frame.
        let first = self.saved == Tabs::default();
        self.saved = tabs;
        let transaction = db.unchecked_transaction()?;
        // A few pages visited without restoring must not cost the last session. A single
        // earlier tab only replaces the kept one when there is nothing else to keep.
        if first
            && !self.asked
            && !self.previous.entries.is_empty()
            && (self.previous.entries.len() > 1 || self.older.entries.is_empty())
        {
            write(&transaction, "session_older", &self.previous)?;
        }
        write(&transaction, "session_tabs", &self.saved)?;
        transaction.commit()?;
        Ok(())
    }
}

fn read(db: &Connection, table: &str) -> Result<Tabs> {
    let mut statement = db.prepare(&format!(
        "SELECT url,active,posted FROM {table} ORDER BY position LIMIT 64"
    ))?;
    let mut tabs = Tabs::default();
    for row in statement.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, bool>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })? {
        let (url, active, posted) = row?;
        if let Ok(url) = crate::normalize_address(&url) {
            if active {
                tabs.active = tabs.entries.len();
            }
            tabs.entries.push((url, posted));
        }
    }
    Ok(tabs)
}

fn write(db: &Connection, table: &str, tabs: &Tabs) -> Result<()> {
    db.execute(&format!("DELETE FROM {table}"), [])?;
    for (position, (url, posted)) in tabs.entries.iter().enumerate() {
        db.execute(
            &format!("INSERT INTO {table}(position,url,active,posted) VALUES(?1,?2,?3,?4)"),
            params![position as i64, url, position == tabs.active, posted],
        )?;
    }
    Ok(())
}

/// The open tabs. A tab showing Home or Bookmarks counts as the page underneath it.
fn open_tabs(tabs: &[Tab], active: usize) -> Tabs {
    let mut open = Tabs::default();
    for (index, tab) in tabs.iter().enumerate() {
        if let Some(entry) = tab.saved_address() {
            if index == active {
                open.active = open.entries.len();
            }
            open.entries.push(entry);
        }
    }
    open
}

impl App<'_> {
    pub(super) fn save_session(&mut self) {
        let open = self
            .session
            .with_waiting(open_tabs(&self.tabs.list, self.tabs.active));
        if open != self.session.saved {
            if let Err(error) = self.session.store(self.db, open) {
                self.status = format!("Open tabs were not saved: {error:#}");
            }
        }
    }

    /// Bring back the last session beside the tabs that are already open. Only the tab in
    /// front loads now; the others load when they are first shown.
    pub(super) fn restore_session(&mut self) {
        // A second F9, with the last session already back, brings the one before it.
        if self.session.asked && self.session.previous.entries.is_empty() {
            self.session.previous = std::mem::take(&mut self.session.older);
            if let Err(error) = self.db.execute("DELETE FROM session_older", []) {
                self.status = format!("Open tabs were not saved: {error}");
            }
        }
        self.session.asked = true;
        let mut previous = std::mem::take(&mut self.session.previous);
        if previous.entries.is_empty() {
            self.status = "No earlier tabs to restore".into();
            return;
        }
        let current = &self.tabs.list[self.tabs.active];
        let blank = current.url.is_empty()
            && current.history.is_empty()
            && current.loading.is_none()
            && self.intent.pending.is_none();
        let room = self.config.limits.max_tabs - self.tabs.list.len() + usize::from(blank);
        if room == 0 {
            self.session.previous = previous;
            self.status = "Close a tab first, then press F9 again".into();
            return;
        }
        let total = previous.entries.len();
        let rest = previous.entries.split_off(room.min(total));
        let front = previous.active.min(previous.entries.len() - 1);
        let mut target = self.tabs.active;
        for (index, (url, posted)) in previous.entries.iter().enumerate() {
            let mut tab = Tab {
                history: vec![url.clone()],
                url: url.clone(),
                page: message("This tab has not been loaded yet. Press r to load it."),
                asleep: !posted,
                ..Tab::default()
            };
            if *posted {
                tab.show_post_result_unavailable(0);
            }
            let place = if index == 0 && blank {
                tab.id = self.tabs.list[self.tabs.active].id;
                tab.generation = self.tabs.list[self.tabs.active].generation;
                self.tabs.list[self.tabs.active] = tab;
                self.tabs.active
            } else {
                tab.id = self.tabs.next_id;
                self.tabs.next_id += 1;
                self.tabs.list.push(tab);
                self.tabs.list.len() - 1
            };
            if index == front {
                target = place;
            }
        }
        self.status = if rest.is_empty() {
            match self.session.older.entries.len() {
                0 => format!("Restored tabs: {total}"),
                n => format!("Restored tabs: {total} · F9 again restores {n} from before"),
            }
        } else {
            format!("Restored {room} of {total} tabs. Close some, then F9 restores the rest")
        };
        self.session.previous.entries = rest;
        if target == self.tabs.active
            || activate_tab(
                &self.net.tx,
                &self.tabs.list[target],
                None,
                &mut self.status,
            )
        {
            self.tabs.active = target;
        }
        self.mode = Mode::Browse;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(url: &str) -> (String, bool) {
        (url.into(), false)
    }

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
                entries: vec![entry("https://a.invalid/"), entry("https://b.invalid/")],
                active: 1
            }
        );
        assert!(second.offer().contains("2 tabs"));
        second.forget(&db).unwrap();
        assert_eq!(Session::open(&db).unwrap().offer(), "");
    }

    #[test]
    fn migrates_tab_addresses_and_saves_only_the_post_marker() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE session_tabs(position INTEGER PRIMARY KEY,url TEXT NOT NULL,active INTEGER NOT NULL);
            INSERT INTO session_tabs VALUES(0,'https://a.invalid/',1);").unwrap();
        let mut session = Session::open(&db).unwrap();
        assert_eq!(session.previous.entries, [entry("https://a.invalid/")]);
        let mut confirmation = tab("https://b.invalid/saved");
        confirmation.set_post_document(true);
        session.store(&db, open_tabs(&[confirmation], 0)).unwrap();
        assert_eq!(
            Session::open(&db).unwrap().previous.entries,
            [("https://b.invalid/saved".into(), true)]
        );
    }

    #[test]
    fn a_short_visit_does_not_cost_the_earlier_tabs() {
        let db = Connection::open_in_memory().unwrap();
        let mut first = Session::open(&db).unwrap();
        let two = [tab("https://a.invalid/"), tab("https://b.invalid/")];
        first.store(&db, open_tabs(&two, 0)).unwrap();
        for visit in ["https://c.invalid/", "https://d.invalid/"] {
            let mut short = Session::open(&db).unwrap();
            short.store(&db, open_tabs(&[tab(visit)], 0)).unwrap();
        }
        let last = Session::open(&db).unwrap();
        assert_eq!(last.previous.entries, [entry("https://d.invalid/")]);
        assert_eq!(
            last.older.entries,
            [entry("https://a.invalid/"), entry("https://b.invalid/")]
        );
    }

    #[test]
    fn clearing_history_preserves_restore_offers_on_opt_out_or_write_failure() {
        let db = Connection::open_in_memory().unwrap();
        let mut session = Session::open(&db).unwrap();
        let tabs = [tab("https://first.invalid/")];
        session.store(&db, open_tabs(&tabs, 0)).unwrap();
        let mut session = Session::open(&db).unwrap();
        db.execute_batch("CREATE TABLE history(url TEXT);
            CREATE TABLE page_metadata(url TEXT); CREATE TABLE bookmarks(url TEXT);
            INSERT INTO history VALUES('visit');
            CREATE TRIGGER fail BEFORE DELETE ON session_tabs BEGIN SELECT RAISE(ABORT,'refused'); END;").unwrap();
        assert!(session.clear_history(&db, &[], 0, true).is_err());
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM history", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(session.previous.entries, [entry("https://first.invalid/")]);
        session.clear_history(&db, &[], 0, false).unwrap();
        assert_eq!(Session::open(&db).unwrap().previous, session.previous);
        db.execute_batch("DROP TRIGGER fail;").unwrap();
        session.clear_history(&db, &[], 0, true).unwrap();
        assert!(session.offer().is_empty());
        assert!(Session::open(&db).unwrap().offer().is_empty());
    }

    #[test]
    fn stored_addresses_that_are_not_web_pages_are_ignored() {
        let db = Connection::open_in_memory().unwrap();
        Session::open(&db).unwrap();
        db.execute_batch("INSERT INTO session_tabs(position,url,active) VALUES(0,'file:///etc/passwd',0),(1,'https://a.invalid/',1),(2,'javascript:x',0)").unwrap();
        let previous = Session::open(&db).unwrap().previous;
        assert_eq!(previous.entries, [entry("https://a.invalid/")]);
        assert_eq!(previous.active, 0);
    }
}
