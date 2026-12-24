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
