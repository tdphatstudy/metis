//! The few styles Metis draws its own chrome with. Page content keeps the site's colors.
use crate::config::Theme;
use ratatui::style::{Color, Modifier, Style};

/// The background and text of the whole screen.
pub(super) fn base(theme: Theme) -> Style {
    match theme {
        Theme::Dark => Style::default().fg(Color::White).bg(Color::Black),
        Theme::Light => Style::default().fg(Color::Black).bg(Color::White),
        _ => Style::default(),
    }
}
/// The row or tab the next key acts on.
pub(super) fn selected() -> Style {
    Style::default().add_modifier(Modifier::REVERSED)
}
/// Secondary information: hints, positions, scroll markers.
pub(super) fn dim() -> Style {
    Style::default().add_modifier(Modifier::DIM)
}
pub(super) fn strong() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}
/// A list row, highlighted when it is the selected one.
pub(super) fn row(active: bool) -> Style {
    if active {
        selected()
    } else {
        Style::default()
    }
}
/// What a colored word in the chrome means. Without color the text alone carries it.
#[derive(Clone, Copy)]
pub(super) enum Tone {
    Accent,
    Success,
    Warning,
    Error,
}
pub(super) fn tone(depth: crate::terminal::Depth, tone: Tone) -> Style {
    let color = match tone {
        Tone::Accent => Color::Rgb(2, 132, 199),
        Tone::Success => Color::Rgb(22, 163, 74),
        Tone::Warning => Color::Rgb(202, 138, 4),
        Tone::Error => Color::Rgb(220, 38, 38),
    };
    depth
        .color(color)
        .map_or_else(Style::default, |color| Style::default().fg(color))
}
/// The tone of a status line, from the words Metis itself writes.
pub(super) fn status_tone(status: &str) -> Option<Tone> {
    let starts = |words: &[&str]| words.iter().any(|word| status.starts_with(word));
    if starts(&[
        "Unable",
        "Cannot",
        "The page renderer",
        "Renderer",
        "Invalid",
    ]) {
        Some(Tone::Error)
    } else if starts(&["Page is still", "Styles cut", "Maximum", "Form blocked"])
        || status.contains("warning")
    {
        Some(Tone::Warning)
    } else if starts(&[
        "Saved",
        "Bookmark",
        "Settings saved",
        "Address copied",
        "Cookies cleared",
    ]) {
        Some(Tone::Success)
    } else {
        None
    }
}
