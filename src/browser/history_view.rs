use super::*;

pub(super) struct HistoryEntry {
    pub(super) url: String,
    pub(super) title: String,
    pub(super) date: String,
    pub(super) visits: i64,
}

#[derive(Default)]
pub(super) struct HistoryView {
    pub(super) filter: String,
    pub(super) rows: Vec<HistoryEntry>,
    pub(super) selected: usize,
    pub(super) notice: String,
}
impl HistoryView {
    pub(super) fn refresh(&mut self, db: &Connection) -> Result<()> {
        let query = self.filter.to_lowercase();
        let mut statement = db.prepare(
            "SELECT h.url,COALESCE(m.title,''),datetime(MAX(h.visited),'unixepoch','localtime'),COUNT(*) \
             FROM history h LEFT JOIN page_metadata m ON m.url=h.url \
             GROUP BY h.url ORDER BY MAX(h.visited) DESC,MAX(h.rowid) DESC,h.url",
        )?;
        let entries = statement.query_map([], |row| {
            Ok(HistoryEntry {
                url: row.get(0)?,
                title: row.get(1)?,
                date: row.get(2)?,
                visits: row.get(3)?,
            })
        })?;
        // Filter before applying the visible result cap, so an older matching
        // site remains searchable without collecting the whole history in RAM.
        self.rows.clear();
        for entry in entries {
            let entry = entry?;
            if query.is_empty()
                || entry.title.to_lowercase().contains(&query)
                || entry.url.to_lowercase().contains(&query)
            {
                self.rows.push(entry);
                if self.rows.len() == 200 {
                    break;
                }
            }
        }
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.notice =
            "Ctrl+U clears filter · Esc clears then closes · F4 closes · F5 refreshes".into();
        Ok(())
    }
    pub(super) fn refilter(&mut self, db: &Connection) -> Result<()> {
        self.selected = 0;
        self.refresh(db)
    }
    pub(super) fn delete_selected(&mut self, db: &Connection) -> Result<()> {
        let Some(entry) = self.rows.get(self.selected) else {
            return Ok(());
        };
        let url = entry.url.clone();
        let transaction = db.unchecked_transaction()?;
        let removed = transaction.execute("DELETE FROM history WHERE url=?1", params![url])?;
        transaction.execute(
            "DELETE FROM page_metadata WHERE url=?1 AND NOT EXISTS(SELECT 1 FROM bookmarks WHERE bookmarks.url=page_metadata.url)",
            params![url],
        )?;
        transaction.commit()?;
        self.refresh(db)?;
        self.notice = format!(
            "Removed {} for {} · Bookmarks are kept",
            plural(removed, "history visit"),
            clean(&url)
        );
        Ok(())
    }
    pub(super) fn visible_rows(&self, height: usize) -> usize {
        (height.saturating_sub(4) / 3).max(1)
    }
    pub(super) fn lines(&self, height: usize, width: usize) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::from(format!("History — {}", plural(self.rows.len(), "site"))),
            Line::from(format!(
                "Filter: {}",
                crate::input::tail(&self.filter, width.saturating_sub(9))
            )),
            Line::from(
                "Titles and URLs · Latest 200 matching sites · Delete removes all URL visits",
            ),
            Line::raw(""),
        ];
        let visible = self.visible_rows(height);
        let first = self.selected.saturating_sub(visible.saturating_sub(1));
        for (index, entry) in self.rows.iter().enumerate().skip(first).take(visible) {
            let style = if index == self.selected {
                Style::default().add_modifier(Modifier::REVERSED)
            } else {
                Style::default()
            };
            lines.push(Line::styled(
                format!(
                    "{} [{}] {}",
                    if index == self.selected { ">" } else { " " },
                    index + 1,
                    clean(if entry.title.is_empty() {
                        &entry.url
                    } else {
                        &entry.title
                    })
                ),
                style,
            ));
            lines.push(Line::raw(format!("    {}", clean(&entry.url))));
            lines.push(Line::raw(format!(
                "    {} · {}",
                entry.date,
                plural(entry.visits as usize, "visit")
            )));
        }
        if self.rows.is_empty() {
            lines.push(Line::raw(if self.filter.is_empty() {
                "No history yet. Browse a page to add a visit."
            } else {
                "No history matches this filter."
            }));
        }
        lines
    }
}
