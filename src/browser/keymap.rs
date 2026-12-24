//! The one list of keys. The help screen, the command list and the home screen are all built
//! from it, so a key cannot be advertised in one place and missing from another.
use crate::i18n::tr;
use crossterm::event::{KeyCode, KeyModifiers};
use unicode_width::UnicodeWidthStr;

/// A command list entry: its name and the key press it stands for.
pub(crate) type Command = (&'static str, KeyCode, KeyModifiers);

pub(crate) struct Binding {
    /// The keys as they are written in the help.
    pub(crate) keys: &'static str,
    /// What they do, short enough for half an 80 column screen. Empty when another row says it.
    pub(crate) help: &'static str,
    pub(crate) command: Option<Command>,
}

const NONE: KeyModifiers = KeyModifiers::NONE;
const CTRL: KeyModifiers = KeyModifiers::CONTROL;
const ALT: KeyModifiers = KeyModifiers::ALT;

macro_rules! key {
    ($keys:expr, $help:expr) => {
        Binding {
            keys: $keys,
            help: $help,
            command: None,
        }
    };
    ($keys:expr, $help:expr, $name:expr, $code:expr, $modifiers:expr) => {
        Binding {
            keys: $keys,
            help: $help,
            command: Some(($name, $code, $modifiers)),
        }
    };
}

use KeyCode::{Char, Left, Right, F};

#[rustfmt::skip]
pub(crate) const BINDINGS: &[Binding] = &[
    // Pages and tabs
    key!("Ctrl+L or o", "address or search", "Open address or search  (Ctrl+L)", Char('l'), CTRL),
    key!("Ctrl+T", "new tab", "New tab  (Ctrl+T)", Char('t'), CTRL),
    key!("Ctrl+W", "close tab", "Close tab  (Ctrl+W)", Char('w'), CTRL),
    key!("u", "reopen closed tab", "Reopen closed tab  (u)", Char('u'), NONE),
    key!("F6 Alt+1-9", "next tab / tab by number"),
    key!("F9", "restore last session", "Restore last session  (F9)", F(9), NONE),
    key!("Alt+Left/Rt", "back / forward", "Back  (Alt+Left)", Left, ALT),
    key!("", "", "Forward  (Alt+Right)", Right, ALT),
    key!("r / H", "reload / home", "Reload  (r)", Char('r'), NONE),
    key!("", "", "Home  (H)", Char('H'), NONE),
    // Reading
    key!("j/k Up/Down", "scroll a line"),
    key!("Space/PgUp", "page down / up"),
    key!("Ctrl+D/U", "half a page"),
    key!("g / G", "top / bottom"),
    key!("Left/Right", "scroll sideways"),
    key!("/ n N", "find, next, previous", "Find in page  (/)", Char('/'), NONE),
    key!("[ / ]", "prev / next heading"),
    key!("m", "main content", "Jump to main content  (m)", Char('m'), NONE),
    key!("R", "reader / full page", "Reader view  (R)", Char('R'), NONE),
    // Links
    key!("Tab/Sh+Tab", "next / previous link"),
    key!("Enter/click", "follow link, edit"),
    key!("1-9, l", "open link by number"),
    key!("L / O", "direct link / new tab", "Open link directly  (L)", Char('L'), NONE),
    // Keep and share
    key!("b / B", "add / list bookmarks", "Add bookmark  (b)", Char('b'), NONE),
    key!("", "", "Bookmarks  (B)", Char('B'), NONE),
    key!("e / x", "rename/remove bookmark"),
    key!("", "", "Export bookmarks to HTML  (W)", Char('W'), NONE),
    key!("", "", "Import bookmarks from HTML  (I)", Char('I'), NONE),
    key!("h or F4", "history", "History  (h)", Char('h'), NONE),
    key!("F7", "downloads", "Downloads  (F7)", F(7), NONE),
    key!("d / D", "save link / page file", "Save page file  (D)", Char('D'), NONE),
    key!("S", "save as Markdown", "Save page as Markdown  (S)", Char('S'), NONE),
    key!("y / Y / c", "copy address/text/link", "Copy address  (y)", Char('y'), NONE),
    key!("", "", "Copy link address  (c)", Char('c'), NONE),
    key!("", "", "Copy page text  (Y)", Char('Y'), NONE),
    key!("i / v", "images / videos", "Images in page  (i)", Char('i'), NONE),
    key!("", "", "Videos in page  (v)", Char('v'), NONE),
    key!("p / t", "play in mpv / here"),
    // Tools
    key!("f", "forms"),
    key!("F8", "page diagnostics", "Page diagnostics  (F8)", F(8), NONE),
    key!("s or F2", "settings", "Settings  (s)", Char('s'), NONE),
    key!("E / X", "Expanded now / site", "Always use Expanded for this site  (X)", Char('X'), NONE),
    key!(": or Ctrl+P", "command list"),
    key!("? or F1", "this help", "Keyboard help  (?)", Char('?'), NONE),
    key!("q or Ctrl+C", "quit", "Quit  (q)", Char('q'), NONE),
    key!("Shift+drag", "select text (mouse)"),
];

/// Cells the key names take in a help column, and the width of one column.
const KEY_CELLS: usize = 12;
const COLUMN_CELLS: usize = 39;

/// The help screen: two columns where they fit, one where they do not.
pub(crate) fn help(width: usize) -> String {
    let cells: Vec<String> = BINDINGS
        .iter()
        .filter(|binding| !binding.help.is_empty())
        .map(|binding| {
            let pad = KEY_CELLS.saturating_sub(binding.keys.width());
            format!("{}{} {}", binding.keys, " ".repeat(pad), tr(binding.help))
        })
        .collect();
    let mut text = String::from(tr("Metis keys · Esc, q, ? or F1 closes · Up/Down scroll"));
    let columns = if width >= 2 * COLUMN_CELLS { 2 } else { 1 };
    let rows = cells.len().div_ceil(columns);
    for row in 0..rows {
        text.push('\n');
        let left = &cells[row];
        text.push_str(left);
        if let Some(right) = cells.get(row + rows).filter(|_| columns == 2) {
            text.push_str(&" ".repeat(COLUMN_CELLS.saturating_sub(left.width())));
            text.push_str(right);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chrome takes four rows of a 24 row terminal.
    #[test]
    fn help_fits_an_80_by_24_terminal_without_scrolling() {
        let text = help(80);
        assert!(text.lines().count() <= 24 - 4, "{}", text.lines().count());
        assert!(text.lines().all(|line| line.width() <= 80), "{text}");
        for key in [
            "Ctrl+D/U",
            "Space",
            "F1",
            "r / H",
            "Shift",
            "R ",
            "F9 ",
            "Ctrl+P",
            "main content",
            "quit",
        ] {
            assert!(text.contains(key), "{key}");
        }
    }

    #[test]
    fn a_narrow_screen_gets_one_column() {
        assert!(help(50).lines().all(|line| line.width() <= 54));
        assert!(help(50).lines().count() > help(80).lines().count());
    }
}
