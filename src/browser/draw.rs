//! One frame: the tab strip, the address row, the page (or a browser view over it) and two
//! rows of hints and status.
use super::browse::DROPPED_TYPING;
use super::keymap;
use super::*;
use crate::i18n::tr;
use ratatui::{layout::Rect, Frame};
use unicode_width::UnicodeWidthStr;

/// Screen rows the chrome takes: tabs, address and the two footer rows.
pub(super) const CHROME_ROWS: u16 = 4;

/// What every part of one frame needs.
pub(super) struct Paint {
    base: Style,
    pub(super) depth: crate::terminal::Depth,
    pub(super) ascii: bool,
    pub(super) spinner: &'static str,
    /// The pictures of this frame, if the terminal can show them with real pixels.
    pub(super) pictures: std::cell::RefCell<Vec<crate::graphics::Picture>>,
}

impl<'a> App<'a> {
    pub(super) fn draw<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<(Rect, Viewport)> {
        let download_rows = self.downloads.handle.snapshot();
        self.downloads.selected = self
            .downloads
            .selected
            .min(download_rows.len().saturating_sub(1));
        let mut page_area = Rect::default();
        let mut viewport = Viewport::default();
        if self.tabs.list[self.tabs.active].horizontal > 0 {
            self.tabs.list[self.tabs.active].clamp_horizontal(terminal.size()?.width);
        }
        let t = &self.tabs.list[self.tabs.active];
        let title = if t.loading.is_some() {
            "Loading"
        } else {
            &t.page.title
        };
        crate::terminal::set_title(&view::window_title(title, &t.url));
        let ascii = self.config.settings.ascii_borders || crate::chrome::ascii();
        let monochrome = self.config.settings.theme == crate::config::Theme::Monochrome
            || std::env::var_os("NO_COLOR").is_some();
        let paint = Paint {
            base: theme::base(self.config.settings.theme),
            depth: if monochrome {
                crate::terminal::Depth::Mono
            } else {
                self.depth
            },
            ascii,
            spinner: crate::chrome::spinner(self.animation_clock.elapsed().as_millis(), ascii),
            pictures: Default::default(),
        };
        // A Sixel picture that goes away takes the text with it, which is then drawn again.
        while {
            let pictures = self.draw_frame(
                terminal,
                &paint,
                &download_rows,
                &mut page_area,
                &mut viewport,
            )?;
            crate::graphics::show(pictures)? == crate::graphics::Outcome::Redraw
        } {
            // As after mpv: nothing drawn so far is on the screen any more.
            terminal.swap_buffers();
        }
        self.tabs.list[self.tabs.active].scroll = viewport.scroll;
        Ok((page_area, viewport))
    }

