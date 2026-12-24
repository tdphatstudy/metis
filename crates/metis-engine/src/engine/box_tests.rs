//! Pictures, floats, menus and dialogs: boxes that do not simply follow each other.
use super::*;

fn view(html: &str, width: usize, pictures: Option<&[(&str, u32, u32)]>) -> Page {
    let mut parsed =
        ParsedDocument::parse(html.as_bytes(), crate::limits::ResourceMode::Standard).unwrap();
    parsed.live = true;
    parsed.pictures = pictures.map(|list| {
        std::rc::Rc::new(
            list.iter()
                .map(|(source, w, h)| ((*source).to_owned(), (*w, *h)))
                .collect(),
        )
    });
    render_parsed(
        &parsed,
        width,
        crate::css_import::Sources {
            raw: &Default::default(),
            expanded: &Default::default(),
        },
        "https://metis.invalid/",
        &[],
    )
    .unwrap()
}
fn find(page: &Page, text: &str) -> (usize, usize) {
    page.lines
        .iter()
        .enumerate()
        .find_map(|(row, line)| {
            let at = line.find(text)?;
            Some((row, UnicodeWidthStr::width(&line[..at])))
        })
        .unwrap_or_else(|| panic!("{text:?} missing:\n{}", page.text()))
}
const WORDS: &str = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma tau upsilon phi chi psi omega ";

