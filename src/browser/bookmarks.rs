//! The bookmarks page, and moving bookmarks between browsers as the HTML file they all use.
use super::*;
use std::{io::Write, os::unix::fs::OpenOptionsExt, path::Path};

/// Rows on the bookmarks page. More can be stored and exported.
const SHOWN: usize = 1000;
const FILE_BYTES: u64 = 2_000_000;

fn read(db: &Connection, limit: usize) -> Result<Vec<(String, String)>> {
    let mut statement = db.prepare("SELECT b.url,COALESCE(n.name,m.title,'') FROM bookmarks b LEFT JOIN bookmark_names n ON n.url=b.url LEFT JOIN page_metadata m ON m.url=b.url ORDER BY b.url LIMIT ?1")?;
    let rows = statement
        .query_map([limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Bookmarks as address and name.
pub(super) fn saved(db: &Connection) -> Result<Vec<(String, String)>> {
    read(db, SHOWN)
}

pub(super) fn page(db: &Connection) -> Result<Page> {
    let rows = saved(db)?;
    let mut page = message(&format!(
        "Bookmarks — {}\nTab selects · Enter opens · e renames · x removes · / finds · W exports · I imports\n",
        plural(rows.len(), "site")
    ));
    page.title = "Bookmarks".into();
    for (url, title) in rows {
        page.links.push(Link {
            target: url.clone(),
            form: None,
            node_id: None,
            click_only: false,
            download: None,
            video: None,
            line: page.lines.len(),
        });
        let index = page.links.len();
        page.lines.push(format!(
            "[{index}] {}",
            clean(if title.is_empty() { &url } else { &title })
        ));
        page.lines.push(format!("    {}", clean(&url)));
        page.lines.push(String::new());
    }
    Ok(page)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn html(rows: &[(String, String)]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    for (url, name) in rows {
        let name = if name.is_empty() { url } else { name };
        out.push_str(&format!(
            "    <DT><A HREF=\"{}\">{}</A>\n",
            escape(url),
            escape(&clean(name))
        ));
    }
    out.push_str("</DL><p>\n");
    out
}

/// Write every bookmark to a new file in `directory`.
fn export(db: &Connection, directory: &Path) -> Result<(usize, std::path::PathBuf)> {
    let rows = read(db, i64::MAX as usize)?;
    for number in 1..1000 {
        let name = match number {
            1 => "bookmarks.html".to_owned(),
            n => format!("bookmarks-{n}.html"),
        };
        let path = directory.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(html(&rows).as_bytes())?;
                file.sync_all()?;
                return Ok((rows.len(), path));
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    bail!("Too many exported files in {}", directory.display())
}

fn read_file(path: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let path = match path.trim().strip_prefix("~/") {
        Some(rest) => {
            std::path::PathBuf::from(std::env::var_os("HOME").context("HOME unavailable")?)
                .join(rest)
        }
        None => path.trim().into(),
    };
    // A pipe or device could block or never end.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&path)
        .with_context(|| format!("Cannot open {}", path.display()))?;
    if !file.metadata()?.is_file() {
        bail!("{} is not a file", path.display());
    }
    let mut bytes = Vec::new();
    file.take(FILE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > FILE_BYTES {
        bail!("Bookmark file is larger than 2 MB");
    }
    Ok(bytes)
}

/// Links as address and name from a laid out bookmark file.
fn links(page: &Page) -> Vec<(String, String)> {
    page.links
        .iter()
        .enumerate()
        .filter(|(_, link)| link.form.is_none() && !link.click_only)
        .filter_map(|(index, link)| {
            let url = url::Url::parse(&link.target).ok()?;
            crate::network::http_url(&url).ok()?;
            let line = page.lines.get(link.line)?;
            let name = line.split_once(&format!("[{}]", index + 1))?.1.trim();
            Some((url.into(), name.chars().take(300).collect()))
        })
        .collect()
}

/// Add the bookmarks of an exported file. The file is untrusted HTML, so the sandboxed
/// renderer reads it like a page, without scripts.
fn import(db: &Connection, path: &str) -> Result<usize> {
    let page = crate::render(read_file(path)?, 240).context("Cannot read the bookmark file")?;
    let found = links(&page);
    if found.is_empty() {
        bail!("No web addresses in that file");
    }
    let transaction = db.unchecked_transaction()?;
    let mut added = 0;
    for (url, name) in &found {
        added += transaction.execute("INSERT OR IGNORE INTO bookmarks VALUES(?1)", params![url])?;
        if !name.is_empty() && name != url {
            transaction.execute(
                "INSERT OR IGNORE INTO bookmark_names VALUES(?1,?2)",
                params![url, name],
            )?;
        }
    }
    transaction.commit()?;
    Ok(added)
}

impl App<'_> {
    pub(super) fn export_bookmarks(&mut self) {
        self.status = match export(self.db, self.downloads.handle.directory()) {
            Ok((count, path)) => {
                format!("{} saved in {}", plural(count, "bookmark"), path.display())
            }
            Err(error) => format!("Bookmarks were not exported: {error:#}"),
        };
    }

    /// Enter after typing the path of a file to import.
    pub(super) fn import_bookmarks(&mut self) -> Result<()> {
        self.mode = Mode::Browse;
        match import(self.db, &self.field.text) {
            Ok(added) => {
                self.status = format!("{} added", plural(added, "bookmark"));
                self.refresh_bookmarks()?;
            }
            Err(error) => self.status = format!("Bookmarks were not imported: {error:#}"),
        }
        Ok(())
    }

    /// Show the current bookmarks if their page is open, keeping the selected row.
    fn refresh_bookmarks(&mut self) -> Result<()> {
        let tab = &mut self.tabs.list[self.tabs.active];
        if tab.url.is_empty() && tab.page.title == "Bookmarks" {
            let selected = tab.link;
            tab.set_page(page(self.db)?);
            tab.link = selected.min(tab.page.links.len().saturating_sub(1));
        }
        Ok(())
    }

    pub(super) fn remove_bookmark(&mut self) -> Result<()> {
        let tab = &self.tabs.list[self.tabs.active];
        let Some(target) = tab.page.links.get(tab.link).map(|link| link.target.clone()) else {
            return Ok(());
        };
        self.db
            .execute("DELETE FROM bookmarks WHERE url=?1", params![target])?;
        self.db
            .execute("DELETE FROM bookmark_names WHERE url=?1", params![target])?;
        self.status = format!("Bookmark removed: {}", clean(&target));
        self.refresh_bookmarks()
    }

    /// Give the selected bookmark the typed name; an empty one returns to the page's title.
    pub(super) fn rename_bookmark(&mut self) -> Result<()> {
        self.mode = Mode::Browse;
        let tab = &self.tabs.list[self.tabs.active];
        let Some(target) = tab.page.links.get(tab.link).map(|link| link.target.clone()) else {
            return Ok(());
        };
        let name = self.field.text.trim();
        if name.is_empty() {
            self.db
                .execute("DELETE FROM bookmark_names WHERE url=?1", params![target])?;
        } else {
            self.db.execute(
                "INSERT OR REPLACE INTO bookmark_names VALUES(?1,?2)",
                params![target, name],
            )?;
        }
        self.status = "Bookmark renamed.".into();
        self.refresh_bookmarks()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exported_file_reads_back_with_its_names_and_only_web_links_count() {
        let rows = vec![
            (
                "https://a.example/?x=1&y=\"2\"".to_owned(),
                "A & <b>B</b>".to_owned(),
            ),
            ("https://b.example/".to_owned(), String::new()),
        ];
        let mut file = html(&rows);
        file.push_str("<DT><A HREF=\"javascript:alert(1)\">bad</A><DT><A HREF=\"file:///etc/passwd\">bad</A><DT><A HREF=\"https://u:p@c.example/\">bad</A>");
        let page = crate::engine::render_with_policy(
            file.as_bytes(),
            240,
            &Default::default(),
            "https://metis.invalid/",
            &[],
        )
        .unwrap();
        assert_eq!(
            links(&page),
            [
                (
                    "https://a.example/?x=1&y=%222%22".to_owned(),
                    "A & <b>B</b>".to_owned()
                ),
                (
                    "https://b.example/".to_owned(),
                    "https://b.example/".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn only_a_regular_file_is_read() {
        assert!(read_file("/dev/zero").is_err());
        assert!(read_file("/").is_err());
        assert!(read_file("/nonexistent").is_err());
    }
}
