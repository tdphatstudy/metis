use anyhow::{bail, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use fs2::FileExt;
use ratatui::{
    backend::Backend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
    Frame, Terminal,
};
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use unicode_width::UnicodeWidthStr;

pub fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn list(base: &Path) -> Result<Vec<String>> {
    if !base.exists() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            if let Some(name) = entry.file_name().to_str().filter(|s| valid_name(s)) {
                names.push(name.to_owned());
            }
        }
    }
    names.sort();
    Ok(names)
}

pub fn create(base: &Path, name: &str) -> Result<()> {
    if !valid_name(name) {
        bail!("Use 1–64 letters, numbers, '-' or '_' for the profile name.");
    }
    fs::create_dir_all(base)?;
    let dir = base.join(name);
    fs::create_dir(&dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

/// Where one session keeps its data.
pub struct Place {
    /// Shown next to the address.
    pub name: String,
    pub data: PathBuf,
    pub config: PathBuf,
    pub downloads: PathBuf,
}
impl Place {
    pub fn profile(base: &Path, name: &str) -> Result<Self> {
        let data = base.join(name);
        Ok(Self {
            name: name.to_owned(),
            config: crate::config::path(name)?,
            downloads: data.join("downloads"),
            data,
        })
    }
    /// A session whose data goes with `scratch`. Only what the reader saves on purpose
    /// stays, next to the profiles rather than among them.
    pub fn private(base: &Path, scratch: &crate::scratch::Scratch) -> Self {
        Self {
            name: "Private".into(),
            data: scratch.path().to_owned(),
            config: scratch.path().join("config.toml"),
            downloads: base.with_file_name("metis-private-downloads"),
        }
    }
}

/// What the picker was left with.
pub enum Choice {
    Profile(String, ProfileLock),
    Private,
    Quit,
}

pub struct ProfileLock(File);

impl Drop for ProfileLock {
    fn drop(&mut self) {
        // Explicitly release the lock even if a concurrently spawning child
        // briefly inherits a duplicate of the same open file description.
        let _ = FileExt::unlock(&self.0);
    }
}

pub fn open(base: &Path, name: &str) -> Result<ProfileLock> {
    if !valid_name(name) {
        bail!("Invalid profile name");
    }
    let dir = base.join(name);
    if !dir.is_dir() {
        bail!("Profile does not exist");
    }
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    lock.try_lock_exclusive().map_err(|_| {
        anyhow::anyhow!("Profile '{name}' is already in use. Choose another or create a new one.")
    })?;
    Ok(ProfileLock(lock))
}

fn panel(title: &str, focused: bool) -> Block<'_> {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            title,
            Style::default().add_modifier(Modifier::BOLD),
        ))
        .border_style(if focused {
            crate::chrome::accent(Color::Cyan)
        } else {
            Style::default()
        });
    if crate::chrome::ascii() {
        block.border_set(crate::config::border(true))
    } else {
        block.border_type(BorderType::Rounded)
    }
}

fn render_picker(
    frame: &mut Frame<'_>,
    names: &[String],
    selected: usize,
    creating: bool,
    name: &str,
    message: &str,
) -> usize {
    let screen = frame.area();
    if screen.height < 10 || screen.width < 24 {
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .split(screen);
        let title = if creating {
            "Create profile"
        } else {
            "Profiles"
        };
        let title = if screen.width >= 24 {
            format!("METIS / {title}")
        } else {
            title.into()
        };
        frame.render_widget(
            Paragraph::new(title).style(Style::default().add_modifier(Modifier::BOLD)),
            rows[0],
        );
        if creating {
            let tail = crate::input::tail(name, screen.width.saturating_sub(7) as usize);
            frame.render_widget(Paragraph::new(format!("Name: {tail}")), rows[1]);
            if rows[1].height > 0 && screen.width > 6 {
                frame.set_cursor_position((
                    (rows[1].x + 6 + tail.width() as u16).min(screen.right().saturating_sub(1)),
                    rows[1].y,
                ));
            }
            frame.render_widget(Paragraph::new("Enter:create Esc:back"), rows[2]);
        } else {
            let selected = names
                .get(selected)
                .map_or("+ Create profile", String::as_str);
            frame.render_widget(Paragraph::new(format!("> {selected}")), rows[1]);
            frame.render_widget(Paragraph::new("Enter:open n:new q:quit"), rows[2]);
        }
        frame.render_widget(Paragraph::new(message).wrap(Wrap { trim: false }), rows[3]);
        return 1;
    }

    let width = screen.width.min(76);
    let margin = u16::from(screen.height >= 24);
    let area = Rect {
        x: screen.x + (screen.width - width) / 2,
        y: screen.y + margin,
        width,
        height: screen.height.saturating_sub(margin * 2),
    };
    let brand_height = if area.width >= 54 && area.height >= 24 {
        8
    } else if area.height >= 16 {
        3
    } else {
        1
    };
    let action_height = if creating || area.width < 60 { 4 } else { 3 };
    let message_height = if message.is_empty() { 1 } else { 2 };
    // The list is as tall as its entries, so the actions sit right under it.
    let list_height = u16::try_from(names.len() + 3)
        .unwrap_or(u16::MAX)
        .min(
            area.height
                .saturating_sub(brand_height + action_height + message_height),
        )
        .max(3);
    let rows = Layout::vertical([
        Constraint::Length(brand_height),
        Constraint::Length(list_height),
        Constraint::Length(action_height),
        Constraint::Length(message_height),
        Constraint::Min(0),
    ])
    .split(area);
    if brand_height == 1 {
        frame.render_widget(
            Paragraph::new(crate::chrome::logo(true))
                .centered()
                .style(Style::default().add_modifier(Modifier::BOLD)),
            rows[0],
        );
    } else {
        frame.render_widget(
            Paragraph::new(crate::chrome::brand(brand_height < 8)).centered(),
            rows[0],
        );
    }

    let height = rows[1].height.saturating_sub(2) as usize;
    let active = if creating { names.len() } else { selected };
    let offset = active.saturating_sub(height.saturating_sub(1));
    let available = rows[1].width.saturating_sub(5) as usize;
    let lines: Vec<_> = names
        .iter()
        .map(String::as_str)
        .chain(std::iter::once("+ Create profile"))
        .enumerate()
        .skip(offset)
        .take(height)
        .map(|(index, value)| {
            let clipped = if value.len() > available {
                format!("{}~", &value[..available.saturating_sub(1)])
            } else {
                value.to_owned()
            };
            Line::styled(
                format!("{} {clipped}", if index == active { ">" } else { " " }),
                if index == active {
                    Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED)
                } else {
                    Style::default()
                },
            )
        })
        .collect();
    frame.render_widget(
        Paragraph::new(lines).block(panel(
            &format!("Profiles | {} saved", names.len()),
            !creating,
        )),
        rows[1],
    );

    let inner = rows[2].inner(ratatui::layout::Margin::new(1, 1));
    let tail = crate::input::tail(name, inner.width.saturating_sub(7) as usize);
    let text = if creating {
        format!(
            "Name: {tail}\n{}",
            if inner.width >= 48 {
                "Enter creates and opens | Esc cancels"
            } else {
                "Enter creates | Esc cancels"
            }
        )
    } else if inner.width >= 58 {
        "Up/Down select | Enter opens | n creates | p private | q quits".into()
    } else {
        "Up/Down select | Enter opens\nn creates | p private | q quits".into()
    };
    frame.render_widget(
        Paragraph::new(text).block(panel(
            if creating {
                "Create profile"
            } else {
                "Actions"
            },
            creating,
        )),
        rows[2],
    );
    if creating && inner.height > 0 && inner.width > 6 {
        frame.set_cursor_position((
            (inner.x + 6 + tail.width() as u16).min(inner.right().saturating_sub(1)),
            inner.y,
        ));
    }
    frame.render_widget(
        Paragraph::new(message)
            .style(crate::chrome::accent(Color::Red))
            .wrap(Wrap { trim: false }),
        rows[3],
    );
    height.max(1)
}

