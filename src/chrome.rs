//! Terminal-native brand and animation; no image protocol or patched font needed.
use crate::engine::{Link, Page, TextRun, TextStyle};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
};
use unicode_width::UnicodeWidthStr;

pub fn ascii() -> bool {
    std::env::var("TERM").is_ok_and(|s| s == "linux" || s == "dumb" || s.starts_with("vt"))
}
pub fn logo(compact: bool) -> &'static str {
    if compact {
        return if ascii() {
            "M E T I S"
        } else {
            "◆ M E T I S"
        };
    }
    if ascii() {
        "  __  __ _____ _____ ___ ____\n |  \\/  | ____|_   _|_ _/ ___|\n | |\\/| |  _|   | |  | |\\___ \\\n | |  | | |___  | |  | | ___) |\n |_|  |_|_____| |_| |___|____/"
    } else {
        "  ███╗   ███╗███████╗████████╗██╗███████╗\n  ████╗ ████║██╔════╝╚══██╔══╝██║██╔════╝\n  ██╔████╔██║█████╗     ██║   ██║███████╗\n  ██║╚██╔╝██║██╔══╝     ██║   ██║╚════██║\n  ██║ ╚═╝ ██║███████╗   ██║   ██║███████║\n  ╚═╝     ╚═╝╚══════╝   ╚═╝   ╚═╝╚══════╝"
    }
}
pub fn accent(color: Color) -> Style {
    let style = Style::default();
    crate::terminal::Depth::detect()
        .color(color)
        .map_or(style, |color| style.fg(color))
}
pub fn brand(compact: bool) -> Text<'static> {
    let logo = logo(compact);
    let width = logo.lines().map(UnicodeWidthStr::width).max().unwrap_or(0);
    let mut lines: Vec<_> = logo
        .lines()
        .enumerate()
        .map(|(index, line)| {
            Line::from(Span::styled(
                format!("{line}{}", " ".repeat(width - line.width())),
                accent(if index % 2 == 0 {
                    Color::Rgb(2, 132, 199)
                } else {
                    Color::Rgb(124, 58, 237)
                })
                .add_modifier(Modifier::BOLD),
            ))
        })
        .collect();
    lines.push(Line::default());
    lines.push(Line::styled(
        "METIS / TERMINAL WEB",
        Style::default().add_modifier(Modifier::BOLD),
    ));
    Text::from(lines)
}
/// Saved pages listed on the home screen.
const HOME_BOOKMARKS: usize = 5;

/// The home screen. `saved` are bookmarks as address and name.
pub fn home(profile: &str, saved: &[(String, String)]) -> Page {
    let (width, height) = crossterm::terminal::size().unwrap_or((80, 30));
    let compact = width < 54 || height < 24;
    let mark = logo(compact);
    let welcome = format!(
        "Welcome to Metis {} {profile}",
        if ascii() { "-" } else { "—" }
    );
    let text = if compact {
        let prompt = if width < 34 {
            "URL / search, then Enter"
        } else {
            "Type website / search, then Enter."
        };
        format!("{welcome}\n{prompt}\n{mark}\n? Help      : Commands\nEsc         Page keys\nCtrl+L      Address\nCtrl+T      New tab\nF4 History  F2 Settings\nF7 Downloads")
    } else {
        format!("{mark}\n\n{welcome}\n\nType a website or search query, then press Enter.\n\n?  All keys          :  Command list\nEsc  Page keys       Ctrl+L  Address\nCtrl+T  New tab      F4  History\nF2  Settings         F7  Downloads")
    };
    let text = if crate::i18n::vietnamese() {
        vietnamese_home(compact, profile, mark)
    } else {
        text
    };
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let logo_start = if compact { 2 } else { 0 };
    let runs = lines
        .iter()
        .enumerate()
        .skip(logo_start)
        .take(mark.lines().count())
        .filter(|(_, s)| !s.is_empty())
        .map(|(line, s)| TextRun {
            line,
            start: 0,
            end: s.len(),
            style: TextStyle {
                color: Some(if line % 2 == 0 { "#0284c7" } else { "#7c3aed" }.into()),
                bold: true,
                ..Default::default()
            },
        })
        .collect();
    let mut page = Page {
        version: 1,
        title: "Metis home".into(),
        lines,
        runs,
        ..Default::default()
    };
    // Under the key list, as far as the screen has room: Esc, then Tab and Enter opens one.
    let room = usize::from(height)
        .saturating_sub(page.lines.len() + 6)
        .min(HOME_BOOKMARKS);
    if room > 0 && !saved.is_empty() {
        page.lines.push(String::new());
        page.lines.push(if crate::i18n::vietnamese() {
            "Dấu trang".into()
        } else {
            "Bookmarks".into()
        });
        for (url, name) in saved.iter().take(room) {
            page.links.push(Link {
                target: url.clone(),
                line: page.lines.len(),
                form: None,
                node_id: None,
                click_only: false,
                download: None,
                video: None,
            });
            let name = if name.is_empty() { url } else { name };
            page.lines
                .push(format!("[{}] {}", page.links.len(), crate::clean(name)));
        }
    }
    page
}
fn vietnamese_home(compact: bool, profile: &str, mark: &str) -> String {
    let welcome = format!(
        "Chào mừng đến Metis {} {profile}",
        if ascii() { "-" } else { "—" }
    );
    if compact {
        format!("{welcome}\nGõ URL hoặc từ khoá, Enter.\n{mark}\n? Trợ giúp  : Lệnh\nEsc         Phím trang\nCtrl+L      Địa chỉ\nCtrl+T      Tab mới\nF4 Lịch sử  F2 Cài đặt\nF7 Tệp tải về")
    } else {
        format!("{mark}\n\n{welcome}\n\nGõ địa chỉ web hoặc từ khoá rồi nhấn Enter.\n\n?  Mọi phím tắt      :  Danh sách lệnh\nEsc  Phím trên trang  Ctrl+L  Địa chỉ\nCtrl+T  Tab mới      F4  Lịch sử\nF2  Cài đặt          F7  Tệp tải về")
    }
}
pub fn spinner(milliseconds: u128, ascii: bool) -> &'static str {
    let frames: &[&str] = if ascii {
        &[" | [=..]", " / [.=.]", " - [..=]", " \\ [.=.]"]
    } else {
        &[
            " ⠋ ▰▱▱",
            " ⠙ ▰▱▱",
            " ⠹ ▱▰▱",
            " ⠸ ▱▰▱",
            " ⠼ ▱▱▰",
            " ⠴ ▱▱▰",
            " ⠦ ▱▰▱",
            " ⠧ ▱▰▱",
            " ⠇ ▰▱▱",
            " ⠏ ▰▱▱",
        ]
    };
    frames[(milliseconds / 100) as usize % frames.len()]
}
