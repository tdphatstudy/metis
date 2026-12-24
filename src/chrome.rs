//! Terminal-native brand and animation; no image protocol or patched font needed.
use crate::engine::{Page, TextRun, TextStyle};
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
pub fn home(profile: &str) -> Page {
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
        format!("{welcome}\n{prompt}\n{mark}\nCtrl+L Address    F4 History\nF2 Settings      F7 Downloads\nCtrl+T New tab   F6 Next tab\nCtrl+W Close tab\nTab Select      Enter Follow\nAlt+Left/Right Back/forward\ni Images        v Videos\nd / D Save link / page\n/ Find   B Bookmarks   ? Help")
    } else {
        format!("{mark}\n\n{welcome}\n\nType a website or search query,\nthen press Enter.\n\nCtrl+L Address / search   : Commands\nF4 History       F2 Settings\nCtrl+T New tab   Ctrl+W Close   F6 Next\nTab Select link  Enter Follow link\nAlt+Left / Right Back / forward\nF7 Downloads     d / D Save link / page\ni / v Image / video preview\n/ Find   B Bookmarks   ? Help")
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
    Page {
        version: 1,
        title: "Metis home".into(),
        lines,
        runs,
        ..Default::default()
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
