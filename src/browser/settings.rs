//! The settings screen: one table of rows, what each shows and what Enter does on it.
use super::draw::Paint;
use super::*;
use crate::{
    config::{Settings, Theme},
    i18n::{tr, Language},
    limits::{Limits, ResourceMode},
};
use ratatui::{layout::Rect, Frame};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    Homepage,
    SearchUrl,
    Theme,
    AsciiBorders,
    JavaScript,
    Suggestions,
    SuggestionUrl,
    Resources,
    ClearSites,
    ClearHistory,
    Mouse,
    Language,
    AutoExpand,
    Pictures,
    DataSaver,
}

/// The rows from top to bottom. A row with a group name starts that group.
const ROWS: &[(&str, Row)] = &[
    ("Browsing", Row::Homepage),
    ("", Row::SearchUrl),
    ("Appearance", Row::Theme),
    ("", Row::AsciiBorders),
    ("Privacy and security", Row::JavaScript),
    ("", Row::Suggestions),
    ("", Row::SuggestionUrl),
    ("Resources", Row::Resources),
    ("Data and input", Row::ClearSites),
    ("", Row::ClearHistory),
    ("", Row::Mouse),
    ("", Row::Language),
    ("Heavy pages", Row::AutoExpand),
    ("Pictures", Row::Pictures),
    ("", Row::DataSaver),
];

impl Row {
    fn name(self) -> &'static str {
        match self {
            Self::Homepage => "Homepage",
            Self::SearchUrl => "Search URL",
            Self::Theme => "Theme",
            Self::AsciiBorders => "ASCII borders",
            Self::JavaScript => "JavaScript",
            Self::Suggestions => "Online search suggestions",
            Self::SuggestionUrl => "Suggestion URL",
            Self::Resources => "Resource preset",
            Self::ClearSites => "Clear all cookies and site data",
            Self::ClearHistory => "Clear browsing history",
            Self::Mouse => "Mouse",
            Self::Language => "Language",
            Self::AutoExpand => "Larger budget when needed",
            Self::Pictures => "Pictures in pages",
            Self::DataSaver => "Data saver",
        }
    }
    fn help(self) -> &'static str {
        match self {
            Self::Homepage => "Opened at start. Leave empty for the home screen.",
            Self::SearchUrl => "Words typed in the address box go here, in place of {query}.",
            Self::Theme => "Auto keeps the terminal's colors.",
            Self::AsciiBorders => "For terminals and fonts without line-drawing characters.",
            Self::JavaScript => "Page scripts run inside the sandbox.",
            Self::Suggestions => {
                "When on, what you type in the address box is sent to the provider."
            }
            Self::SuggestionUrl => "OpenSearch JSON endpoint, without your cookies.",
            Self::Resources => {
                "Expanded loads larger sites and uses more memory. Reopen the profile."
            }
            Self::ClearSites => "Removes cookies, stored site data and sign-ins of this profile.",
            Self::ClearHistory => {
                "Keeps bookmarks and open tabs. You can also keep earlier sessions."
            }
            Self::Mouse => "Click and scroll. Hold Shift to select text while on.",
            Self::Language => "Language of menus and messages.",
            Self::AutoExpand => "A page too large for Standard loads with the Expanded budget.",
            Self::DataSaver => "Reduces traffic from inline pictures, suggestions and automatic resource expansion.",
            Self::Pictures => {
                "Off shows their descriptions and saves data. For pages opened from now on."
            }
        }
    }
    /// The question before a row that deletes something does it.
    fn question(self) -> Option<&'static str> {
        match self {
            Self::ClearSites => Some("Clear all cookies: sites will sign you out. Enter confirms"),
            Self::ClearHistory => {
                Some("Clear the whole history? Enter includes past sessions, h keeps them")
            }
            _ => None,
        }
    }
    fn value(self, settings: &Settings, active: ResourceMode) -> Option<String> {
        let on = |value: bool| tr(if value { "on" } else { "off" }).to_owned();
        Some(match self {
            Self::Homepage if settings.homepage.is_empty() => tr("(home screen)").to_owned(),
            Self::Homepage => settings.homepage.clone(),
            Self::SearchUrl => settings.search_url.clone(),
            Self::Theme => format!("{:?}", settings.theme),
            Self::AsciiBorders => on(settings.ascii_borders),
            Self::JavaScript => on(settings.javascript),
            Self::Suggestions => on(settings.search_suggestions),
            Self::SuggestionUrl => settings.suggestion_url.clone(),
            Self::Resources => format!("{} ({}: {active})", settings.limits.mode, tr("active")),
            Self::Mouse => on(settings.mouse),
            Self::AutoExpand => on(settings.auto_expand),
            Self::Pictures => on(settings.pictures),
            Self::DataSaver => on(settings.data_saver),
            Self::Language => settings.language.name().to_owned(),
            Self::ClearSites | Self::ClearHistory => return None,
        })
    }
    /// The setting that Enter edits as text.
    fn text(self, settings: &mut Settings) -> Option<&mut String> {
        match self {
            Self::Homepage => Some(&mut settings.homepage),
            Self::SearchUrl => Some(&mut settings.search_url),
            Self::SuggestionUrl => Some(&mut settings.suggestion_url),
            _ => None,
        }
    }
    /// Move a setting with a few fixed values to its next one.
    fn advance(self, settings: &mut Settings) {
        match self {
            Self::Theme => {
                settings.theme = match settings.theme {
                    Theme::Auto => Theme::Dark,
                    Theme::Dark => Theme::Light,
                    Theme::Light => Theme::Monochrome,
                    Theme::Monochrome => Theme::Auto,
                }
            }
            Self::AsciiBorders => settings.ascii_borders = !settings.ascii_borders,
            Self::JavaScript => settings.javascript = !settings.javascript,
            Self::Suggestions => settings.search_suggestions = !settings.search_suggestions,
            Self::Mouse => settings.mouse = !settings.mouse,
            Self::AutoExpand => settings.auto_expand = !settings.auto_expand,
            Self::Pictures => settings.pictures = !settings.pictures,
            Self::DataSaver => settings.data_saver = !settings.data_saver,
            Self::Language => {
                settings.language = match settings.language {
                    Language::En => Language::Vi,
                    Language::Vi => Language::En,
                }
            }
            Self::Resources => {
                let next = match settings.limits.mode {
                    ResourceMode::Standard => ResourceMode::Expanded,
                    ResourceMode::Expanded => ResourceMode::Standard,
                };
                // An explicit Standard preset keeps its limits on the next profile open.
                if next == ResourceMode::Standard {
                    settings.auto_expand = false;
                }
                settings.limits = Limits {
                    max_tabs: settings.limits.max_tabs,
                    ..Limits::for_mode(next)
                };
            }
            _ => {}
        }
    }
}