#[test]
fn a_logo_keeps_its_cells_beside_the_text_of_its_card() {
    let html = "<div style='display:flex;gap:10px'><img src=logo.png alt='UCTalent' width=48 height=48><div><p>Sales lead</p><p>Hanoi</p></div></div>";
    let page = view(html, 80, Some(&[]));
    let image = &page.images[0];
    assert_eq!((image.line, image.column), (0, 0));
    assert_eq!((image.width, image.height), (6, 3));
    assert!(page.lines[0].starts_with("UCTale "), "{}", page.text());
    assert_eq!(find(&page, "Sales lead"), (0, 7));
    // A terminal that shows no pictures keeps the whole description.
    let plain = view(html, 80, None);
    assert!(plain.text().contains("UCTalent"));
    assert_eq!(plain.images[0].width, 0);
}
#[test]
fn a_picture_without_sizes_gets_room_once_it_is_known_and_none_when_it_failed() {
    let html = "<p>Before</p><p><img src=a.png alt='A long description of it'></p><p>After</p>";
    let waiting = view(html, 80, Some(&[]));
    assert_eq!(waiting.images[0].width, 0);
    assert!(waiting.text().contains("A long description of it"));
    let page = view(html, 80, Some(&[("a.png", 400, 200)]));
    assert_eq!((page.images[0].width, page.images[0].height), (40, 10));
    assert!(find(&page, "After").0 >= page.images[0].line + 10);
    let failed = view(html, 80, Some(&[("a.png", 0, 0)]));
    assert_eq!(failed.images[0].width, 0);
    assert!(failed.text().contains("A long description of it"));
}
#[test]
fn large_and_tall_pictures_shrink_to_the_page_and_keep_their_shape() {
    let page = view("<img src=a.png width=4000 height=1000>", 60, Some(&[]));
    assert_eq!((page.images[0].width, page.images[0].height), (60, 8));
    let page = view("<img src=a.png width=500 height=4000>", 60, Some(&[]));
    assert_eq!((page.images[0].width, page.images[0].height), (5, 20));
    // An icon of a few pixels says nothing in a cell or two.
    let page = view("<img src=a.png alt=x width=16 height=16>", 60, Some(&[]));
    assert_eq!(page.images[0].width, 0);
}
#[test]
fn linked_pictures_in_a_line_share_rows_and_wrap() {
    let one = "<a href='/N'><img src='N.png' width=200 height=100></a> ";
    let html: String = (1..=4)
        .map(|n| one.replace('N', &n.to_string()))
        .collect::<String>()
        + "<p>After</p>";
    let page = view(&html, 60, Some(&[]));
    let at: Vec<_> = page
        .images
        .iter()
        .map(|i| (i.line, i.column, i.width, i.height))
        .collect();
    assert_eq!(at[0], (0, 3, 20, 5));
    assert_eq!(at[1], (0, 27, 20, 5));
    assert_eq!((at[2].0, at[2].1), (5, 3), "{at:?}\n{}", page.text());
    for (n, image) in page.images.iter().enumerate() {
        let marker = format!("[{}]", n + 1);
        assert_eq!(find(&page, &marker), (image.line, image.column - 3));
        assert_eq!(page.links[n].line, image.line);
    }
    assert!(find(&page, "After").0 >= 10);
}
#[test]
fn text_flows_beside_a_float_and_returns_to_full_width_below_it() {
    for (side, column) in [("left", 0), ("right", 40)] {
        let html = format!("<div><div style='float:{side};width:200px'><p>BOX one</p><p>two</p><p>three</p></div><p>{}</p></div>", WORDS.repeat(3));
        let page = view(&html, 60, None);
        assert_eq!(find(&page, "BOX one"), (0, column), "{}", page.text());
        let (row, start) = find(&page, "alpha");
        assert_eq!((row, start), (0, if side == "left" { 21 } else { 0 }));
        let bottom = find(&page, "three").0;
        for (at, line) in page.lines.iter().enumerate() {
            let words = if side == "left" {
                line.chars().skip(21).collect::<String>()
            } else {
                line.chars().take(39).collect()
            };
            if at <= bottom {
                assert!(!words.trim().is_empty(), "row {at}:\n{}", page.text());
            }
        }
        let below = page.lines[bottom + 1].trim_end();
        assert!(
            !below.starts_with(' ') && UnicodeWidthStr::width(below) > 45,
            "{}",
            page.text()
        );
        assert_eq!(page.text().matches("omega").count(), 3);
        page.validate().unwrap();
    }
}
#[test]
fn clear_and_clipping_parents_end_a_float() {
    let html = "<div><div style='float:left;width:100px'>L1<br>L2<br>L3</div><p>beside</p><p style='clear:both'>below</p></div>";
    let page = view(html, 60, None);
    assert_eq!(find(&page, "beside").0, 0);
    assert!(find(&page, "below").0 >= 3, "{}", page.text());
    let html = "<div style='overflow:hidden'><div style='float:left;width:100px'>L1<br>L2<br>L3</div>beside</div><p>below</p>";
    let page = view(html, 60, None);
    assert!(find(&page, "below").0 >= 3, "{}", page.text());
}
#[test]
fn a_float_without_room_for_text_beside_it_stays_in_the_flow() {
    let html = "<div style='float:left;width:300px'>WIDE</div><p>text</p>";
    let page = view(html, 40, None);
    assert!(find(&page, "text").0 > find(&page, "WIDE").0);
    assert_eq!(find(&page, "text").1, 0);
}
#[test]
fn a_right_float_shares_the_row_of_the_title_before_it() {
    let page = view(
        "<div>Release notes <span style='float:right'>12 May</span></div><p>Body</p>",
        40,
        None,
    );
    assert_eq!(find(&page, "Release notes"), (0, 0));
    assert_eq!(find(&page, "12 May"), (0, 34));
}
#[test]
fn empty_background_padding_compacts_and_keeps_interactive_rows() {
    let page = view(
        "<div style='background:#123456;padding-block:72px'><p>Before</p><p><a href=/next>Next</a></p></div><p>After</p>",
        80,
        None,
    );
    let (before, _) = find(&page, "Before");
    let (after, _) = find(&page, "After");
    assert!(before <= 1 && after - before <= 3, "{}", page.text());
    let link = &page.links[0];
    assert!(page.lines[link.line].contains("Next"));
    assert!(page
        .backgrounds
        .iter()
        .any(|paint| paint.line <= before && link.line < paint.line + paint.height));
    page.validate().unwrap();
}

#[test]
fn a_float_with_inline_markup_keeps_the_status_phrase_together() {
    let page = view(
        "<footer><span style='float:left'><strong>1</strong> item left</span><a href=/all>All</a></footer>",
        80,
        None,
    );
    assert_eq!(find(&page, "1 item left"), (0, 0));
    assert!(find(&page, "All").1 >= "1 item left".len());
}

