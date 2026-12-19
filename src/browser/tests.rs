#[test]
fn colored_pages_without_a_background_use_the_web_default() {
    let mut page = Page::default();
    assert_eq!(canvas_colors(&page), (None, None));
    page.canvas.color = Some("#333".into());
    // The built-in home page keeps the terminal's background.
    assert_eq!(canvas_colors(&page).1, None);
    page.url = "https://example.com/".into();
    assert_eq!(
        canvas_colors(&page),
        (
            Some(Color::Rgb(51, 51, 51)),
            Some(Color::Rgb(255, 255, 255))
        )
    );
    page.canvas.background = Some("#000".into());
    page.canvas.color = None;
    assert_eq!(
        canvas_colors(&page),
        (Some(Color::Rgb(255, 255, 255)), Some(Color::Rgb(0, 0, 0)))
    );
}
#[test]
fn colorless_text_gets_a_readable_foreground_on_its_background() {
    use ratatui::style::Color;
    assert_eq!(
        super::paint::readable_on(Color::Rgb(255, 255, 255)),
        Color::Rgb(0, 0, 0)
    );
    assert_eq!(
        super::paint::readable_on(Color::Rgb(15, 15, 15)),
        Color::Rgb(255, 255, 255)
    );
    assert_eq!(
        super::paint::readable_on(Color::Rgb(255, 235, 59)),
        Color::Rgb(0, 0, 0)
    );
}
use super::*;
#[test]
fn native_notices_replace_website_colors_and_wrap_within_the_panel() {
    use ratatui::{buffer::Buffer, layout::Rect};
    for (base, fg, bg) in [
        (Style::default(), Color::Reset, Color::Reset),
        (
            Style::default().fg(Color::White).bg(Color::Black),
            Color::White,
            Color::Black,
        ),
        (
            Style::default().fg(Color::Black).bg(Color::White),
            Color::Black,
            Color::White,
        ),
    ] {
        let outside = Rect::new(0, 0, 32, 9);
        let area = Rect::new(2, 1, 22, 6);
        let mut buffer = Buffer::empty(outside);
        buffer.set_style(outside, Style::default().fg(Color::White).bg(Color::White));
        buffer[(2, 1)].set_symbol("x");
        NativeNotice {
            text: "No visible page content.\nF8 shows diagnostics.",
            base,
            scroll: 0,
        }
        .render(area, &mut buffer);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                assert_eq!((buffer[(x, y)].fg, buffer[(x, y)].bg), (fg, bg));
            }
        }
        let text = (area.y..area.bottom())
            .map(|y| {
                (area.x..area.right())
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            text.contains("No visible page") && text.contains("F8 shows diagnostics."),
            "{text}"
        );
        assert_eq!(
            (buffer[(0, 0)].fg, buffer[(0, 0)].bg),
            (Color::White, Color::White)
        );
    }
}
#[test]
fn empty_notice_prioritizes_the_resource_failure_without_claiming_site_support() {
    let mut page = message("");
    page.warnings = vec![
        "External script unavailable or blocked".into(),
        "Subresource unavailable (script): Resource exceeds byte limit".into(),
    ];
    let text = empty_page_notice(&page);
    assert!(text.contains("Resource exceeds byte limit") && text.contains("F8"));
}
#[test]
fn empty_notice_recommends_expanded_only_for_standard_byte_failures() {
    for (failure, mode, hint) in [
        ("Resource exceeds byte limit", "standard", true),
        ("Decoded resource exceeds byte limit", "standard", true),
        ("Resource exceeds byte limit", "expanded", false),
        ("Request timed out", "standard", false),
    ] {
        let mut page = message("");
        page.warnings = vec![format!(
            "Subresource unavailable (script): {failure} (mode: {mode})"
        )];
        let text = empty_page_notice(&page);
        assert_eq!(text.contains("metis --resource-mode expanded"), hint);
        assert!(text.contains("may require web APIs"));
    }
}
#[test]
fn horizontal_scroll_stops_at_the_last_cell_and_tracks_new_content() {
    let mut t = Tab::home(1, "test");
    t.set_page(message("short\n界界界界界界"));
    t.horizontal = 8;
    t.clamp_horizontal(9);
    assert_eq!(t.horizontal, 3);
    t.clamp_horizontal(11);
    assert_eq!(t.horizontal, 1);
    t.set_page(message("new"));
    t.clamp_horizontal(9);
    assert_eq!(t.horizontal, 0);
}