    fn draw_frame<B: Backend<Error = std::io::Error>>(
        &self,
        terminal: &mut Terminal<B>,
        paint: &Paint,
        download_rows: &[crate::downloads::Download],
        page_area: &mut Rect,
        viewport: &mut Viewport,
    ) -> Result<Vec<crate::graphics::Picture>> {
        let t = &self.tabs.list[self.tabs.active];
        let mut pictures = Vec::new();
        terminal.draw(|f| {
            f.render_widget(Block::default().style(paint.base), f.area());
            let [tabs, address, page, footer] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Min(1),
                Constraint::Length(2),
            ])
            .areas(f.area());
            *page_area = page;
            *viewport = t.viewport((page.width, page.height));
            self.draw_tabs(f, tabs, paint);
            self.draw_address(f, address, paint);
            self.draw_page(f, page, viewport, paint);
            self.draw_view(f, page, paint, download_rows);
            self.draw_footer(f, footer, viewport, paint, download_rows);
            pictures = paint
                .pictures
                .take()
                .into_iter()
                .filter_map(|picture| picture.settle(f.buffer_mut(), paint.base))
                .collect();
        })?;
        Ok(pictures)
    }

    fn draw_tabs(&self, f: &mut Frame, area: Rect, paint: &Paint) {
        let strip = view::tab_strip(
            &tab_labels(&self.tabs.list, self.tabs.active, paint.spinner),
            self.tabs.active,
            area.width as usize,
        );
        let mut header: Vec<Span> = Vec::new();
        if strip.more_left {
            header.push(Span::styled("‹ ", theme::dim()));
        }
        for (n, slot) in strip.slots.iter().enumerate() {
            if n > 0 {
                header.push(Span::raw(" "));
            }
            let style = if slot.index == self.tabs.active {
                theme::selected().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            header.push(Span::styled(clean(&slot.text), style));
        }
        if strip.more_right {
            header.push(Span::styled(" ›", theme::dim()));
        }
        f.render_widget(Paragraph::new(Line::from(header)), area);
    }

    /// One row: profile, address or the address being typed, and what Enter or Ctrl+L does.
    fn draw_address(&self, f: &mut Frame, area: Rect, paint: &Paint) {
        let t = &self.tabs.list[self.tabs.active];
        let editing = self.mode == Mode::Address;
        let arrow = if paint.ascii { ">" } else { "›" };
        let expanded = !self.config.capacity_label.is_empty()
            || t.document_budget
                .is_some_and(|(mode, _)| mode == crate::limits::ResourceMode::Expanded);
        let prefix = if !expanded {
            format!("{} {arrow} ", self.profile)
        } else {
            format!("{} · Expanded {arrow} ", self.profile)
        };
        let hint = if editing {
            "Address — Enter opens"
        } else if t.loading.is_some() {
            "Opening page"
        } else {
            "Ctrl+L address"
        };
        let width = area.width as usize;
        let prefix_cells = prefix.width().min(width);
        // A narrow screen keeps the address and drops the hint.
        let hint_cells = if width >= prefix_cells + tr(hint).width() + 24 {
            tr(hint).width()
        } else {
            0
        };
        let cells = width.saturating_sub(prefix_cells + hint_cells + 1);
        let (address, caret) = if editing && !self.field.selected {
            crate::input::window(&self.field.text, self.field.caret, cells)
        } else if editing {
            let shown = crate::input::tail(&self.field.text, cells);
            (shown, shown.width())
        } else {
            (t.url.as_str(), 0)
        };
        f.render_widget(
            Paragraph::new(prefix.as_str())
                .style(theme::tone(paint.depth, theme::Tone::Accent).add_modifier(Modifier::BOLD)),
            Rect {
                width: prefix_cells as u16,
                ..area
            },
        );
        let field = Rect {
            x: area.x + prefix_cells as u16,
            width: cells as u16,
            ..area
        };
        let style = if editing && self.field.selected {
            theme::selected()
        } else {
            Style::default()
        };
        let mut shown = Vec::new();
        if !editing && view::insecure(&t.url) {
            shown.push(Span::styled(
                format!("{} ", tr("Not secure")),
                theme::tone(paint.depth, theme::Tone::Warning),
            ));
        }
        shown.push(Span::styled(clean(address), style));
        f.render_widget(Paragraph::new(Line::from(shown)), field);
        if hint_cells > 0 {
            f.render_widget(
                Paragraph::new(tr(hint)).style(theme::dim()),
                Rect {
                    x: area.right() - hint_cells as u16,
                    width: hint_cells as u16,
                    ..area
                },
            );
        }
        if editing && cells > 0 {
            f.set_cursor_position((field.x + (caret as u16).min(field.width), area.y));
        }
    }

    fn draw_page(&self, f: &mut Frame, area: Rect, viewport: &Viewport, paint: &Paint) {
        let t = &self.tabs.list[self.tabs.active];
        if t.loading.is_some() && !t.provisional {
            // The old document still backs a possible attachment rollback.
            // Do not paint it under a different address.
            let host = url::Url::parse(&t.url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned));
            let label = format!("Opening {}", host.as_deref().unwrap_or("page"));
            let center = Rect {
                y: area.y + area.height / 2,
                height: area.height.min(1),
                ..area
            };
            f.render_widget(
                Paragraph::new(label)
                    .centered()
                    .style(paint.base.add_modifier(Modifier::BOLD)),
                center,
            );
            return;
        }
        if t.failed {
            // Metis wrote this text, so it wraps to whatever width the terminal has now.
            let text = t.page.lines.join("\n");
            f.render_widget(
                NativeNotice {
                    text: &text,
                    base: paint.base,
                    scroll: 0,
                },
                area,
            );
            return;
        }
        // Paint in RGB first. Only the finished cell knows both its text and its
        // backdrop, so reduction to the terminal palette happens afterwards.
        let depth = if paint.depth == crate::terminal::Depth::Mono {
            paint.depth
        } else {
            crate::terminal::Depth::TrueColor
        };
        let mut canvas = Style::default();
        let (canvas_fg, canvas_bg) = canvas_colors(&t.page);
        if let Some(c) = canvas_fg.and_then(|c| depth.color(c)) {
            canvas = canvas.fg(c);
        }
        if let Some(c) = canvas_bg.and_then(|c| depth.color(c)) {
            canvas = canvas.bg(c);
        }
        f.render_widget(Block::default().style(canvas), area);
        let mut foreground = canvas;
        foreground.bg = None;
        let reading = self.mode == Mode::Browse && t.image.is_none();
        let regions = viewport.regions();
        for part in regions {
            if part.window.is_some() {
                // The page rests while the window over it is open.
                let dim = Style::default().add_modifier(Modifier::DIM);
                f.buffer_mut().set_style(area, dim);
            }
            let (region, scroll, horizontal) = (on_screen(area, part), part.start, part.from(t));
            if region.is_empty() {
                continue;
            }
            if part.window.is_some() {
                f.render_widget(Clear, region);
                f.render_widget(Block::default().style(canvas), region);
            }
            f.render_widget(
                crate::page_background::Backgrounds {
                    paints: &t.page.backgrounds,
                    scroll,
                    horizontal,
                    depth,
                },
                region,
            );
            f.render_widget(
                Paragraph::new(visible_lines(
                    &t.page,
                    scroll,
                    region.height as usize,
                    depth,
                    if reading {
                        view::marker(&t.page, t.link)
                    } else {
                        None
                    },
                    if reading { t.search.query.as_str() } else { "" },
                ))
                .style(foreground)
                .scroll((0, horizontal as u16)),
                region,
            );
            f.render_widget(
                crate::page_background::Borders {
                    paints: &t.page.borders,
                    scroll,
                    horizontal,
                    depth,
                    ascii: paint.ascii,
                },
                region,
            );
        }
        paint.depth.settle(f.buffer_mut(), area);
        for part in regions {
            let region = on_screen(area, part);
            if !region.is_empty() && t.image.is_none() && t.video.is_none() {
                let from = (part.start, part.from(t));
                self.draw_pictures(f.buffer_mut(), region, from, canvas_bg, paint);
            }
        }
        if let Some(frame) = &t.image {
            let label = format!(
                "Image preview · {} × {} · D saves image",
                frame.original_width, frame.original_height
            );
            draw_media(f, area, &label, 1, frame, paint);
        }
        if let Some(video) = &t.video {
            draw_media(f, area, &video.label(), 2, &video.frame(), paint);
        }
        if t.image.is_none()
            && self.mode == Mode::Browse
            && !t.url.is_empty()
            && t.page.lines.iter().all(|line| line.trim().is_empty())
        {
            f.render_widget(
                NativeNotice {
                    text: &empty_page_notice(&t.page),
                    base: paint.base,
                    scroll: 0,
                },
                area,
            );
        }
    }

    /// The browser view that covers the page in the current mode, if any.
    fn draw_view(
        &self,
        f: &mut Frame,
        area: Rect,
        paint: &Paint,
        downloads: &[crate::downloads::Download],
    ) {
        let t = &self.tabs.list[self.tabs.active];
        match self.mode {
            Mode::Address if !self.suggest.items.is_empty() => {
                self.draw_suggestions(f, area, paint)
            }
            Mode::Diagnostics => self.draw_diagnostics(f, area, paint),
            Mode::Help => f.render_widget(
                NativeNotice {
                    text: &keymap::help(area.width as usize),
                    base: paint.base,
                    scroll: self.panels.help_scroll,
                },
                area,
            ),
            Mode::Images => {
                draw_references(
                    f,
                    area,
                    "Images in this page · Up/Down select · Enter preview · Esc back",
                    t.page.images.iter().map(|i| (&i.label, &i.target)),
                    self.panels.image_selected,
                    (
                        "Inline image",
                        "No image references in the current document",
                    ),
                );
            }
            Mode::Videos => {
                draw_references(
                    f,
                    area,
                    "Videos in this page · Up/Down select · Enter preview · p mpv · t here · Esc back",
                    t.page.videos.iter().map(|v| (&v.label, &v.target)),
                    self.panels.video_selected,
                    (
                        "Unsupported inline video",
                        "No video references in the current document",
                    ),
                );
            }
            Mode::VideoView => {
                f.render_widget(Clear, area);
                if self.preview.loading {
                    let text = format!("Loading video… {}\nEsc returns", paint.spinner);
                    f.render_widget(Paragraph::new(text), area);
                } else if let Some(video) = &self.preview.video {
                    draw_media(f, area, &video.label(), 2, &video.frame(), paint);
                }
            }
            Mode::ImageView => {
                f.render_widget(Clear, area);
                if self.preview.loading {
                    let text = format!("Loading image… {}\nEsc returns", paint.spinner);
                    f.render_widget(Paragraph::new(text), area);
                } else if let Some(frame) = &self.preview.frame {
                    let label = format!(
                        "Image preview · {} × {} · Esc returns to images",
                        frame.original_width, frame.original_height
                    );
                    draw_media(f, area, &label, 1, frame, paint);
                }
            }
            Mode::Downloads => self.draw_downloads(f, area, paint, downloads),
            Mode::History => {
                f.render_widget(Clear, area);
                f.render_widget(
                    Paragraph::new(
                        self.panels
                            .history
                            .lines(area.height as usize, area.width as usize),
                    ),
                    area,
                );
                if area.width > 9 && area.height > 1 {
                    let tail = crate::input::tail(
                        &self.panels.history.filter,
                        area.width.saturating_sub(9) as usize,
                    );
                    f.set_cursor_position((area.x + 8 + tail.width() as u16, area.y + 1));
                }
            }
            Mode::Form => t.editor.draw(f, area, &t.page.forms),
            Mode::Settings | Mode::SettingValue => self.draw_settings(f, area, paint),
            Mode::Upload => self.draw_upload(f, area),
            Mode::SignIn => self.draw_sign_in(f, area, paint),
            Mode::Palette => self.draw_palette(f, area),
            _ => {}
        }
    }

    fn draw_suggestions(&self, f: &mut Frame, area: Rect, paint: &Paint) {
        let area = Rect {
            height: (self.suggest.items.len() as u16 + 2).min(area.height),
            ..area
        };
        let rows: Vec<_> = self
            .suggest
            .items
            .iter()
            .enumerate()
            .map(|(i, (label, _))| {
                let active = self.suggest.selected == Some(i);
                let mark = if active { ">" } else { " " };
                Line::from(Span::styled(format!("{mark} {label}"), theme::row(active)))
            })
            .collect();
        f.render_widget(Clear, area);
        f.render_widget(
            Paragraph::new(rows).style(paint.base).block(
                Block::default()
                    .border_set(crate::config::border(paint.ascii))
                    .borders(Borders::ALL)
                    .title("Suggestions · Up/Down select · Enter opens"),
            ),
            area,
        );
    }

    fn draw_diagnostics(&self, f: &mut Frame, area: Rect, paint: &Paint) {
        let t = &self.tabs.list[self.tabs.active];
        let text = if t.loading.is_some() {
            "Page diagnostics\nWaiting for the new page. Esc returns".to_owned()
        } else {
            let (mode, resource_bytes) = t
                .document_budget
                .unwrap_or((self.config.limits.mode, self.config.limits.resource_bytes));
            let mut lines = vec![
                "Page diagnostics".to_string(),
                t.url.clone(),
                format!(
                    "{} · {} · {}",
                    plural(t.page.lines.len(), "visible line"),
                    plural(t.page.links.len(), "link"),
                    plural(t.page.resources.len(), "resource reference")
                ),
                format!(
                    "Resource mode: {} · script/style budget {} bytes",
                    mode, resource_bytes
                ),
                "Esc returns · Up/Down scroll".into(),
                String::new(),
            ];
            lines.extend(
                t.page
                    .warnings
                    .iter()
                    .enumerate()
                    .map(|(i, w)| format!("{}. {w}", i + 1)),
            );
            if t.page.warnings.is_empty() {
                lines.push("No document warnings".into());
            }
            if !t.page.console.is_empty() {
                lines.push(String::new());
                lines.push("Console".into());
                lines.extend(t.page.console.iter().cloned());
            }
            lines.join("\n")
        };
        f.render_widget(
            NativeNotice {
                text: &text,
                base: paint.base,
                scroll: if t.loading.is_some() {
                    0
                } else {
                    self.panels.diagnostic_scroll
                },
            },
            area,
        );
    }

    fn draw_downloads(
        &self,
        f: &mut Frame,
        area: Rect,
        paint: &Paint,
        jobs: &[crate::downloads::Download],
    ) {
        f.render_widget(Clear, area);
        let folder = home_relative(&self.downloads.handle.directory().display().to_string());
        let width = (area.width as usize).max(1);
        // A long folder wraps instead of losing its end, which names the profile.
        let header = Paragraph::new(vec![
            Line::from("Downloads · F7/Esc close · Up/Down select · c cancels"),
            Line::from(format!("Saved in {folder}")),
        ])
        .wrap(ratatui::widgets::Wrap { trim: false });
        let used = (2 + folder.width() / width) as u16 + 1;
        f.render_widget(header, area);
        let list = Rect {
            y: area.y + used.min(area.height),
            height: area.height.saturating_sub(used),
            ..area
        };
        let visible = list.height as usize / 3;
        let first = self
            .downloads
            .selected
            .saturating_sub(visible.saturating_sub(1));
        let mut lines = Vec::new();
        for (index, job) in jobs.iter().enumerate().skip(first).take(visible.max(1)) {
            let state_color = match job.state.as_str() {
                "Completed" => Color::LightGreen,
                "Failed" => Color::LightRed,
                "Cancelled" | "Interrupted" => Color::Yellow,
                _ => Color::Cyan,
            };
            let active = index == self.downloads.selected;
            let mut style = theme::row(active);
            if let Some(color) = paint.depth.color(state_color) {
                style = style.fg(color);
            }
            lines.push(Line::styled(
                format!(
                    "{} #{} {} · {}",
                    if active { ">" } else { " " },
                    job.id,
                    clean(&job.name),
                    job.state
                ),
                style,
            ));
            let progress = match job.total.filter(|n| *n > 0) {
                Some(total) => format!(
                    "{:.0}% · {} / {} KiB",
                    job.received as f64 / total as f64 * 100.0,
                    job.received / 1024,
                    total / 1024
                ),
                None => format!("{} KiB", job.received / 1024),
            };
            let filled = job.total.filter(|n| *n > 0).map_or(0, |total| {
                (job.received.saturating_mul(12) / total).min(12) as usize
            });
            let (on, off) = if paint.ascii {
                ("#", "-")
            } else {
                ("━", "─")
            };
            lines.push(Line::raw(format!(
                "    [{}{}] {progress}  {}",
                on.repeat(filled),
                off.repeat(12 - filled),
                if job.active() { paint.spinner } else { "" }
            )));
            let detail = if !job.error.is_empty() {
                &job.error
            } else if !job.path.is_empty() {
                &job.path
            } else {
                &job.url
            };
            lines.push(Line::raw(format!("    {}", clean(detail))));
        }
        if jobs.is_empty() {
            lines.push(Line::raw(
                "No downloads yet. Press d on a page/link to save it.",
            ));
        }
        f.render_widget(Paragraph::new(lines), list);
    }

    /// The keys that matter in the current mode.
    fn hints(&self) -> &'static str {
        match self.mode {
            Mode::Browse => "? help | : commands | Tab links | / find | m main",
            Mode::Address => "Enter opens | Up/Down suggestions | Ctrl+U clear | Esc cancel",
            Mode::Find => "Enter searches | Ctrl+U clear | Esc cancels",
            Mode::Hints => "Enter opens | L direct | O new tab | Esc cancels",
            Mode::History => {
                "Type to filter · Up/Down select · Enter opens · Delete removes URL visits"
            }
            Mode::Rename => "Enter saves (empty restores the title) | Esc cancels",
            Mode::ImportBookmarks => "Enter imports the HTML file | Ctrl+U clear | Esc cancels",
            Mode::SignIn if self.sign_in.as_ref().is_some_and(|form| form.confirming) => {
                "Enter resends form | Esc cancels"
            }
            Mode::Upload => "Enter reviews | Ctrl+U clear | Esc cancels",
            Mode::SignIn => "Tab next field | Enter signs in | Esc cancels",
            Mode::Settings => "Up/Down selects | Enter edits | Esc returns",
            Mode::SettingValue => "Enter saves | Ctrl+U clear | Esc cancels",
            Mode::Palette => "Type to filter | Up/Down select | Enter runs | Esc cancels",
            Mode::Downloads => "Up/Down select | c cancel | Esc close",
            Mode::Images | Mode::Videos => "Up/Down select | Enter preview | Esc back",
            Mode::ImageView | Mode::VideoView => "Esc back",
            Mode::Help | Mode::Diagnostics => "Up/Down scroll | Esc returns",
            Mode::Form | Mode::Control => "? help",
        }
    }

    fn draw_footer(
        &self,
        f: &mut Frame,
        area: Rect,
        viewport: &Viewport,
        paint: &Paint,
        downloads: &[crate::downloads::Download],
    ) {
        if self.mode == Mode::Control {
            control::Control::draw(
                self.tabs.list[self.tabs.active].control.as_ref(),
                &self.tabs.list[self.tabs.active].page,
                f,
                area,
            );
            return;
        }
        f.render_widget(Clear, area);
        f.render_widget(Block::default().style(paint.base), area);
        if self.downloads.confirm_quit {
            let running = downloads.iter().filter(|job| job.active()).count();
            let text = format!("Unfinished downloads: {running} · F7 shows them\nPress the same key again to quit and stop them");
            f.render_widget(
                Paragraph::new(text).style(paint.base.add_modifier(Modifier::BOLD)),
                area,
            );
            return;
        }
        let t = &self.tabs.list[self.tabs.active];
        let first = Rect {
            height: area.height.min(1),
            ..area
        };
        let second = Rect {
            y: area.y + first.height,
            height: area.height.saturating_sub(first.height),
            ..area
        };
        let loading = t.loading.as_ref().map(|p| p.status(paint.spinner));
        // A preview is a page like any other to read: its keys and links are shown.
        let waiting = loading.is_some() && !t.provisional;
        let link = t
            .page
            .links
            .get(t.link)
            .filter(|_| self.mode == Mode::Browse && !waiting && !t.failed)
            .map(|l| format!("[{}] {}", t.link + 1, l.target));
        // The selected link's address matters more than the hints: it takes the row first.
        let top = match (self.mode, &loading, link) {
            (Mode::Hints, ..) => format!("Open link number: {}", self.field.text),
            (Mode::Find, ..) => format!("Find: {}", self.field.text),
            (Mode::Rename, ..) => format!("New name: {}", self.field.text),
            (Mode::ImportBookmarks, ..) => format!("{}: {}", tr("Bookmark file"), self.field.text),
            (_, Some(_), _) if waiting => "Ctrl+L address | H home | F6 switch tab | ? help".into(),
            (_, _, Some(link)) => format!("{link}  ? help · : commands"),
            _ => tr(self.hints()).into(),
        };
        f.render_widget(Paragraph::new(top), first);
        let status = match self.mode {
            Mode::Hints | Mode::Find | Mode::Rename | Mode::ImportBookmarks => {
                tr(self.hints()).into()
            }
            Mode::History => self.panels.history.notice.clone(),
            _ => match loading {
                // The loading line must still say that typed characters went nowhere.
                Some(load) if self.dropped_typing.is_some() && self.status == DROPPED_TYPING => {
                    format!("{load} · {}", tr(DROPPED_TYPING))
                }
                // What the reader did on a preview is answered beside the progress.
                Some(load)
                    if t.provisional
                        && !self.status.is_empty()
                        && !self.status.starts_with("Load") =>
                {
                    format!("{load} · {}", tr(&self.status))
                }
                Some(load) => load,
                None => self.status.clone(),
            },
        };
        let place = (self.mode == Mode::Browse
            && !waiting
            && !t.failed
            && t.image.is_none()
            && t.video.is_none()
            && !t.page.lines.is_empty())
        .then(|| {
            let position = viewport.position();
            if t.page.reader {
                format!("Reader · {position}")
            } else {
                position
            }
        })
        .filter(|place| area.width as usize > place.width() + 24);
        // The position has its own cells, so a long status never runs underneath it.
        let reserved = place.as_ref().map_or(0, |p| p.width() as u16 + 1);
        let color = theme::status_tone(&status)
            .map_or_else(Style::default, |tone| theme::tone(paint.depth, tone));
        f.render_widget(
            Paragraph::new(tr(&status)).style(color),
            Rect {
                width: second.width.saturating_sub(reserved),
                ..second
            },
        );
        if let Some(place) = place {
            let width = place.width() as u16;
            f.render_widget(
                Paragraph::new(place).style(theme::dim()),
                Rect {
                    x: second.right() - width,
                    width,
                    ..second
                },
            );
        }
    }
}