#[test]
fn an_open_menu_covers_the_page_instead_of_pushing_it_down() {
    let html = format!("<div><button data-metis-node-id=1>Menu</button><div role=menu style='position:absolute;top:100%'><a href=/one>First</a><br><a href=/two>Second</a></div></div>{}", "<p>content row that is long enough</p>".repeat(8));
    let page = view(&html, 60, None);
    let closed = view(
        &html.replace("role=menu style='", "role=menu style='display:none;"),
        60,
        None,
    );
    assert_eq!(page.lines.len(), closed.lines.len(), "{}", page.text());
    let (row, column) = find(&page, "First");
    assert_eq!(row, find(&page, "Menu").0 + 2, "{}", page.text());
    let layer = &page.layers[0];
    assert!(layer.line < row && layer.column < column);
    let link = page.links.iter().find(|l| l.target == "/one").unwrap();
    assert_eq!(link.line, row);
    // What is not covered is still there.
    assert!(page.lines[row].contains("long enough"), "{}", page.text());
}
#[test]
fn an_open_dialog_becomes_its_own_rows_and_a_closed_one_none() {
    let dialog = |style: &str, extra: &str| {
        format!("<body><div style='position:fixed;top:0;right:0;bottom:0;left:0;{style}'><div role=dialog aria-modal=true {extra}><h2>Sign in</h2><p>Welcome back</p><button data-metis-node-id=5>Close</button></div></div><p>Page text</p></body>")
    };
    let page = view(&dialog("", ""), 80, None);
    let popup = page.popup.clone().expect("popup");
    let title = find(&page, "Sign in").0;
    assert!((popup.line..popup.line + popup.height).contains(&title));
    assert!(find(&page, "Page text").0 < popup.line);
    assert_eq!(page.text().matches("Welcome back").count(), 1);
    assert_eq!(popup.line + popup.height, page.lines.len());
    // Centered, with a frame around all of it.
    assert!(popup.column.abs_diff(80 - popup.width - popup.column) <= 1);
    assert!(page
        .borders
        .iter()
        .any(|b| b.line == popup.line && b.height == popup.height && b.width == popup.width));
    // The usual sheet and box beside each other.
    let html = "<p>Page text</p><div style='position:fixed;inset:0'></div><div role=dialog style='position:fixed;top:50%;left:50%'><p>Sign in</p></div>";
    assert!(view(html, 80, None).popup.is_some());
    // A chat box in the corner does not stop anyone from reading the page.
    let html = "<div role=dialog style='position:fixed;bottom:0;right:0'><p>Chat</p></div><p>Page text</p>";
    assert!(view(html, 80, None).popup.is_none());
    for (style, extra) in [
        ("display:none", ""),
        ("visibility:hidden", ""),
        ("opacity:0;pointer-events:none", ""),
        ("", "aria-hidden=true"),
    ] {
        assert!(
            view(&dialog(style, extra), 80, None).popup.is_none(),
            "{style} {extra}"
        );
    }
}
#[test]
fn a_video_gets_a_numbered_player_with_its_poster() {
    let html = "<video src=/v.mp4 poster=/p.jpg title='Launch film' width=640 height=360></video>";
    let page = view(html, 80, Some(&[]));
    let video = &page.videos[0];
    assert_eq!((video.width, video.height), (64, 18));
    assert_eq!(page.links[0].video, Some(0));
    assert!(page.text().contains("▶ Launch film"));
    assert_eq!(page.images[0].target, "/p.jpg");
    assert_eq!(
        (page.images[0].line, page.images[0].width),
        (video.line, 64)
    );
    let plain = view(html, 80, None);
    assert!(plain.links.is_empty() && plain.text().contains("Launch film"));
}
#[test]
fn boxes_from_a_worker_are_checked() {
    let good = view("<img src=a.png width=100 height=100>", 60, Some(&[]));
    for damage in [
        (|p: &mut Page| p.images[0].height = 0) as fn(&mut Page),
        |p| p.images[0].height = 60,
        |p| p.images[0].width = 5000,
        |p| p.images[0].column = usize::MAX,
        |p| {
            p.popup = Some(Popup {
                line: 0,
                height: 1,
                column: 0,
                width: 10,
            })
        },
        |p| {
            p.popup = Some(Popup {
                line: 0,
                height: usize::MAX,
                column: 0,
                width: 10,
            })
        },
        |p| {
            p.layers.push(Layer {
                line: 0,
                column: 0,
                width: 1,
                height: 1,
                backgrounds: 9,
                borders: 0,
                images: 0,
            })
        },
    ] {
        let mut page = good.clone();
        damage(&mut page);
        assert!(page.validate().is_err());
    }
}

