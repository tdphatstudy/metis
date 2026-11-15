//! Terminal-native brand and animation; no image protocol or patched font needed.
use crate::engine::{Page, TextRun, TextStyle};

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
pub fn home(profile: &str) -> Page {
    let text = format!("{}\n\nWelcome to Metis — {profile}\n\nBrowse the web from your terminal.\nType a website or search query above, then Enter.\n\nCtrl+L address / search    F4 history    F2 settings\nCtrl+T new tab            Ctrl+W close tab  F6 next tab\nTab select link          Enter follow      Alt+Left/Right back/forward\nF7 downloads   d save link / D save page   i images   v videos\n/ find   B bookmarks   b save bookmark   ? help",logo(false));
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let runs = lines
        .iter()
        .enumerate()
        .take(logo(false).lines().count())
        .filter(|(_, s)| !s.is_empty())
        .map(|(line, s)| TextRun {
            line,
            start: 0,
            end: s.len(),
            style: TextStyle {
                color: Some(if line % 2 == 0 { "#38bdf8" } else { "#a78bfa" }.into()),
                bold: true,
                ..Default::default()
            },
        })
        .collect();
    Page {
        version: 1,
        lines,
        runs,
        ..Default::default()
    }
}
pub fn spinner(milliseconds: u128, ascii: bool) -> &'static str {
    let frames: &[&str] = if ascii {
        &["|", "/", "-", "\\"]
    } else {
        &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
    };
    frames[(milliseconds / 100) as usize % frames.len()]
}
