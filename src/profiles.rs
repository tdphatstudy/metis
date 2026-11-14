use anyhow::{bail, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use fs2::FileExt;
use ratatui::{
    backend::Backend,
    layout::{Constraint, Layout},
    widgets::{Block, Borders, Paragraph},
    Terminal,
};
use std::{
    fs::{self, File, OpenOptions},
    os::unix::fs::PermissionsExt,
    path::Path,
};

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

pub fn choose<B: Backend<Error = std::io::Error>>(
    terminal: &mut Terminal<B>,
    base: &Path,
) -> Result<Option<(String, ProfileLock)>> {
    let mut names = list(base)?;
    let mut selected = 0usize;
    let mut creating = names.is_empty();
    let mut name = String::new();
    let mut message = String::new();
    loop {
        terminal.draw(|f| {
            let rows = Layout::vertical([
                Constraint::Length(9),
                Constraint::Min(1),
                Constraint::Length(4),
                Constraint::Length(2),
            ])
            .split(f.area());
            f.render_widget(
                Paragraph::new(format!(
                    "{}\nChoose a profile to start browsing. Each profile keeps its own data.",
                    crate::chrome::logo(f.area().width < 55)
                )),
                rows[0],
            );
            let height = rows[1].height.saturating_sub(2) as usize;
            let offset = selected.saturating_sub(height.saturating_sub(1));
            let items = names
                .iter()
                .map(|s| s.as_str())
                .chain(std::iter::once("+ Create profile"));
            let text = items
                .enumerate()
                .skip(offset)
                .take(height)
                .map(|(i, s)| format!("{} {}", if i == selected { ">" } else { " " }, s))
                .collect::<Vec<_>>()
                .join("\n");
            f.render_widget(
                Paragraph::new(text).block(
                    Block::default()
                        .border_set(crate::config::border(false))
                        .borders(Borders::ALL)
                        .title("Profiles"),
                ),
                rows[1],
            );
            f.render_widget(
                Paragraph::new(if creating {
                    format!("Name: {name}\nEnter creates and opens | Esc cancels")
                } else {
                    "Up/Down or j/k select | Enter opens | n creates | q quits".into()
                })
                .block(
                    Block::default()
                        .border_set(crate::config::border(false))
                        .borders(Borders::ALL)
                        .title(if creating {
                            "Create profile"
                        } else {
                            "Actions"
                        }),
                ),
                rows[2],
            );
            f.render_widget(Paragraph::new(message.as_str()), rows[3]);
        })?;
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
                return Ok(None);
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
                        Ok(lock) => return Ok(Some((name, lock))),
                        Err(e) => {
                            message = format!("{e}");
                            names = list(base)?;
                        }
                    },
                    _ => {}
                }
            } else {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(None),
                    KeyCode::Up | KeyCode::Char('k') => selected = selected.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => {
                        selected = (selected + 1).min(names.len())
                    }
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
                        Ok(lock) => return Ok(Some((names[selected].clone(), lock))),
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