fn plain(html: &str) -> Vec<String> {
    let page = render(html.as_bytes(), 60).unwrap();
    let lines = page.lines.iter().map(|line| line.trim_end().to_owned());
    lines.filter(|line| !line.is_empty()).collect()
}
#[test]
fn lists_are_numbered_and_wrapped_items_stay_clear_of_their_marker() {
    assert_eq!(
        plain("<ol start=9><li>nine<li><p>ten</p><li value=20>twenty<li>next</ol>"),
        ["9. nine", "10. ten", "20. twenty", "21. next"]
    );
    assert_eq!(
        plain("<ol reversed><li>c<li>b</ol><ol type=a><li>x</ol><ol style='list-style-type:upper-roman' start=4><li>y</ol>"),
        ["2. c", "1. b", "a. x", "IV. y"]
    );
    assert_eq!(
        plain("<ul><li>one<ol><li>deep</ol><li>two</ul>"),
        ["• one", "  1. deep", "• two"]
    );
    let long = plain(&format!("<ul><li>{}</ul>", "word ".repeat(20)));
    assert!(
        long[0].starts_with("• word") && long[1].starts_with("  word"),
        "{long:?}"
    );
    // A short sentence is not a marker, and an item can hold only a link.
    assert_eq!(plain("<div>Yes.<div>No.</div></div>"), ["Yes.", "No."]);
    assert_eq!(
        plain("<ol><li><a href=/x><div>Go</div></a></ol>"),
        ["1. [1]Go"]
    );
    assert_eq!(plain("<ol style='list-style:none'><li>bare</ol>"), ["bare"]);
    assert_eq!(
        plain("<style>.menu{list-style:none}ul{list-style-type:disc}</style><ul class=menu><li>entry</ul>"),
        ["entry"]
    );
}
#[test]
fn generated_text_is_drawn_where_it_says_something() {
    let css = "<style>.q::before{content:'→ '}.q:after{content:' ('attr(data-n)')'}\
        .off::after{content:'no';display:none}.tip::after{content:'tip';position:absolute}\
        .icon::before{content:'\\e900'}.count::before{content:counter(n)}\
        .var::before{content:var(--t)}.close::before{content:'×'}\
        .block::before{content:'Note';display:block}*,::before{--z:1}.clear::after{content:''}</style>";
    let text = |body: &str| plain(&format!("{css}{body}")).join("|");
    assert_eq!(text("<p class=q data-n=Two>one</p>"), "→ one (Two)");
    assert_eq!(text("<p class='off tip icon count clear'>one</p>"), "one");
    assert_eq!(
        text("<p class=off>a</p><p class=tip>b</p><p class=icon>c</p><p class=count>d</p>"),
        "a|b|c|d"
    );
    assert_eq!(
        text("<p class=var style='--t:\"Kept Case \"'>x</p>"),
        "Kept Case x"
    );
    assert_eq!(text("<p class=block>body</p>"), "Note|body");
    assert_eq!(
        text("<a href=/x class=close aria-label=Close></a>"),
        "[1] Close"
    );
}
#[test]
fn text_marks_keep_their_meaning_in_cells() {
    assert_eq!(
        plain("<p>x<sup>2</sup> 10<sup>5</sup> 1<sup>st</sup> a<sup><a href=/n>3</a></sup></p>"),
        ["x² 10^5 1st a[1]3"]
    );
    assert_eq!(
        plain("<p style='text-transform:uppercase'>đẹp <button>Ok</button></p>"),
        ["ĐẸP Ok"]
    );
    assert_eq!(
        plain("<p style='text-transform:capitalize'>it's a day</p>"),
        ["It's A Day"]
    );
    assert_eq!(
        plain("<progress value=2 max=4>half</progress> <meter value=9 min=5 max=10></meter>"),
        ["[#####-----] 50% [########--] 80%"]
    );
    assert_eq!(
        plain("<progress>working</progress><meter value=nan>odd</meter>"),
        ["workingodd"]
    );
    let page = render(b"<p>a</p><hr style='border:0;height:1px'><p>b</p>", 40).unwrap();
    assert_eq!((page.borders.len(), page.borders[0].width), (1, 40));
    assert_eq!(page.borders[0].line, 1);
    let page = render(b"<p>a</p><hr hidden><p>b</p>", 40).unwrap();
    assert!(page.borders.is_empty());
}

#[test]
fn a_float_below_another_leaves_the_text_beside_both() {
    let words = "word ".repeat(60);
    // Too wide for one row, or told to go below.
    for (style, column) in [("width:320px", 28), ("width:200px;clear:right", 40)] {
        let rows = plain(&format!(
            "<div style='float:right;{style}'>First<br>one</div>\
             <div style='float:right;{style}'>Second</div><p>{words}</p>"
        ));
        let beside = |text: &str| {
            let row = rows.iter().find(|row| row.contains(text)).unwrap();
            assert!(row.starts_with("word"), "{rows:?}");
            assert_eq!(row.find(text), Some(column), "{rows:?}");
        };
        beside("First");
        beside("Second");
        assert!(
            rows[0].contains("First") && rows[2].contains("Second"),
            "{rows:?}"
        );
    }
}