pub fn choose<B: Backend<Error = std::io::Error>>(
    terminal: &mut Terminal<B>,
    base: &Path,
) -> Result<Choice> {
    let mut names = list(base)?;
    let mut selected = 0usize;
    let mut creating = names.is_empty();
    let mut name = String::new();
    let mut message = String::new();
    // Install the input/SIGWINCH reader before publishing the first frame.
    // A resize immediately after that frame must not precede its registration.
    let _ = event::poll(std::time::Duration::ZERO)?;
    loop {
        if crate::signals::received().is_some() {
            return Ok(Choice::Quit);
        }
        let mut visible_rows = 1;
        terminal.draw(|f| {
            visible_rows = render_picker(f, &names, selected, creating, &name, &message);
        })?;
        // Poll instead of blocking so a resize whose SIGWINCH never arrives (a sandbox or
        // multiplexer that does not forward it) still redraws at the new size.
        if !event::poll(std::time::Duration::from_millis(250))? {
            continue;
        }
        let event = event::read()?;
        if let Event::Paste(text) = &event {
            if creating {
                crate::input::append(&mut name, text, 64);
            }
            continue;
        }
        if let Event::Key(key) = event {
            if key.kind == KeyEventKind::Release {
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                return Ok(Choice::Quit);
            }
            if creating {
                match key.code {
                    KeyCode::Esc => {
                        creating = false;
                        message.clear();
                    }
                    KeyCode::Backspace => {
                        crate::input::backspace(&mut name);
                    }
                    KeyCode::Char(c) => {
                        crate::input::append(&mut name, c.encode_utf8(&mut [0; 4]), 64);
                    }
                    KeyCode::Enter => match create(base, &name).and_then(|()| open(base, &name)) {
                        Ok(lock) => return Ok(Choice::Profile(name, lock)),
                        Err(e) => {
                            message = format!("{e}");
                            names = list(base)?;
                        }
                    },
                    _ => {}
                }
            } else {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(Choice::Quit),
                    KeyCode::Up | KeyCode::Char('k') => selected = selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(names.len())
                    }
                    KeyCode::Char('p') => return Ok(Choice::Private),
                    KeyCode::Home => selected = 0,
                    KeyCode::End => selected = names.len(),
                    KeyCode::PageUp => selected = selected.saturating_sub(visible_rows),
                    KeyCode::PageDown => selected = (selected + visible_rows).min(names.len()),
                    KeyCode::Char('n') => {
                        creating = true;
                        name.clear();
                        message.clear();
                    }
                    KeyCode::Enter if selected == names.len() => {
                        creating = true;
                        name.clear();
                        message.clear();
                    }
                    KeyCode::Enter => match open(base, &names[selected]) {
                        Ok(lock) => return Ok(Choice::Profile(names[selected].clone(), lock)),
                        Err(e) => message = e.to_string(),
                    },
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_releases_lock_with_inherited_file_description() {
        let base = std::env::temp_dir().join(format!("metis-lock-guard-{}", std::process::id()));
        create(&base, "work").unwrap();
        let lock = open(&base, "work").unwrap();
        let inherited = lock.0.try_clone().unwrap();
        assert!(open(&base, "work").is_err());
        drop(lock);
        let reopened = open(&base, "work").unwrap();
        drop(reopened);
        drop(inherited);
        std::fs::remove_dir_all(base).unwrap();
    }
}