impl App<'_> {
    pub(super) fn open_settings(&mut self) {
        self.mode = Mode::Settings;
        self.config.row = 0;
        self.config.confirm = None;
        self.status.clear();
    }

    fn row(&self) -> Row {
        ROWS[self.config.row.min(ROWS.len() - 1)].1
    }

    pub(super) fn settings_keys(&mut self, k: &Ctx) -> Result<Flow> {
        let confirmed = self.config.confirm.take();
        if self.mode != Mode::Settings {
            return Ok(Flow::Proceed);
        }
        let row = self.row();
        match k.key.code {
            KeyCode::Esc => self.mode = Mode::Browse,
            KeyCode::Up | KeyCode::Char('k') => self.config.row = self.config.row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.config.row = (self.config.row + 1).min(ROWS.len() - 1)
            }
            KeyCode::Char('h')
                if row == Row::ClearHistory && confirmed == Some(row) && !k.ctrl && !k.alt =>
            {
                self.status = self.clear_history(false);
            }
            KeyCode::Enter if row.question().is_some() => {
                if confirmed == Some(row) {
                    self.status = self.clear(row);
                } else {
                    self.config.confirm = Some(row);
                }
            }
            KeyCode::Enter => {
                let mut candidate = self.config.settings.clone();
                if let Some(text) = row.text(&mut candidate) {
                    self.field.text = std::mem::take(text);
                    self.mode = Mode::SettingValue;
                } else {
                    row.advance(&mut candidate);
                    self.apply(row, candidate);
                }
            }
            _ => {}
        }
        Ok(Flow::Next)
    }

    /// Enter in the text box of a setting.
    pub(super) fn save_setting_text(&mut self) {
        let row = self.row();
        let mut candidate = self.config.settings.clone();
        if let Some(text) = row.text(&mut candidate) {
            text.clone_from(&self.field.text);
        }
        if self.apply(row, candidate) {
            self.mode = Mode::Settings;
        }
    }

    /// Save first: a setting that cannot be saved does not take effect either.
    fn apply(&mut self, row: Row, candidate: Settings) -> bool {
        if let Err(error) = crate::config::save(&self.config.path, &candidate) {
            self.status = error.to_string();
            return false;
        }
        self.config.settings = candidate;
        match row {
            Row::Mouse => {
                crate::terminal::set_mouse(self.config.settings.mouse);
            }
            Row::Language => crate::i18n::set(self.config.settings.language),
            Row::AutoExpand | Row::DataSaver => crate::admin::set_auto_expand(
                self.config.settings.auto_expand && !self.config.data_saver(),
            ),
            _ => {}
        }
        self.status = if row == Row::Resources {
            "Resource preset saved; reopen this profile to apply"
        } else {
            "Settings saved"
        }
        .into();
        true
    }

    fn clear_history(&mut self, include_previous: bool) -> String {
        match self.session.clear_history(
            self.db,
            &self.tabs.list,
            self.tabs.active,
            include_previous,
        ) {
            Ok(()) => {
                self.tabs.closed.clear();
                "History cleared".into()
            }
            Err(error) => format!("History was not cleared: {error}"),
        }
    }

    fn clear(&mut self, row: Row) -> String {
        if row == Row::ClearHistory {
            return self.clear_history(true);
        }
        self.net.logins.clear();
        let cleared = crate::network::site_data::clear(self.db)
            .and_then(|()| self.net.cookies.clear(self.db));
        match cleared {
            Ok(()) => "Cookies and site data cleared".into(),
            Err(error) => format!("Cookies were not cleared: {error:#}"),
        }
    }

    pub(super) fn draw_settings(&self, f: &mut Frame, area: Rect, paint: &Paint) {
        f.render_widget(Clear, area);
        let selected = self.row();
        if self.mode == Mode::SettingValue {
            let lines = vec![
                Line::styled(
                    format!("{}: {}", tr("Edit setting"), tr(selected.name())),
                    theme::strong(),
                ),
                Line::styled(tr(selected.help()), theme::dim()),
                Line::raw(""),
                Line::raw(self.field.text.clone()),
            ];
            f.render_widget(Paragraph::new(lines), area);
            return;
        }
        let heading = theme::tone(paint.depth, theme::Tone::Accent).add_modifier(Modifier::BOLD);
        let mut lines = vec![Line::styled(tr("Settings"), theme::strong())];
        let mut selected_line = 0;
        for (group, row) in ROWS {
            if !group.is_empty() {
                lines.push(Line::styled(tr(group), heading));
            }
            let active = *row == selected;
            if active {
                selected_line = lines.len();
            }
            let mark = if active { ">" } else { " " };
            let name = tr(row.name());
            let text = match row.value(&self.config.settings, self.config.limits.mode) {
                _ if self.config.confirm == Some(*row) => {
                    tr(row.question().unwrap_or_default()).to_owned()
                }
                Some(value) => format!("{name}: {value}"),
                None => name.to_owned(),
            };
            lines.push(Line::styled(format!("{mark} {text}"), theme::row(active)));
        }
        // The description keeps the last row; the list scrolls above it.
        let [list, help] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
        let scroll = (selected_line + 1).saturating_sub(list.height as usize);
        f.render_widget(Paragraph::new(lines).scroll((scroll as u16, 0)), list);
        f.render_widget(
            Paragraph::new(tr(selected.help())).style(theme::dim()),
            help,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_edits_text_moves_on_or_asks_first() {
        for (_, row) in ROWS {
            let before = Settings::default();
            let mut after = before.clone();
            row.advance(&mut after);
            let moved = row.value(&before, ResourceMode::Standard)
                != row.value(&after, ResourceMode::Standard);
            let kinds = [
                row.text(&mut before.clone()).is_some(),
                row.question().is_some(),
                moved,
            ];
            assert_eq!(
                kinds.iter().filter(|kind| **kind).count(),
                1,
                "{}",
                row.name()
            );
            after.validate().unwrap();
            crate::i18n::assert_translated(row.name());
            crate::i18n::assert_translated(row.help());
            row.question().map(crate::i18n::assert_translated);
        }
    }
}