#[test]
fn builtin_drops_page_work_and_restores_history_before_a_pending_back() {
    let mut tab = Tab::home(7, "test");
    for url in ["first", "second"] {
        tab.navigate(url.into(), None, loader::Progress::new());
        tab.accept(tab.generation, Ok(message("loaded")));
    }
    tab.scroll = 12;
    tab.horizontal = 4;
    tab.navigate("first".into(), Some(0), loader::Progress::new());
    let old = tab.generation;
    tab.busy = true;
    tab.outstanding = 2;
    tab.reflow = Some(70);
    tab.deferred = Some(After::Navigate("stale".into(), "first".into()));
    tab.show_builtin(message("Bookmarks"));
    assert_eq!(tab.id, 7);
    assert_eq!(tab.history, ["first", "second"]);
    assert_eq!(tab.position, 1);
    assert_eq!(tab.left_at["second"].row, 12);
    assert!(!tab.accept(old, Ok(message("late"))));
    assert!(tab.loading.is_none() && !tab.busy && tab.url.is_empty());
    assert!(tab.reflow.is_none() && tab.deferred.is_none());
    assert_eq!((tab.scroll, tab.horizontal, tab.outstanding), (0, 0, 0));
    assert!(tab.link_url("relative").is_err());
    assert!(tab.link_url("https://example.test").is_ok());
}

#[test]
fn stale_response_cannot_replace_new_navigation() {
    let mut t = Tab::home(1, "test");
    t.navigate("https://one.test".into(), None, loader::Progress::new());
    let old = t.generation;
    t.navigate("https://two.test".into(), None, loader::Progress::new());
    assert!(!t.accept(old, Ok(message("stale"))));
    assert!(t.loading.is_some());
    assert!(!t.page.text().contains("stale"));
    assert!(t.accept(t.generation, Ok(message("new"))));
    assert!(t.loading.is_none());
    assert_eq!(t.page.text(), "new");
}
#[test]
fn new_navigation_truncates_forward_history() {
    let mut t = Tab::home(1, "test");
    for url in ["one", "two", "three"] {
        t.navigate(url.into(), None, loader::Progress::new());
    }
    t.position = 0;
    t.navigate("four".into(), None, loader::Progress::new());
    assert_eq!(t.history, vec!["one", "four"]);
}

#[test]
fn reader_view_and_its_row_return_with_back_and_reload() {
    let long = |reader: bool, url: &str| Page {
        reader,
        url: url.into(),
        lines: vec!["row".into(); 100],
        ..Page::default()
    };
    let mut t = Tab::default();
    t.navigate("https://a.invalid/".into(), None, loader::Progress::new());
    assert!(t.accept(t.generation, Ok(long(false, "https://a.invalid/"))));
    t.scroll = 40;
    t.change_reading_view(true);
    t.set_page(long(true, "https://a.invalid/"));
    t.scroll = 7;
    assert!(t.wants_reader("https://a.invalid/", Some(0)), "reload");
    assert!(!t.wants_reader("https://a.invalid/", None), "typed again");

    t.navigate("https://b.invalid/".into(), None, loader::Progress::new());
    assert!(t.accept(t.generation, Ok(long(false, "https://b.invalid/"))));
    assert!(t.wants_reader("https://a.invalid/", Some(0)), "back");
    t.navigate(
        "https://a.invalid/".into(),
        Some(0),
        loader::Progress::new(),
    );
    assert!(t.accept(t.generation, Ok(long(true, "https://a.invalid/"))));
    assert_eq!(t.scroll, 7);
    t.change_reading_view(false);
    assert_eq!(
        t.scroll, 40,
        "leaving reader view returns to the full position"
    );

    // The landmark is gone on return: a reader row would point somewhere else.
    t.change_reading_view(true);
    t.set_page(long(true, "https://a.invalid/"));
    t.scroll = 3;
    t.navigate(
        "https://a.invalid/".into(),
        Some(0),
        loader::Progress::new(),
    );
    assert!(t.accept(t.generation, Ok(long(false, "https://a.invalid/"))));
    assert_eq!(t.scroll, 40);
}