fn on_screen(area: Rect, part: viewport::Region) -> Rect {
    let (x, width) = part
        .window
        .map_or((0, area.width), |(x, _, width)| (x, width));
    Rect {
        x: area.x + x,
        y: area.y + part.top,
        width,
        height: part.height,
    }
}
impl viewport::Region {
    /// The document column at the left edge.
    fn from(self, tab: &Tab) -> usize {
        self.window
            .map_or(usize::from(tab.horizontal), |(_, from, _)| from)
    }
}

/// A caption of `rows` rows above a picture drawn in the rest of `area`.
fn draw_media(
    f: &mut Frame,
    area: Rect,
    caption: &str,
    rows: u16,
    frame: &metis_engine::media::Frame,
    paint: &Paint,
) {
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(caption),
        Rect {
            height: area.height.min(rows),
            ..area
        },
    );
    let below = Rect {
        y: area.y.saturating_add(rows),
        height: area.height.saturating_sub(rows),
        ..area
    };
    f.render_widget(
        crate::media_view::Image {
            blocks: crate::graphics::blocks(),
            frame,
            depth: paint.depth,
            ascii: paint.ascii,
            background: None,
        },
        below,
    );
    if paint.depth != crate::terminal::Depth::Mono && !paint.ascii {
        let picture =
            crate::graphics::Picture::new(frame, below, f.buffer_mut(), crate::media_view::blend);
        paint.pictures.replace(picture.into_iter().collect());
    }
}

