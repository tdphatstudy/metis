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
fn a_page_a_script_routes_to_opens_at_its_top_and_back_returns_to_the_row_left() {
    use crate::protocol::{NavigationCommit, NavigationKind};
    let page = |rows: usize| Page {
        url: "https://a.invalid/jobs".into(),
        lines: vec!["row".into(); rows],
        ..Page::default()
    };
    let go = |kind, url: &str| NavigationCommit {
        kind,
        url: url.into(),
        same_document: true,
    };
    let mut t = Tab::default();
    t.navigate(
        "https://a.invalid/jobs".into(),
        None,
        loader::Progress::new(),
    );
    assert!(t.accept(t.generation, Ok(page(100))));
    t.scroll = 40;
    // A filter changes part of the page: the reader stays.
    t.commit(&go(
        NavigationKind::PushState,
        "https://a.invalid/jobs?kind=2",
    ));
    t.set_page(page(100));
    assert_eq!(t.scroll, 40);
    // So does an address rewritten while scrolling.
    t.commit(&go(NavigationKind::ReplaceState, "https://a.invalid/jobs"));
    t.set_page(page(100));
    assert_eq!(t.scroll, 40);

    t.commit(&go(NavigationKind::PushState, "https://a.invalid/jobs/7"));
    t.set_page(page(60));
    assert_eq!(t.scroll, 0);
    t.route = None;
    t.scroll = 9;

    // The list comes back a few rows at a time.
    t.commit(&go(
        NavigationKind::TraverseState { delta: -1 },
        "https://a.invalid/jobs",
    ));
    t.set_page(page(5));
    assert_eq!(t.scroll, 4);
    t.set_page(page(100));
    assert_eq!(t.scroll, 40);
    // Once the reader moves, later updates leave the place alone.
    t.route = None;
    t.scroll = 12;
    t.set_page(page(120));
    assert_eq!(t.scroll, 12);
    t.commit(&go(
        NavigationKind::TraverseState { delta: 1 },
        "https://a.invalid/jobs/7",
    ));
    t.set_page(page(60));
    assert_eq!(t.scroll, 9);
    // Routes kept after a hash are pages too; a heading is not.
    t.commit(&go(NavigationKind::Assign, "https://a.invalid/jobs/7#part"));
    t.set_page(page(60));
    assert_eq!(t.scroll, 9);
    t.commit(&go(
        NavigationKind::Assign,
        "https://a.invalid/jobs/7#/about",
    ));
    t.set_page(page(60));
    assert_eq!(t.scroll, 0);
}

#[test]
fn a_window_opened_by_a_route_keeps_the_page_under_it_in_place() {
    use crate::protocol::{NavigationCommit, NavigationKind};
    let page = |window: bool| Page {
        lines: vec!["row".into(); 100],
        popup: window.then_some(crate::engine::Popup {
            line: 95,
            height: 5,
            column: 0,
            width: 10,
        }),
        ..Page::default()
    };
    let mut t = Tab::default();
    t.navigate(
        "https://a.invalid/feed".into(),
        None,
        loader::Progress::new(),
    );
    assert!(t.accept(t.generation, Ok(page(false))));
    t.scroll = 40;
    t.commit(&NavigationCommit {
        kind: NavigationKind::PushState,
        url: "https://a.invalid/photo/1".into(),
        same_document: true,
    });
    t.set_page(page(true));
    assert_eq!((t.popup, t.scroll), (Some(40), 0));
    t.set_page(page(false));
    assert_eq!((t.popup, t.scroll), (None, 40));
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

fn article(rows: usize, added_above: usize) -> Page {
    let mut lines: Vec<String> = (0..added_above)
        .map(|row| format!("Banner inserted by a script {row}"))
        .collect();
    lines.extend((0..rows).map(|row| format!("Paragraph number {row} of the article")));
    Page {
        url: "https://a.invalid/".into(),
        lines,
        ..Page::default()
    }
}

fn loading_tab() -> Tab {
    let mut tab = Tab::default();
    tab.navigate("https://a.invalid/".into(), None, loader::Progress::new());
    tab
}

#[test]
fn the_finished_page_keeps_the_text_that_was_being_read() {
    let mut tab = loading_tab();
    tab.show_preview(article(100, 0));
    assert!(tab.provisional && tab.loading.is_some());
    tab.scroll = 40;
    tab.preview_read = true;
    assert!(tab.accept(tab.generation, Ok(article(100, 6))));
    assert!(!tab.provisional && tab.loading.is_none());
    assert_eq!(tab.scroll, 46);

    // A reader who had not touched it sees the finished page as it opens by itself,
    // even if the shorter preview had moved the scroll.
    let mut tab = loading_tab();
    tab.show_preview(article(100, 0));
    tab.scroll = 11;
    tab.accept(tab.generation, Ok(article(100, 6)));
    assert_eq!(tab.scroll, 0);

    // Text that is gone leaves the row; a shorter page ends the scroll inside it.
    let mut tab = loading_tab();
    tab.show_preview(article(100, 0));
    tab.scroll = 90;
    tab.preview_read = true;
    tab.accept(tab.generation, Ok(message("Something else entirely")));
    assert_eq!(tab.scroll, 0);

    // A second preview of the same load does not pull the reader back to the top.
    let mut tab = loading_tab();
    tab.show_preview(article(100, 0));
    tab.scroll = 30;
    tab.show_preview(article(100, 0));
    assert_eq!(tab.scroll, 30);
}

#[test]
fn a_preview_that_is_left_or_never_finished_stays_what_it_is() {
    // Leaving it records the visit, and a download returns to it, still inert.
    let mut tab = loading_tab();
    tab.show_preview(article(10, 0));
    tab.navigate(
        "https://a.invalid/file".into(),
        None,
        loader::Progress::new(),
    );
    assert!(!tab.provisional);
    assert_eq!(tab.unrecorded.take().unwrap().0, "https://a.invalid/");
    tab.loading = None;
    tab.rollback_navigation();
    assert!(tab.provisional && tab.url == "https://a.invalid/");

    let mut tab = loading_tab();
    tab.show_preview(article(10, 0));
    tab.keep_preview();
    assert!(tab.provisional && tab.loading.is_none() && tab.unrecorded.is_some());
    assert!(tab.page.text().contains("Paragraph number 3"));
    // Nothing that arrives late for it is shown as a preview again.
    tab.show_preview(message("late"));
    assert!(tab.page.text().contains("Paragraph number 3"));
}

#[test]
fn a_preview_follows_only_ordinary_addresses() {
    let link = |target: &str| crate::engine::Link {
        target: target.into(),
        line: 0,
        form: None,
        node_id: None,
        click_only: false,
        download: None,
        video: None,
    };
    let mut page = article(10, 0);
    page.links = vec![
        link("/next"),
        link("https://other.invalid/#part"),
        link("#part"),
        link("javascript:void(0)"),
        crate::engine::Link {
            form: Some(0),
            ..link("/search")
        },
        crate::engine::Link {
            click_only: true,
            ..link("/menu")
        },
        crate::engine::Link {
            download: Some("a.zip".into()),
            ..link("/a.zip")
        },
    ];
    let mut tab = loading_tab();
    tab.show_preview(page);
    let follows: Vec<bool> = (0..8).map(|index| tab.plain_link(index)).collect();
    assert_eq!(
        follows,
        [true, true, false, false, false, false, false, false]
    );
}
