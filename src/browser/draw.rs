use super::*;

impl<'a> App<'a> {
    pub(super) fn draw<B: Backend<Error = std::io::Error>>(
        &mut self,
        terminal: &mut Terminal<B>,
    ) -> Result<(ratatui::layout::Rect, Viewport)> {
        let download_rows = self.downloads.snapshot();
        self.download_selected = self
            .download_selected
            .min(download_rows.len().saturating_sub(1));
        let mut page_area = ratatui::layout::Rect::default();
        let mut viewport = Viewport::default();
        if self.tabs[self.active].horizontal > 0 {
            self.tabs[self.active].clamp_horizontal(terminal.size()?.width);
        }
        let t = &self.tabs[self.active];
        let title = if t.loading.is_some() {
            "Loading"
        } else {
            &t.page.title
        };
        crate::terminal::set_title(&view::window_title(title, &t.url));
        terminal.draw(|f| {
            let base = match self.settings.theme {
                crate::config::Theme::Dark => Style::default().fg(Color::White).bg(Color::Black),
                crate::config::Theme::Light => Style::default().fg(Color::Black).bg(Color::White),
                _ => Style::default(),
            };
            f.render_widget(Block::default().style(base), f.area());
            let areas = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Min(1),
                Constraint::Length(2),
            ])
            .split(f.area());
            let spinner = crate::chrome::spinner(
                self.animation_clock.elapsed().as_millis(),
                self.settings.ascii_borders || crate::chrome::ascii(),
            );
            let strip = view::tab_strip(&tab_labels(&self.tabs, self.active, spinner), self.active, areas[0].width as usize);
            let dim = Style::default().add_modifier(Modifier::DIM);
            let mut header: Vec<Span> = Vec::new();
            if strip.more_left {
                header.push(Span::styled("‹ ", dim));
            }
            for (n, slot) in strip.slots.iter().enumerate() {
                if n > 0 {
                    header.push(Span::raw(" "));
                }
                let style = if slot.index == self.active {
                    Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
                } else {
                    Style::default()
                };
                header.push(Span::styled(clean(&slot.text), style));
            }
            if strip.more_right {
                header.push(Span::styled(" ›", dim));
            }
            f.render_widget(Paragraph::new(Line::from(header)), areas[0]);
            let monochrome = self.settings.theme == crate::config::Theme::Monochrome
                || std::env::var_os("NO_COLOR").is_some();
            let cells = areas[1].width.saturating_sub(3) as usize;
            let (address, caret_cells) = if self.mode == Mode::Address && !self.address_selected {
                crate::input::window(&self.input, self.caret, cells)
            } else if self.mode == Mode::Address {
                let shown = crate::input::tail(&self.input, cells);
                (shown, unicode_width::UnicodeWidthStr::width(shown))
            } else {
                (t.url.as_str(), 0)
            };
            f.render_widget(
                Paragraph::new(address)
                    .style(if self.address_selected && self.mode == Mode::Address {
                        Style::default().add_modifier(Modifier::REVERSED)
                    } else {
                        Style::default()
                    })
                    .block(
                    Block::default()
                        .border_set(crate::config::border(self.settings.ascii_borders))
                        .borders(Borders::ALL)
                        .title(format!(
                            "Metis | {} | {}{}",
                            self.profile,
                            self.capacity_label,
                            if self.mode == Mode::Address {
                                "Address — Enter opens"
                            } else if t.loading.is_some() {
                                "Opening page"
                            } else {
                                "Ctrl+L address"
                            }
                        )),
                ),
                areas[1],
            );
            let page_depth = if monochrome {
                crate::terminal::Depth::Mono
            } else {
                self.depth
            };
            // Paint in RGB first. Only the finished cell knows both its text and its
            // backdrop, so reduction to the terminal palette happens afterwards.
            let paint_depth = if page_depth == crate::terminal::Depth::Mono {
                page_depth
            } else {
                crate::terminal::Depth::TrueColor
            };
            page_area = areas[2];
            viewport = Viewport::new(&t.page, page_area.height, t.scroll);
            if t.loading.is_some() {
                // The old document still backs a possible attachment rollback.
                // Do not paint it under a different address.
                let host = url::Url::parse(&t.url).ok().and_then(|url| url.host_str().map(str::to_owned));
                let label = format!("Opening {}",host.as_deref().unwrap_or("page"));
                let center = ratatui::layout::Rect { y: page_area.y + page_area.height / 2, height: page_area.height.min(1), ..page_area };
                f.render_widget(Paragraph::new(label).centered().style(base.add_modifier(Modifier::BOLD)), center);
            } else {
                let mut canvas = Style::default();
                let (canvas_fg, canvas_bg) = canvas_colors(&t.page);
                if let Some(c) = canvas_fg.and_then(|c| paint_depth.color(c)) {
                    canvas = canvas.fg(c);
                }
                if let Some(c) = canvas_bg.and_then(|c| paint_depth.color(c)) {
                    canvas = canvas.bg(c);
                }
                f.render_widget(Block::default().style(canvas),areas[2]);
                let mut foreground=canvas;foreground.bg=None;
                for (offset, height, scroll) in viewport.regions() {
                    let region = ratatui::layout::Rect { y: page_area.y + offset, height, ..page_area };
                    if region.height == 0 {
                        continue;
                    }
                    f.render_widget(crate::page_background::Backgrounds{paints:&t.page.backgrounds,scroll,horizontal:t.horizontal as usize,depth:paint_depth},region);
                    f.render_widget(
                        Paragraph::new(visible_lines(
                            &t.page,
                            scroll,
                            region.height as usize,
                            paint_depth,
                            if self.mode == Mode::Browse && t.image.is_none() { view::marker(&t.page, t.link) } else { None },
                            if self.mode == Mode::Browse && t.image.is_none() { t.search.query.as_str() } else { "" },
                        ))
                        .style(foreground)
                        .scroll((0, t.horizontal)),
                        region,
                    );
                    f.render_widget(crate::page_background::Borders{paints:&t.page.borders,scroll,horizontal:t.horizontal as usize,depth:paint_depth,ascii:self.settings.ascii_borders||crate::chrome::ascii()},region);
                }
                page_depth.settle(f.buffer_mut(),areas[2]);
                if let Some(frame)=&t.image {
                    let mut image_area=areas[2];
                    f.render_widget(Clear,image_area);
                    f.render_widget(Paragraph::new(format!("Image preview · {} × {} · D saves image",frame.original_width,frame.original_height)),rect_line(image_area));
                    image_area.y=image_area.y.saturating_add(1);image_area.height=image_area.height.saturating_sub(1);
                    f.render_widget(crate::media_view::Image{frame,depth:page_depth,ascii:self.settings.ascii_borders||crate::chrome::ascii()},image_area);
                }
                if let Some(video)=&t.video {
                    let mut area=areas[2];f.render_widget(Clear,area);
                    f.render_widget(Paragraph::new(video.label()),ratatui::layout::Rect{height:area.height.min(2),..area});
                    area.y=area.y.saturating_add(2);area.height=area.height.saturating_sub(2);
                    f.render_widget(crate::media_view::Image{frame:video.frame().0,depth:page_depth,ascii:self.settings.ascii_borders||crate::chrome::ascii()},area);
                }
            }
            if self.mode == Mode::Address && !self.suggestions.is_empty() {
                let area = ratatui::layout::Rect::new(
                    areas[2].x,
                    areas[2].y,
                    areas[2].width,
                    (self.suggestions.len() as u16 + 2).min(areas[2].height),
                );
                let rows: Vec<_> = self.suggestions
                    .iter()
                    .enumerate()
                    .map(|(i, (label, _))| {
                        Line::from(Span::styled(
                            format!(
                                "{} {}",
                                if self.suggestion_selected == Some(i) {
                                    ">"
                                } else {
                                    " "
                                },
                                label
                            ),
                            if self.suggestion_selected == Some(i) {
                                Style::default().add_modifier(Modifier::REVERSED)
                            } else {
                                Style::default()
                            },
                        ))
                    })
                    .collect();
                f.render_widget(Clear, area);
                f.render_widget(
                    Paragraph::new(rows).block(
                        Block::default()
                            .border_set(crate::config::border(self.settings.ascii_borders))
                            .borders(Borders::ALL)
                            .title("Suggestions · Up/Down select · Enter opens"),
                    ),
                    area,
                );
            }
            if self.mode == Mode::Diagnostics && t.loading.is_some() {
                f.render_widget(NativeNotice{text:"Page diagnostics\nWaiting for the new page. Esc returns",base,scroll:0},areas[2]);
            } else if self.mode == Mode::Diagnostics {
                let mut lines = vec!["Page diagnostics".to_string(),t.url.clone(),format!("{} visible lines · {} links · {} resource references",t.page.lines.len(),t.page.links.len(),t.page.resources.len()),"Esc returns · Up/Down scroll".into(),String::new()];
                lines.insert(3,format!("Resource mode: {} · script/style budget {} bytes",self.effective_limits.mode,self.effective_limits.resource_bytes));
                lines.extend(t.page.warnings.iter().enumerate().map(|(i,w)|format!("{}. {w}",i+1)));
                if t.page.warnings.is_empty(){lines.push("No document warnings".into());}
                f.render_widget(NativeNotice{text:&lines.join("\n"),base,scroll:self.diagnostic_scroll},areas[2]);
            }
            if self.mode == Mode::Help {
                f.render_widget(NativeNotice{text:view::HELP,base,scroll:self.help_scroll},areas[2]);
            }
            if t.image.is_none()&&t.page.lines.iter().all(|line|line.trim().is_empty()) && t.loading.is_none() && self.mode==Mode::Browse && !t.url.is_empty() {
                f.render_widget(NativeNotice{text:&empty_page_notice(&t.page),base,scroll:0},areas[2]);
            }
            if self.mode==Mode::Images {
                f.render_widget(Clear,areas[2]);
                let mut lines=vec![Line::raw("Images in this page · Up/Down select · Enter preview · Esc back"),Line::raw("")];
                let count=areas[2].height.saturating_sub(2)as usize/2;
                let start=self.image_selected.saturating_sub(count.saturating_sub(1));
                for (index,image)in t.page.images.iter().enumerate().skip(start).take(count.max(1)) {
                    lines.push(Line::styled(format!("{} {}. {}",if index==self.image_selected{">"}else{" "},index+1,clean(&image.label)),if index==self.image_selected{Style::default().add_modifier(Modifier::REVERSED)}else{Style::default()}));
                    lines.push(Line::raw(format!("    {}",if image.target.starts_with("data:"){"Inline image".into()}else{image.target.chars().take(180).collect::<String>()})));
                }
                if t.page.images.is_empty(){lines.push(Line::raw("No image references in the current document"));}
                f.render_widget(Paragraph::new(lines),areas[2]);
            }
            if self.mode==Mode::Videos {
                f.render_widget(Clear,areas[2]);
                let mut lines=vec![Line::raw("Videos in this page · Up/Down select · Enter preview · p mpv · t here · Esc back"),Line::raw("")];
                let count=areas[2].height.saturating_sub(2)as usize/2;
                let start=self.video_selected.saturating_sub(count.saturating_sub(1));
                for (index,image)in t.page.videos.iter().enumerate().skip(start).take(count.max(1)) {
                    lines.push(Line::styled(format!("{} {}. {}",if index==self.video_selected{">"}else{" "},index+1,clean(&image.label)),if index==self.video_selected{Style::default().add_modifier(Modifier::REVERSED)}else{Style::default()}));
                    lines.push(Line::raw(format!("    {}",if image.target.starts_with("data:"){"Unsupported inline video".into()}else{image.target.chars().take(180).collect::<String>()})));
                }
                if t.page.videos.is_empty(){lines.push(Line::raw("No video references in the current document"));}
                f.render_widget(Paragraph::new(lines),areas[2]);
            }
            if self.mode==Mode::VideoView {
                let mut area=areas[2];f.render_widget(Clear,area);
                if self.preview_loading {f.render_widget(Paragraph::new(format!("Loading video… {spinner}\nEsc returns")),area);}
                else if let Some(video)=&self.preview_video {
                    f.render_widget(Paragraph::new(video.label()),ratatui::layout::Rect{height:area.height.min(2),..area});
                    area.y=area.y.saturating_add(2);area.height=area.height.saturating_sub(2);
                    f.render_widget(crate::media_view::Image{frame:video.frame().0,depth:page_depth,ascii:self.settings.ascii_borders||crate::chrome::ascii()},area);
                }
            }
            if self.mode==Mode::ImageView {
                f.render_widget(Clear,areas[2]);
                if self.preview_loading {
                    f.render_widget(Paragraph::new(format!("Loading image… {spinner}\nEsc returns")),areas[2]);
                }else if let Some(frame)=&self.preview_frame {
                    let mut area=areas[2];
                    f.render_widget(Paragraph::new(format!("Image preview · {} × {} · Esc returns to images",frame.original_width,frame.original_height)),rect_line(area));
                    area.y=area.y.saturating_add(1);area.height=area.height.saturating_sub(1);
                    f.render_widget(crate::media_view::Image{frame,depth:page_depth,ascii:self.settings.ascii_borders||crate::chrome::ascii()},area);
                }
            }
            if self.mode == Mode::Downloads {
                f.render_widget(Clear,areas[2]);
                let mut lines=vec![Line::from("Downloads · F7/Esc close · Up/Down select · c cancels"),Line::from(format!("Saved in {}",self.downloads.directory().display())),Line::raw("")];
                let visible=areas[2].height.saturating_sub(5)as usize/3;
                let first=self.download_selected.saturating_sub(visible.saturating_sub(1));
                for (index,job) in download_rows.iter().enumerate().skip(first).take(visible.max(1)) {
                    let state_color=match job.state.as_str(){"Completed"=>Color::LightGreen,"Failed"=>Color::LightRed,"Cancelled"|"Interrupted"=>Color::Yellow,_=>Color::Cyan};
                    let mut style=Style::default();
                    if let Some(color)=page_depth.color(state_color){style=style.fg(color);}
                    if index==self.download_selected{style=style.add_modifier(Modifier::REVERSED); }
                    lines.push(Line::styled(format!("{} #{} {} · {}",if index==self.download_selected{">"}else{" "},job.id,clean(&job.name),job.state),style));
                    let progress=if let Some(total)=job.total.filter(|n|*n>0){format!("{:.0}% · {} / {} KiB",job.received as f64/total as f64*100.0,job.received/1024,total/1024)}else{format!("{} KiB",job.received/1024)};
                    let filled=job.total.filter(|n|*n>0).map_or(0,|total|(job.received.saturating_mul(12)/total).min(12)as usize);
                    let (on,off)=if self.settings.ascii_borders||crate::chrome::ascii(){("#","-")}else{("━","─")};
                    lines.push(Line::raw(format!("    [{}{}] {progress}  {}",on.repeat(filled),off.repeat(12-filled),if job.active(){spinner}else{""})));
                    lines.push(Line::raw(format!("    {}",clean(if !job.error.is_empty(){&job.error}else if !job.path.is_empty(){&job.path}else{&job.url}))));
                }
                if download_rows.is_empty(){lines.push(Line::raw("No downloads yet. Press d on a page/link to save it."));}
                f.render_widget(Paragraph::new(lines),areas[2]);
            }
            if self.mode == Mode::History {
                f.render_widget(Clear, areas[2]);
                f.render_widget(Paragraph::new(self.history.lines(areas[2].height as usize, areas[2].width as usize)), areas[2]);
            }
            if self.mode == Mode::Form {
                self.editor.draw(f, areas[2], &t.page.forms);
            }
            if matches!(self.mode, Mode::Settings | Mode::SettingValue) {
                let entries = [
                    format!("Homepage: {}", self.settings.homepage),
                    format!("Search URL: {}", self.settings.search_url),
                    format!("Theme: {:?}", self.settings.theme),
                    format!("ASCII borders: {}", self.settings.ascii_borders),
                    format!("JavaScript: {}", self.settings.javascript),
                    format!("Online search suggestions: {} (sends typed searches to provider)", self.settings.search_suggestions),
                    format!("Suggestion URL: {}", self.settings.suggestion_url),
                    format!("Resource preset: {} (active: {})",self.settings.limits.mode,self.effective_limits.mode),
                    if self.confirm_clear_cookies {
                        "Clear all cookies: sites will sign you out. Enter confirms".into()
                    } else {
                        "Clear all cookies".to_owned()
                    },
                    format!("Mouse: {} (Shift selects text while on)", self.settings.mouse),
                ];
                let text = if self.mode == Mode::SettingValue {
                    format!("Edit setting\n\n{}\n\nEnter saves | Esc cancels", self.input)
                } else {
                    format!(
                        "Settings\n\n{}\n\nUp/Down selects | Enter edits | Esc returns",
                        entries
                            .iter()
                            .enumerate()
                            .map(|(i, e)| format!(
                                "{} {}",
                                if i == self.setting_index { ">" } else { " " },
                                e
                            ))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                };
                f.render_widget(Clear, areas[2]);
                f.render_widget(Paragraph::new(text), areas[2]);
            }
            let loading_status = t.loading.as_ref().map(|progress| progress.status(spinner));
            let link = t
                .page
                .links
                .get(t.link)
                .map(|l| format!("[{}] {}", t.link + 1, l.target))
                .unwrap_or_default();
            f.render_widget(
                Paragraph::new(if self.mode == Mode::Hints {
                    format!("Open link number: {}\nEnter opens | O new tab | Esc cancels", self.input)
                } else if self.mode == Mode::Find {
                    format!("Find: {}\nEnter searches | Esc cancels", self.input)
                } else if self.mode == Mode::History {
                    format!("Type to filter · Up/Down select · Enter opens · Delete removes URL visits\n{}",self.history.notice)
                } else if let Some(status) = loading_status {
                    format!("Ctrl+L address | H home | F6 switch tab | ? help\n{status}")
                } else {
                    format!(
                        "? help | Tab links | i images | v videos | p mpv | F4 history | F7 downloads | {link}\n{}",
                        self.status
                    )
                }),
                areas[3],
            );
            if self.mode == Mode::Control {
                control::Control::draw(self.control.as_ref(),&t.page,f,areas[3]);
            }
            if self.confirm_quit {
                let running = download_rows.iter().filter(|job| job.active()).count();
                let text = format!("Unfinished downloads: {running} · F7 shows them\nPress the same key again to quit and stop them");
                f.render_widget(Clear, areas[3]);
                f.render_widget(Paragraph::new(text).style(base.add_modifier(Modifier::BOLD)), areas[3]);
            }
            // The reading position sits on the second status row, right aligned.
            if self.mode == Mode::Browse && !self.confirm_quit && t.loading.is_none() && t.image.is_none() && t.video.is_none() && !t.page.lines.is_empty() && areas[3].height > 1 {
                let mut place = viewport.position();
                if t.page.reader {place=format!("Reader · {place}");}
                let width = unicode_width::UnicodeWidthStr::width(place.as_str()) as u16;
                if areas[3].width > width + 24 {
                    let slot = ratatui::layout::Rect { x: areas[3].x + areas[3].width - width, y: areas[3].y + 1, width, height: 1 };
                    f.render_widget(Paragraph::new(place).style(Style::default().add_modifier(Modifier::DIM)), slot);
                }
            }
            if self.mode == Mode::Address && areas[1].width > 2 {
                f.set_cursor_position((
                    areas[1].x
                        + 1
                        + (caret_cells as u16).min(areas[1].width - 3),
                    areas[1].y + 1,
                ));
            } else if self.mode == Mode::History && areas[2].width > 9 && areas[2].height > 1 {
                let tail = crate::input::tail(&self.history.filter, areas[2].width.saturating_sub(9) as usize);
                f.set_cursor_position((areas[2].x + 8 + unicode_width::UnicodeWidthStr::width(tail) as u16, areas[2].y + 1));
            }
        })?;
        self.tabs[self.active].scroll = viewport.scroll;
        Ok((page_area, viewport))
    }
}