/// The list of a page's images or videos, two rows each, keeping the selected one in view.
fn draw_references<'p>(
    f: &mut Frame,
    area: Rect,
    title: &'static str,
    items: impl Iterator<Item = (&'p String, &'p String)>,
    selected: usize,
    (inline, empty): (&str, &str),
) {
    f.render_widget(Clear, area);
    let mut lines = vec![Line::raw(title), Line::raw("")];
    let count = (area.height.saturating_sub(2) as usize / 2).max(1);
    let start = selected.saturating_sub(count - 1);
    for (index, (label, target)) in items.enumerate().skip(start).take(count) {
        let active = index == selected;
        lines.push(Line::styled(
            format!(
                "{} {}. {}",
                if active { ">" } else { " " },
                index + 1,
                clean(label)
            ),
            theme::row(active),
        ));
        lines.push(Line::raw(format!(
            "    {}",
            if target.starts_with("data:") {
                inline.into()
            } else {
                target.chars().take(180).collect::<String>()
            }
        )));
    }
    if lines.len() == 2 {
        lines.push(Line::raw(empty.to_owned()));
    }
    f.render_widget(Paragraph::new(lines), area);
}

/// `path` with the home directory written as `~`.
fn home_relative(path: &str) -> String {
    std::env::var("HOME")
        .ok()
        .filter(|home| home.len() > 1)
        .and_then(|home| path.strip_prefix(&format!("{home}/")).map(str::to_owned))
        .map_or_else(|| path.to_owned(), |rest| format!("~/{rest}"))
}
