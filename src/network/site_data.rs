//! What sites keep with `localStorage` and `sessionStorage`. The renderer only reports
//! changes; the broker files them under the origin of the document it loaded itself.
use super::*;
use crate::protocol::{StorageChanges, StoredData};
use std::collections::BTreeMap;

/// All origins of one profile together, as stored text. The longest unused go first.
const PROFILE_BYTES: i64 = 16 * 1_048_576;
/// `sessionStorage` areas held in memory for all tabs.
const SESSION_AREAS: usize = 16;

type Area = BTreeMap<String, String>;

#[derive(Default)]
pub(super) struct SiteData {
    /// Per tab and origin, gone when Metis ends.
    session: BTreeMap<(u64, String), Area>,
    /// The clearing of site data that `session` has seen.
    generation: u64,
}

pub(super) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS site_storage(origin TEXT PRIMARY KEY,data TEXT NOT NULL,used INTEGER NOT NULL)")?;
    Ok(())
}

/// Forget what every site stored. Open pages keep their copy until they are reloaded.
pub(crate) fn clear(db: &Connection) -> Result<()> {
    initialize(db)?;
    db.execute("DELETE FROM site_storage", [])?;
    Ok(())
}

pub(super) fn origin(address: &str) -> Option<String> {
    let origin = url::Url::parse(address).ok()?.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

fn read(db: &Connection, origin: &str) -> Area {
    // A damaged row costs that site its data, never the page.
    db.query_row(
        "SELECT data FROM site_storage WHERE origin=?1",
        [origin],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .and_then(|text| serde_json::from_str(&text).ok())
    // One that is too large would make the renderer refuse the whole request.
    .filter(crate::protocol::storable)
    .unwrap_or_default()
}

fn write(db: &Connection, origin: &str, area: &Area) -> Result<()> {
    if area.is_empty() {
        db.execute("DELETE FROM site_storage WHERE origin=?1", [origin])?;
        return Ok(());
    }
    // Advance from the stored order even when the system clock moves backwards.
    db.execute(
        "INSERT OR REPLACE INTO site_storage VALUES(?1,?2,(SELECT MAX(unixepoch(),COALESCE(MAX(used),0)+1) FROM site_storage))",
        rusqlite::params![origin, serde_json::to_string(area)?],
    )?;
    while db.query_row(
        "SELECT COALESCE(SUM(LENGTH(CAST(data AS BLOB))),0) FROM site_storage",
        [],
        |row| row.get::<_, i64>(0),
    )? > PROFILE_BYTES
    {
        let removed = db.execute(
            "DELETE FROM site_storage WHERE origin=(SELECT origin FROM site_storage WHERE origin<>?1 ORDER BY used,rowid LIMIT 1)",
            [origin],
        )?;
        if removed == 0 {
            break;
        }
    }
    Ok(())
}

impl SiteData {
    fn sync(&mut self, generation: u64) {
        if self.generation != generation {
            self.generation = generation;
            self.session.clear();
        }
    }
    pub(super) fn close_tab(&mut self, tab: u64) {
        self.session.retain(|(id, _), _| *id != tab);
    }
    pub(super) fn load(
        &mut self,
        db: &Connection,
        generation: u64,
        tab: u64,
        address: &str,
    ) -> StoredData {
        self.sync(generation);
        let Some(origin) = origin(address) else {
            return StoredData::default();
        };
        StoredData {
            // The prefix cannot collide with a serialized HTTP(S) origin. This
            // keeps IDB opaque to the broker but subject to the same profile cap.
            databases: read(db, &format!("idb:{origin}"))
                .remove("")
                .unwrap_or_default(),
            cookies: String::new(),
            local: read(db, &origin),
            session: self
                .session
                .get(&(tab, origin))
                .cloned()
                .unwrap_or_default(),
        }
    }
    /// File what a document changed. False when an area grew past its limit and was not saved.
    pub(super) fn record(
        &mut self,
        db: &Connection,
        generation: u64,
        tab: u64,
        address: &str,
        changes: &StorageChanges,
    ) -> Result<bool> {
        self.sync(generation);
        let Some(origin) = origin(address) else {
            return Ok(true);
        };
        let mut fits = true;
        if let Some(data) = &changes.databases {
            if data.len() > crate::protocol::STORAGE_BYTES {
                fits = false;
            } else {
                let mut area = Area::new();
                if !data.is_empty() {
                    area.insert(String::new(), data.clone());
                }
                write(db, &format!("idb:{origin}"), &area)?;
            }
        }
        if !changes.session.is_empty() {
            let key = (tab, origin.clone());
            if !self.session.contains_key(&key) && self.session.len() >= SESSION_AREAS {
                self.session.pop_first();
            }
            fits &= changes.session.apply(self.session.entry(key).or_default());
        }
        if !changes.local.is_empty() {
            let mut area = read(db, &origin);
            let fitting = changes.local.apply(&mut area);
            if fitting {
                write(db, &origin, &area)?;
            }
            fits &= fitting;
        }
        Ok(fits)
    }
}

impl Broker {
    pub(super) fn stored_data(&mut self, address: &str, csp: &[String]) -> StoredData {
        if !crate::csp::Policy::new(address, csp).keeps_origin() {
            return StoredData::default();
        }
        let mut data =
            self.site_data
                .load(&self.db, self.cookies.generation(), self.key.0, address);
        data.cookies = self.cookies_for_script(address);
        data
    }
    fn cookies_for_script(&self, address: &str) -> String {
        url::Url::parse(address)
            .map_or_else(|_| String::new(), |url| self.cookies.script_text(&url))
    }
    /// Tell the active document about cookies that responses, other tabs or its own
    /// writes changed since it last heard. A document with an opaque origin has none.
    pub(super) fn refresh_cookies(&mut self, address: &str, csp: &[String]) -> Result<()> {
        if !crate::csp::Policy::new(address, csp).keeps_origin() {
            return Ok(());
        }
        let cookies = self.cookies_for_script(address);
        if self
            .cookie_view
            .as_ref()
            .is_some_and(|(key, known)| *key == self.key && *known == cookies)
        {
            return Ok(());
        }
        let Some((_, worker)) = &mut self.active else {
            return Ok(());
        };
        worker.request(crate::protocol::Command::SetCookies {
            cookies: cookies.clone(),
        })?;
        self.cookie_view = Some((self.key, cookies));
        Ok(())
    }
    /// Save what the selected document stored. A failure is reported on the page.
    pub(super) fn record_storage(
        &mut self,
        address: &str,
        csp: &[String],
        changes: &StorageChanges,
    ) -> Vec<String> {
        if changes.is_empty() || !crate::csp::Policy::new(address, csp).keeps_origin() {
            return Vec::new();
        }
        let mut warnings = Vec::new();
        if !changes.cookies.is_empty() {
            if let Ok(url) = url::Url::parse(address) {
                self.cookies.write_from_script(&url, &changes.cookies);
            }
            // The document shows its own guess until the next refresh.
            self.cookie_view = None;
            if let Err(error) = self.cookies.persist(&self.db) {
                warnings.push(format!(
                    "Cookies were not saved and may be lost on exit: {}",
                    crate::clean(&error.to_string())
                ));
            }
        }
        let saved = self.site_data.record(
            &self.db,
            self.cookies.generation(),
            self.key.0,
            address,
            changes,
        );
        match saved {
            Ok(true) => {
                if !changes.local.is_empty() {
                    for tab in &mut self.parked {
                        let cleared =
                            changes.local.cleared || tab.writer.as_ref().is_some_and(|(_, c)| *c);
                        tab.writer = Some((address.to_owned(), cleared));
                    }
                }
            }
            Ok(false) => warnings.push("Site data over the storage limit was not saved".into()),
            Err(error) => warnings.push(format!(
                "Site data was not saved: {}",
                crate::clean(&error.to_string())
            )),
        }
        warnings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{StorageChange, STORAGE_BYTES};

    const A: &str = "https://a.example/page";

    fn set(name: &str, value: &str) -> StorageChange {
        StorageChange {
            cleared: false,
            entries: BTreeMap::from([(name.into(), Some(value.into()))]),
        }
    }
    fn local(change: StorageChange) -> StorageChanges {
        StorageChanges {
            local: change,
            ..Default::default()
        }
    }
    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        initialize(&db).unwrap();
        db
    }

    #[test]
    fn data_stays_with_its_origin_and_session_data_with_its_tab() {
        let (db, mut data) = (database(), SiteData::default());
        let both = StorageChanges {
            cookies: Vec::new(),
            databases: None,
            local: set("k", "kept"),
            session: set("s", "tab"),
        };
        assert!(data.record(&db, 0, 1, A, &both).unwrap());
        let same = data.load(&db, 0, 1, "https://a.example/other?x");
        assert_eq!(same.local["k"], "kept");
        assert_eq!(same.session["s"], "tab");
        assert!(data.load(&db, 0, 2, A).session.is_empty());
        for other in [
            "http://a.example/",
            "https://a.example:8443/",
            "https://b.a.example/",
        ] {
            assert!(data.load(&db, 0, 1, other).is_empty(), "{other}");
        }
        data.close_tab(1);
        assert!(data.load(&db, 0, 1, A).session.is_empty());
        clear(&db).unwrap();
        assert!(data.load(&db, 1, 1, A).is_empty());
    }

    #[test]
    fn two_tabs_do_not_undo_each_other_and_an_oversized_write_changes_nothing() {
        let (db, mut data) = (database(), SiteData::default());
        data.record(&db, 0, 1, A, &local(set("one", "1"))).unwrap();
        data.record(&db, 0, 2, A, &local(set("two", "2"))).unwrap();
        let huge = local(set("big", &"x".repeat(STORAGE_BYTES)));
        assert!(!data.record(&db, 0, 1, A, &huge).unwrap());
        let kept = data.load(&db, 0, 1, A).local;
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["one", "two"]);
        let wiped = StorageChange {
            cleared: true,
            ..set("new", "3")
        };
        data.record(&db, 0, 1, A, &local(wiped)).unwrap();
        assert_eq!(
            data.load(&db, 0, 1, A).local,
            Area::from([("new".into(), "3".into())])
        );
    }

    #[test]
    fn a_damaged_or_oversized_row_costs_only_that_sites_data() {
        let (db, mut data) = (database(), SiteData::default());
        let big = format!("{{\"k\":\"{}\"}}", "x".repeat(STORAGE_BYTES));
        for text in ["not json", big.as_str()] {
            db.execute(
                "INSERT OR REPLACE INTO site_storage VALUES('https://a.example',?1,1)",
                [text],
            )
            .unwrap();
            assert!(data.load(&db, 0, 1, A).is_empty());
            assert!(data.record(&db, 0, 1, A, &local(set("k", "v"))).unwrap());
            assert_eq!(data.load(&db, 0, 1, A).local["k"], "v");
        }
    }

    #[test]
    fn a_full_profile_drops_the_longest_unused_site() {
        let (db, mut data) = (database(), SiteData::default());
        let site = |n: usize| format!("https://s{n}.example/");
        let big = "x".repeat(STORAGE_BYTES - 10);
        let count = PROFILE_BYTES as usize / STORAGE_BYTES + 1;
        for n in 0..count {
            data.record(&db, 0, 1, &site(n), &local(set("k", &big)))
                .unwrap();
        }
        assert!(data.load(&db, 0, 1, &site(0)).local.is_empty());
        assert!(!data.load(&db, 0, 1, &site(count - 1)).local.is_empty());
    }
}
