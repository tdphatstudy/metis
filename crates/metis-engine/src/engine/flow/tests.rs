use super::super::{render_parsed, Page, ParsedDocument, Pictures};

fn lay(html: &str, width: usize) -> Page {
    lay_with(html, width, None)
}

fn lay_with(html: &str, width: usize, pictures: Option<Pictures>) -> Page {
    lay_as(html, width, pictures, false)
}

/// `live`: as a page whose scripts run, where every control can be used in place.
fn lay_as(html: &str, width: usize, pictures: Option<Pictures>, live: bool) -> Page {
    let mut parsed =
        ParsedDocument::parse(html.as_bytes(), crate::limits::ResourceMode::Standard).unwrap();
    parsed.new_layout = true;
    parsed.pictures = pictures.map(std::rc::Rc::new);
    parsed.live = live;
    let none = Default::default();
    let sources = crate::css_import::Sources {
        raw: &none,
        expanded: &none,
    };
    let page = render_parsed(&parsed, width, sources, "https://metis.invalid/", &[]).unwrap();
    page.validate().unwrap();
    page
}

fn rows(html: &str, width: usize) -> Vec<String> {
    lay(html, width).lines
}

#[test]
fn blocks_stack_and_inline_text_flows_between_them() {
    assert_eq!(
        rows(
            "<style>body{margin:0}</style><div>one <b>two</b><div>three</div>four</div>",
            40
        ),
        ["one two", "three", "four"]
    );
    assert_eq!(
        rows("<body><span>Sign in</span> <span>Sign up</span>", 40),
        ["Sign in Sign up"]
    );
}

#[test]
fn flex_rows_and_grids_put_boxes_side_by_side() {
    assert_eq!(
        rows(
            "<style>body{margin:0}.r{display:flex;justify-content:space-between}</style>\
              <div class=r><span>Home</span><span>About</span></div>",
            20
        ),
        ["Home           About"]
    );
    assert_eq!(
        rows("<style>body{margin:0}.g{display:grid;grid-template-columns:10ch 1fr;column-gap:2ch}</style>\
              <div class=g><div>Name</div><div>Metis</div><div>Kind</div><div>browser</div></div>", 40),
        ["Name        Metis", "Kind        browser"]
    );
}

#[test]
fn a_named_grid_area_places_its_item() {
    let page = rows(
        "<style>body{margin:0}.g{display:grid;grid-template-columns:8ch 8ch;\
         grid-template-areas:'side main'}.m{grid-area:main}.s{grid-area:side}</style>\
         <div class=g><div class=m>Main</div><div class=s>Side</div></div>",
        40,
    );
    assert_eq!(page, ["Side    Main"]);
}

#[test]
fn a_float_keeps_its_side_and_the_text_wraps_beside_it() {
    let page = rows(
        "<style>body{margin:0}.f{float:right;width:6ch}</style>\
         <div class=f>Box</div><p style='margin:0'>one two three four five six</p>",
        20,
    );
    assert_eq!(page[0], "one two three Box");
    assert!(page[1].starts_with("four"), "{page:?}");
}

#[test]
fn links_are_numbered_in_order_and_stand_where_their_text_does() {
    let page = lay(
        "<body><ul><li><a href=/a>Alpha</a></li><li><a href=/b><div>Beta</div></a></li></ul>\
         <p><a href=/c><img src=/c.png></a></p>",
        40,
    );
    let text = page.text();
    assert!(text.contains("• [1]Alpha"), "{text}");
    assert!(text.contains("[2]Beta"), "{text}");
    for (index, link) in page.links.iter().enumerate() {
        assert!(
            page.lines[link.line].contains(&format!("[{}]", index + 1)),
            "{index}: {text}"
        );
    }
    assert_eq!(page.links.len(), 3, "{text}");
}

#[test]
fn a_table_lines_its_columns_up() {
    let page = rows(
        "<style>body{margin:0}</style><table><tr><th>Item</th><th>Price</th></tr>\
         <tr><td>Apple</td><td>1</td></tr><tr><td colspan=2>Total of all</td></tr></table>",
        40,
    );
    assert_eq!(page.len(), 3, "{page:?}");
    // The spanning cell widens the columns; they still line up.
    assert_eq!(page[0].find("Price"), page[1].find('1'), "{page:?}");
    assert!(page[0].starts_with("Item") && page[1].starts_with("Apple"));
    assert_eq!(page[2], "Total of all");
}

#[test]
fn a_row_too_narrow_to_read_wraps_instead() {
    let prose = "The quick brown fox jumps over the lazy dog again and again. ".repeat(3);
    let html = format!(
        "<style>body{{margin:0}}.r{{display:flex}}.a{{width:90%}}</style>\
         <div class=r><div class=a>{prose}</div><div class=b>{prose}</div></div>"
    );
    let page = rows(&html, 40);
    assert!(
        page.iter().filter(|line| line.len() > 20).count() > 4,
        "{page:#?}"
    );
}

#[test]
fn a_linked_picture_as_wide_as_its_box_keeps_its_number_beside_it() {
    let pictures = [("/logo.png".to_owned(), (100, 100))].into_iter().collect();
    let page = lay_with(
        "<style>body{margin:0}.logo{width:80px}.logo img{width:100%}</style>\
         <div class=logo><a href=/job><img src=/logo.png alt=Logo></a></div>",
        40,
        Some(pictures),
    );
    let image = &page.images[0];
    assert_eq!(image.line, 0, "{image:?} {:?}", page.lines);
    assert!(page.lines[0].starts_with("[1]"), "{:?}", page.lines);
    assert!(image.column >= 3, "{image:?}");
}

#[test]
fn a_table_cell_is_never_narrower_than_its_longest_word() {
    let page = rows(
        "<style>body{margin:0}</style><table><tr><td style=width:20px>identification</td>\
         <td>words here</td></tr></table>",
        60,
    );
    assert_eq!(page.len(), 1, "{page:?}");
    assert!(page[0].starts_with("identification"), "{page:?}");
}

#[test]
fn a_linked_icon_in_a_narrow_table_cell_stays_on_one_row() {
    let html = "<style>body{margin:0}</style><table width=100%><tr><td style=width:18px>\
                <a href=/home><img src=/y.svg alt=Y></a></td><td>news</td></tr></table>";
    let text = rows(html, 60);
    assert!(text[0].starts_with("[1]Y"), "{text:?}");
    let pictures = [("/y.svg".to_owned(), (18, 18))].into_iter().collect();
    let page = lay_with(html, 60, Some(pictures));
    assert_eq!(page.images[0].line, 0, "{:?}", page.lines);
}

#[test]
fn an_icon_too_narrow_for_its_description_is_a_mark_instead() {
    let text = rows(
        "<style>body{margin:0}.r{display:grid;grid-template-columns:30px 1fr;column-gap:8px}</style>\
         <div class=r><div><img src=/a.png alt=icon-0></div><div>Genuine goods</div></div>",
        40,
    );
    assert!(
        text[0].contains('▪') && text[0].contains("Genuine"),
        "{text:?}"
    );
    assert!(!text.concat().contains("ico"), "{text:?}");
}

#[test]
fn a_picture_keeps_its_cells_and_is_listed_there() {
    let pictures = [("/logo.png".to_owned(), (100, 100))].into_iter().collect();
    let page = lay_with(
        "<style>body{margin:0}.r{display:flex;column-gap:1ch}</style>\
         <div class=r><img src=/logo.png alt=Logo><span>Company</span></div>",
        40,
        Some(pictures),
    );
    let image = &page.images[0];
    assert_eq!((image.line, image.column), (0, 0));
    assert!(image.width >= 5 && image.height >= 3, "{image:?}");
    assert!(
        page.lines[0].starts_with("Logo") && page.lines[0].contains("Company"),
        "{:?}",
        page.lines
    );
}

#[test]
fn backgrounds_borders_headings_and_main_are_reported() {
    let page = lay(
        "<style>body{margin:0}.c{background:#ff0000;border:1px solid #000}</style>\
         <nav>Menu</nav><main><h1>Title</h1><div class=c>Card</div></main>",
        30,
    );
    assert_eq!(page.backgrounds.len(), 1);
    assert_eq!(page.borders.len(), 1);
    let main = page.main.unwrap();
    assert_eq!(page.headings.len(), 1);
    assert_eq!(page.lines[page.headings[0]].trim(), "Title");
    assert!(main <= page.headings[0] && main > 0);
}

#[test]
fn deep_and_huge_documents_are_refused_or_bounded() {
    let deep = format!("<body>{}x", "<div>".repeat(400));
    let parsed = {
        let mut parsed =
            ParsedDocument::parse(deep.as_bytes(), crate::limits::ResourceMode::Standard).unwrap();
        parsed.new_layout = true;
        parsed
    };
    let none = Default::default();
    let sources = crate::css_import::Sources {
        raw: &none,
        expanded: &none,
    };
    let error = render_parsed(&parsed, 80, sources, "https://metis.invalid/", &[]).unwrap_err();
    assert!(error.to_string().contains("complexity"), "{error}");
    // A negative or enormous value in a style must not move text off the page.
    let page = lay(
        "<div style='margin-left:999999px;width:calc(100% - 999999px)'>still here</div>",
        30,
    );
    assert!(page.text().contains("still"), "{:?}", page.lines);
}

#[test]
fn a_colour_that_cannot_be_read_does_not_break_the_page() {
    let page = lay(
        "<style>div{border:1px solid color-mix(in lab, light-dark(#000, #fff) 10%, #abc)}</style>\
         <div>framed</div>",
        30,
    );
    assert_eq!(page.borders.len(), 1);
    let color = page.borders[0].sides[0].color.as_deref();
    assert!(
        color.is_none_or(|c| crate::colors::rgb(c).is_some()),
        "{color:?}"
    );
}

#[test]
fn boxes_that_clear_start_below_the_whole_box_before_them() {
    // A list of entries, each with a floated vote column beside two rows of text.
    let entry = "<li><div class=v>12</div><div><p>title</p><p>byline</p></div></li>";
    let html = format!(
        "<style>body,ul,p{{margin:0;padding:0}}ul{{list-style:none}}li{{clear:both}}\
         .v{{float:left;width:6ch}}</style><ul>{entry}{entry}</ul>"
    );
    assert_eq!(
        rows(&html, 40),
        ["12     title", "byline", "12     title", "byline"]
    );
    let clearfix = "<style>body,p{margin:0}.row::after{content:'';display:table;clear:both}\
         .v{float:left;width:6ch}</style>\
         <div class=row><div class=v>a<br>b<br>c</div>one</div><p>two</p>";
    assert_eq!(rows(clearfix, 40), ["a      one", "b", "c", "two"]);
}

#[test]
fn newspaper_columns_stand_side_by_side_in_order() {
    let html = "<style>body,ul,li{margin:0;padding:0}ul{list-style:none;columns:3}</style>\
         <ul><li>one</li><li>two</li><li>three</li><li>four</li><li>five</li><li>six</li></ul>";
    let page = rows(html, 60);
    assert_eq!(page.len(), 2, "{page:?}");
    let words: Vec<_> = page[0].split_whitespace().collect();
    assert_eq!(words, ["one", "three", "five"]);
    assert_eq!(rows(html, 10).len(), 6, "narrow screens stack them");
}

#[test]
fn words_of_neighbouring_boxes_do_not_run_together() {
    let page = rows(
        "<style>body,ul{margin:0;padding:0}ul{display:flex;list-style:none}</style>\
         <ul><li><button>1</button></li><li><button>2</button></li><li><button>3</button></li></ul>",
        30,
    );
    assert_eq!(page, ["1 2 3"]);
}

#[test]
fn a_row_pushed_past_the_left_edge_wraps() {
    let page = rows(
        "<style>body,ul{margin:0;padding:0}ul{display:flex;justify-content:flex-end;list-style:none}\
         li{flex:none}</style><ul><li>Alpha section</li><li>Beta section</li><li>Gamma section</li></ul>",
        30,
    );
    let text = page.join("\n");
    for name in ["Alpha section", "Beta section", "Gamma section"] {
        assert!(text.contains(name), "{page:?}");
    }
}

#[test]
fn a_small_icon_beside_words_adds_none() {
    let page = lay(
        "<a href=/a>Docs <img src=/i.svg alt='submenu dropdown icon' width=24 height=24></a> \
         <a href=/b><img src=/j.svg alt=Search width=24 height=24></a>",
        60,
    );
    assert_eq!(page.lines, ["[1]Docs [2]Search"]);
    assert_eq!(page.images.len(), 2);
}

#[test]
fn a_skip_link_parked_outside_the_page_is_not_drawn() {
    let page = rows(
        "<style>body{margin:0}.skip{position:absolute;top:-40px}</style>\
         <a class=skip href='#main'>Skip to content</a><a href='#top'>Top</a><p id=main>Body</p>",
        40,
    );
    assert!(!page.join("\n").contains("Skip"), "{page:?}");
    assert!(page.join("\n").contains("[1]Top"), "{page:?}");
}

#[test]
fn a_hint_whose_words_are_hidden_covers_nothing() {
    let page = |inner: &str| {
        lay_as(
            &format!(
                "<style>.off{{display:none}}</style><p style='margin:0'>Before</p><div role=tooltip style='position:absolute;\
                 padding:16px 10px;background:#666'>{inner}</div><p style='margin:0'>New words here</p>"
            ),
            40,
            None,
            true,
        )
    };
    let hidden = page("<span class=off>From the description</span>");
    assert!(
        hidden.text().contains("New words here"),
        "{}",
        hidden.text()
    );
    assert!(hidden.layers.is_empty());
    // One that says something is still drawn over the page.
    let shown = page("<span>From the description</span>");
    assert_eq!(shown.layers.len(), 1);
    assert!(shown.text().contains("From the description"));
}

#[test]
fn a_closed_menu_out_of_the_flow_keeps_no_room() {
    let page = lay(
        "<style>body{margin:0}.row{display:flex}.d{position:relative}\
         .m{position:absolute;opacity:0;pointer-events:none}</style><div class=row><div class=d><a href=/a>Docs</a>\
         <div class=m><a href=/x>Hidden one</a><br><a href=/y>Hidden two</a></div></div>\
         <a href=/b>Blog</a></div>",
        60,
    );
    assert_eq!(page.lines.len(), 1, "{:?}", page.lines);
    assert_eq!(page.links.len(), 2);
}

#[test]
fn the_rows_of_a_list_item_stand_under_its_text() {
    let page = rows(
        &format!(
            "<style>body{{margin:0}}</style><ul><li>{}</ul>",
            "word ".repeat(12)
        ),
        30,
    );
    assert!(page[0].starts_with("• word"), "{page:?}");
    assert!(page[1].starts_with("  word"), "{page:?}");
}

#[test]
fn a_frame_written_into_the_page_shows_its_words_but_not_the_frames_inside_it() {
    let page = lay(
        "<style>body{margin:0}</style><p>Before</p>\
         <iframe srcdoc=\"<p>Note</p><a href=/x>Read</a><iframe srcdoc='deep'></iframe>\"></iframe>\
         <p>After</p>",
        40,
    );
    let text = page.text();
    assert!(text.contains("Note") && text.contains("Read"), "{text}");
    assert!(!text.contains("deep") && !text.contains("[1]"), "{text}");
    assert!(page.links.is_empty());
    let many = "<iframe srcdoc='<p>inner</p>'></iframe>".repeat(9);
    assert_eq!(lay(&many, 40).text().matches("inner").count(), 4);
    let huge = format!(
        "<iframe srcdoc='{}'></iframe><p>Rest</p>",
        "x ".repeat(40_000)
    );
    assert_eq!(lay(&huge, 40).text().trim(), "Rest");
}

#[test]
fn a_banner_pinned_to_the_bottom_is_numbered_after_the_page() {
    let page = lay(
        "<style>body{margin:0}.c{position:fixed;bottom:0;left:0;right:0}</style>\
         <div class=c>We use cookies <a href=/accept>Accept</a></div><a href=/>Home</a>",
        60,
    );
    assert_eq!(page.links[0].target, "/");
    assert_eq!(page.links[1].target, "/accept");
    assert!(page.links[0].line < page.links[1].line, "{:?}", page.lines);
}

#[test]
fn a_picture_named_by_the_words_beside_it_does_not_say_them_twice() {
    let say = |alt: &str| {
        let html =
            format!("<a href=/a><img src=i.png alt='{alt}' width=90> <span>Phụ kiện</span></a>");
        lay(&html, 60).text()
    };
    assert_eq!(say("phụ  kiện").matches("ụ").count(), 1);
    assert!(say("Tai nghe").contains("Tai nghe Phụ kiện"));
}

#[test]
fn a_launcher_in_the_corner_is_as_wide_as_its_words_and_takes_few_rows() {
    let page = lay(
        "<style>body{margin:0}button{position:fixed;bottom:20px;right:20px;display:inline-flex;\
         padding:24px 16px;height:80px;background:#639}span{display:block;padding:20px 0}\
         </style><button><span>Ask us</span></button><p>Page</p>",
        60,
    );
    let dock = page.dock.expect("pinned");
    assert_eq!(page.lines.len() - dock, 1, "{:?}", page.lines);
    assert!(
        page.lines[dock].starts_with("          ") && page.lines[dock].contains("Ask us"),
        "{:?}",
        page.lines
    );
    let fill = page.backgrounds.iter().find(|b| b.line == dock).unwrap();
    assert!(
        fill.width < 20 && fill.column + fill.width == 60,
        "{fill:?}"
    );
}

#[test]
fn cards_that_hold_blocks_sit_side_by_side_and_wrap() {
    let html = "<style>body{margin:0}.card{display:inline-block;margin-right:1ch}</style>\
        <div><div class=card><p>Alpha</p></div><div class=card><p>Beta</p></div></div>";
    let wide = rows(html, 40);
    assert!(wide.iter().any(|r| r.contains("Alpha Beta")), "{wide:?}");
    let narrow = rows(html, 8);
    assert!(
        !narrow.iter().any(|r| r.contains("Alpha Beta")),
        "{narrow:?}"
    );
}

#[test]
fn a_table_of_data_is_ruled_and_one_that_arranges_the_page_is_not() {
    let table = "<tr><td>Name</td><td>Value</td></tr><tr><td>One</td><td>1</td></tr>";
    let data = rows(
        &format!("<style>body{{margin:0}}</style><table>{table}</table>"),
        40,
    );
    assert_eq!(data, ["Name | Value", "One  | 1"]);
    let layout = rows(
        &format!("<style>body{{margin:0}}</style><table border=0>{table}</table>"),
        40,
    );
    assert!(!layout.join("").contains('|'), "{layout:?}");
}

#[test]
fn a_table_with_fixed_columns_is_not_widened_by_what_it_holds() {
    let long = "Auto merge of a pull request that has a very long title indeed";
    let page = |layout: &str, columns: usize| {
        rows(
            &format!(
                "<style>body{{margin:0}}table{{width:100%;{layout}}}div{{white-space:nowrap;\
                 overflow:hidden}}</style><table><tr><th style='width:40%'>Name</th>\
                 <th style='width:40%'>Message</th><th>Date</th></tr><tr><td>src</td>\
                 <td><div>{long}</div></td><td>yesterday</td></tr></table>"
            ),
            columns,
        )
    };
    let table = page("table-layout:fixed", 56);
    assert_eq!(table[0].find('|'), Some(21), "{table:#?}");
    assert_eq!(table[0].rfind('|'), Some(44), "{table:#?}");
    assert!(
        table[1].starts_with("src") && table[1].contains("Auto merge"),
        "{table:#?}"
    );
    // Without a width the rule does not apply, and columns fit their content.
    let table = rows(
        "<style>body{margin:0}table{table-layout:fixed}</style>\
         <table><tr><td>Name</td><td>Value</td></tr><tr><td>One</td><td>1</td></tr></table>",
        40,
    );
    assert_eq!(table, ["Name | Value", "One  | 1"]);
}

#[test]
fn tabs_of_one_colour_are_kept_apart() {
    let page = rows(
        "<style>body{margin:0}.m{display:flex}.m div{background:white}</style>\
         <div class=m><div><button>HTML</button></div><div><button>CSS</button></div></div>",
        60,
    );
    assert_eq!(page, ["HTML CSS"]);
}

/// Pages put together at random from the boxes a layout can be asked for. Whatever comes
/// out has to be a page the broker accepts, at any width.
#[test]
fn random_box_trees_always_make_a_valid_page() {
    const STYLES: &[&str] = &[
        "",
        "display:flex",
        "display:flex;flex-wrap:wrap;justify-content:flex-end",
        "display:flex;flex-direction:column-reverse",
        "display:grid;grid-template-columns:1fr 200px min-content",
        "display:grid;grid-auto-flow:column;grid-template-rows:1fr 1fr",
        "float:left;width:40%",
        "float:right;width:900px",
        "clear:both",
        "position:fixed;top:0",
        "position:fixed;bottom:0;right:0",
        "position:absolute;top:100%;z-index:20",
        "border:1px solid red;padding:100px;margin:0 auto;max-width:30px",
        "display:inline-block",
        "display:none",
        "display:contents",
        "visibility:hidden",
        "columns:3",
        "white-space:pre",
        "width:0;height:2000px;background:navy",
    ];
    const TAGS: &[&str] = &[
        "div", "span", "ul", "li", "table", "tr", "td", "a", "button", "h2", "p", "dialog",
    ];
    const WORDS: &[&str] = &[
        "a",
        "Tiếng Việt",
        "e\u{302}\u{301}",
        "漢字漢字漢字",
        "👨‍👩‍👧‍👦🇻🇳",
        "supercalifragilisticexpialidocious_supercalifragilisticexpialidocious",
        "   \n\t ",
        "one two three four five six seven eight nine",
    ];
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut pick = move |count: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % count as u64) as usize
    };
    for round in 0..1000 {
        let mut html = String::new();
        let mut open: Vec<&str> = Vec::new();
        for _ in 0..pick(40) + 1 {
            match pick(5) {
                0 | 1 => {
                    let tag = TAGS[pick(TAGS.len())];
                    let style = STYLES[pick(STYLES.len())];
                    let extra = match tag {
                        "a" => " href=/x",
                        "dialog" => " open",
                        _ => "",
                    };
                    html.push_str(&format!("<{tag}{extra} style='{style}'>"));
                    open.push(tag);
                }
                2 => {
                    if let Some(tag) = open.pop() {
                        html.push_str(&format!("</{tag}>"));
                    }
                }
                3 => html.push_str("<img src=/p.png alt='a picture of something'><br>"),
                _ => html.push_str(WORDS[pick(WORDS.len())]),
            }
        }
        let width = [1, 2, 7, 20, 40, 80, 200][round % 7];
        let page = lay(&html, width);
        page.validate()
            .unwrap_or_else(|error| panic!("{error} at width {width}: {html}"));
    }
}

#[test]
fn an_empty_heading_beside_an_empty_list_item_leaves_the_page_valid() {
    for after in ["", "<p><br></p><p>Text</p>"] {
        let page = lay(
            &format!("<li></li><h2 style='float:left;width:40%'></h2>{after}"),
            40,
        );
        assert!(page.headings.is_empty(), "{:?}", page.headings);
    }
}

#[test]
fn menu_items_whose_link_fills_them_share_a_row() {
    let page = rows(
        "<style>body{margin:0}li{display:inline-block;margin-right:2ch}li a{display:block}\
         li ul{position:absolute;top:-999em}</style><ul><li><a href=/a>About</a><ul><li><a href=/x>Apps</a></li></ul></li>\
         <li><a href=/d>Downloads</a></li></ul>",
        60,
    );
    assert!(
        page.iter()
            .any(|row| row.contains("About") && row.contains("Downloads")),
        "{page:?}"
    );
}

#[test]
fn rules_written_inside_a_rule_select_what_is_inside_it() {
    let page = rows(
        "<style>body{margin:0}#nav{& li{display:inline-block;margin-right:1ch}\
         .gone{display:none}> li.first{text-transform:uppercase}\
         @media (min-width:1px){ul{margin:0;padding:0}}}\
         a:not([x='&{']){color:red}</style>\
         <div id=nav><ul><li>one</li><li>two</li><li class=gone>three</li></ul></div>\
         <ul><li class=gone>outside</li></ul>",
        60,
    );
    assert!(page.iter().any(|row| row == "one two"), "{page:?}");
    assert!(page.iter().any(|row| row.contains("outside")), "{page:?}");
}

#[test]
fn a_grid_column_is_as_wide_as_the_row_that_fills_it() {
    let page = rows(
        "<style>body{margin:0}.g{display:grid;grid-template-columns:1fr 1fr}\
         .l{display:flex;width:100%}.l a{white-space:nowrap;margin-right:8px}</style>\
         <div class=g><div class=l><a href=/1>Documentation</a><a href=/2>Playground</a>\
         <a href=/3>Tutorial</a></div><div>Alpha beta gamma delta epsilon zeta eta theta \
         iota kappa lambda mu nu xi omicron pi rho sigma tau</div></div>",
        80,
    );
    assert!(page[0].contains("[3]Tutorial"), "{page:?}");
}

#[test]
fn hidden_copies_that_keep_a_strip_scrolling_are_shown_once() {
    let page = rows(
        "<div><span>Free delivery</span> <span aria-hidden=true>Free delivery</span> \
         <span aria-hidden=true> Free  delivery </span></div>\
         <div><span aria-hidden=true>Shown though hidden from readers</span></div>",
        60,
    );
    assert_eq!(
        page.join(" ").matches("Free delivery").count(),
        1,
        "{page:?}"
    );
    assert!(page.join(" ").contains("Shown though"), "{page:?}");
}

#[test]
fn states_a_snapshot_shows_by_attributes_are_matched() {
    let page = rows(
        "<style>.a:enabled.b{display:none}.c:not(:enabled){display:none}\
         .d:optional{display:none}.e:required{display:none}</style>\
         <button class='a b'>gone1</button><button class='a b' disabled>kept1</button>\
         <button class=c disabled>gone2</button><button class=c>kept2</button>\
         <input class=d placeholder=gone3><input class=d required placeholder=kept3>\
         <input class=e required placeholder=gone4>",
        80,
    )
    .join(" ");
    for (word, shown) in [
        ("kept1", true),
        ("kept2", true),
        ("kept3", true),
        ("gone1", false),
        ("gone2", false),
        ("gone3", false),
        ("gone4", false),
    ] {
        assert_eq!(page.contains(word), shown, "{word}: {page}");
    }
}

#[test]
fn text_that_does_not_wrap_keeps_its_line_where_it_can() {
    let style =
        "<style>body{margin:0}.row{display:flex}.tab{white-space:nowrap;margin-right:8px}</style>";
    let tabs = rows(
        &format!(
            "{style}<div class=row><div class=tab>Getting started</div><div class=tab>Release notes</div>\
             <div>Alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu</div></div>"
        ),
        60,
    );
    assert!(
        tabs[0].starts_with("Getting started Release notes"),
        "{tabs:?}"
    );
    // Narrower than its words: it wraps, so nothing is lost off the edge of the screen.
    let narrow = rows(
        &format!("{style}<div class=tab>Getting started today</div>"),
        10,
    );
    assert_eq!(narrow, ["Getting", "started", "today"]);
}

#[test]
fn long_code_wraps_instead_of_running_under_the_column_beside_it() {
    let page = rows(
        "<style>body{margin:0}main{display:flex}pre{flex:1 1 0;min-width:0;overflow-x:auto;margin:0}aside{flex:0 0 200px}</style>\
         <main><pre><code>fn main() {\n    <b>let</b> serialized = serde_json::to_string(&amp;point).unwrap();\n}</code></pre><aside>beside</aside></main>",
        50,
    );
    let text = page.join("\n");
    let code: String = page
        .iter()
        .map(|row| row.chars().take(30).collect::<String>())
        .collect();
    let code: String = code.split_whitespace().collect();
    assert!(
        code.contains("letserialized=serde_json::to_string(&point).unwrap();}"),
        "{text}"
    );
    assert!(page[0].ends_with("beside"), "{text}");
    assert!(page[2].starts_with("      "), "{text}");
}

#[test]
fn lines_of_code_in_elements_of_their_own_start_together() {
    let code = |body: &str| {
        rows(
            &format!("<style>body{{margin:0}}</style><pre>{body}</pre>"),
            40,
        )
    };
    // The new line is a text of its own between two elements, as highlighters write it.
    assert_eq!(
        code("<b>&gt;&gt;&gt;</b> <i>a</i>\n<b>&gt;&gt;&gt;</b> <i>b</i>\n<i>c</i>\n"),
        [">>> a", ">>> b", "c"]
    );
    // An empty row between them is kept, once.
    let spaced = code("<b>a</b>\n\n<b>b</b>\n\n\n<b>c</b>");
    let spaced: Vec<_> = spaced.iter().map(|row| row.trim()).collect();
    assert_eq!(spaced, ["a", "", "b", "", "", "c"]);
}

#[test]
fn a_box_narrower_than_a_links_number_grows_to_hold_it() {
    let filler = "<a href=/0>x</a> ".repeat(12);
    for sizing in ["content-box", "border-box"] {
        let html = format!(
            "<p>{filler}</p><div style='display:flex'><div style='box-sizing:{sizing};width:36px;border:1px solid;overflow:hidden'>\
             <a href=/1><img src=x.png alt=''></a><a href=/2><img src=y.png alt=''></a></div><p>next</p></div>"
        );
        let text = lay(&html, 120).lines.join("\n");
        assert!(
            text.contains("[13]") && text.contains("[14]"),
            "{sizing}: {text}"
        );
        assert!(text.contains("next"), "{sizing}: {text}");
    }
    // A box with room keeps the width the page gave it.
    let page = rows(
        "<div style='display:flex'><div style='width:100px'><a href=/1>a</a></div><p>b</p></div>",
        40,
    );
    assert_eq!(
        page.iter().find(|row| row.contains("[1]")).unwrap(),
        "[1]a      b"
    );
}

#[test]
fn a_clipped_box_of_no_size_shows_nothing() {
    let seen = |style: &str| {
        let html = format!(
            "<style>:root{{--spacing:.25rem}}</style><div style='display:flex'><div style='{style}'>inside</div><p>beside</p></div>"
        );
        let text = rows(&html, 60).join("\n");
        assert!(text.contains("beside"), "{style}: {text}");
        text.contains("inside")
    };
    for shut in [
        "width:0;overflow:hidden",
        "height:0;overflow:hidden",
        "width:calc(var(--spacing) * 0);overflow:hidden",
        "height:calc(var(--spacing) * 0);overflow-y:clip",
        "width:0em;height:0rem;overflow:hidden",
    ] {
        assert!(!seen(shut), "{shut}");
    }
    for open in [
        "width:0",
        "width:0;overflow:hidden;flex:1",
        "width:0;overflow:hidden;flex-grow:1",
        "width:0;overflow:hidden;min-width:100px",
        "width:0;overflow:hidden;padding-left:80px",
        "height:0;overflow:auto;min-height:32px",
        "width:calc(var(--spacing) * 40);overflow:hidden",
    ] {
        assert!(seen(open), "{open}");
    }
}

#[test]
fn long_code_with_nothing_beside_it_stays_whole() {
    let code = "let serialized = serde_json::to_string(&point).unwrap();";
    let html = code.replace('&', "&amp;");
    for page in [
        format!("<pre>{html}</pre><p>below</p>"),
        // What stands beside another part of the page is not in the way.
        format!(
            "<div style='display:flex'><p>a</p><p>b</p></div><pre style='width:140px;border:1px solid'>{html}</pre>"
        ),
    ] {
        let page = rows(&page, 30);
        assert!(page.iter().any(|row| row.contains(code)), "{page:?}");
    }
}

#[test]
fn the_slides_a_carousel_cuts_off_do_not_cover_what_is_beside_it() {
    let pictures = || {
        ["/a.png", "/b.png", "/c.png"]
            .into_iter()
            .map(|name| (name.to_owned(), (300, 100)))
            .collect::<Pictures>()
    };
    let html = |overflow: &str| {
        let slides: String = ["a", "b", "c"]
            .iter()
            .map(|name| {
                format!("<div style='flex:0 0 300px'><a href=/{name}><img src=/{name}.png alt=''></a></div>")
            })
            .collect();
        format!(
            "<style>body{{margin:0}}</style><div style='display:flex'>\
             <div style='width:300px;{overflow}'><div style='display:flex'>{slides}</div></div>\
             <p>beside</p></div><p>below</p>"
        )
    };
    let drawn = |page: &Page| page.images.iter().filter(|image| image.width > 0).count();
    let page = lay_with(&html("overflow:hidden"), 100, Some(pictures()));
    assert_eq!(drawn(&page), 1, "{:?}", page.images);
    let text = page.lines.join("\n");
    assert!(text.contains("beside") && !text.contains("[2]"), "{text}");
    // They can still be listed and opened, from the row they would stand on.
    let below = page
        .lines
        .iter()
        .position(|row| row.contains("below"))
        .unwrap();
    assert_eq!((page.links.len(), page.images.len()), (3, 3));
    assert!(page.links.iter().all(|link| link.line < below));
    // Without the clipping a browser shows them, and so does Metis.
    let page = lay_with(&html(""), 100, Some(pictures()));
    assert_eq!(drawn(&page), 3, "{:?}", page.images);
    // Words are never dropped: their row wraps.
    let words = "<div style='overflow:hidden;width:200px;display:flex'><p style='flex:0 0 200px'>first slide words</p><p style='flex:0 0 200px'>second slide words</p></div>";
    let text = rows(words, 60).join("\n");
    assert!(text.contains("first") && text.contains("second"), "{text}");
}

#[test]
fn a_grid_share_that_may_shrink_keeps_its_part_of_the_row() {
    let side = |columns: &str| {
        let page = rows(
            &format!(
                "<style>body{{margin:0}}</style><div style='display:grid;grid-template-columns:{columns}'>\
                 <div>main words</div><div><div style='width:500px'>side words</div></div></div>"
            ),
            100,
        );
        page[0].find("side").unwrap()
    };
    assert_eq!(side("minmax(0,7fr) minmax(0,3fr)"), 70);
    assert_eq!(side("minmax(0px, 1fr) minmax(0, 1fr)"), 50);
    // A plain share grows to hold what stands in it.
    assert_eq!(side("7fr 3fr"), 50);
}

#[test]
fn columns_with_named_lines_are_columns() {
    let column = |page: &[String], word: &str| {
        let row = page.iter().find(|row| row.contains(word));
        row.unwrap_or_else(|| panic!("{word}: {page:?}"))
            .find(word)
            .unwrap()
    };
    // A page with two sidebars, its places named by areas and written in another order.
    let page = rows(
        "<style>body{margin:0}.page{display:grid;--side:minmax(10rem,1fr);\
         grid-template-columns:[full-start left-start] var(--side) [left-end] 2rem [content-start] minmax(0,48rem) [content-end] 2rem [right-start] var(--side) [full-end];\
         grid-template-areas:'left . header . right' 'left . body . right'}</style>\
         <div class=page><div style='grid-area:header'>HEADER</div><div style='grid-area:right'>RIGHT</div>\
         <div style='grid-area:body'>BODY</div><div style='grid-area:left'>LEFT</div></div>",
        120,
    );
    let at: Vec<_> = ["LEFT", "HEADER", "BODY", "RIGHT"]
        .iter()
        .map(|word| column(&page, word))
        .collect();
    assert_eq!(at[0], 0, "{page:?}");
    assert!(
        at[1] > 15 && at[1] == at[2] && at[3] >= at[1] + 70,
        "{at:?} {page:?}"
    );

    // An article whose pictures leave its column: places are named by lines alone.
    let page = rows(
        "<style>body{margin:0}.page{display:grid;grid-template-columns:[full-start] 1fr [text-start] 400px [text-end] 1fr [full-end]}\
         .page>*{grid-column:text}.page>.full{grid-column:full}.page>.end{grid-column:text-end/full-end}</style>\
         <div class=page><p>words</p><p class=full>wide</p><p class=end>aside</p><p style='grid-column:nowhere'>lost</p></div>",
        100,
    );
    assert_eq!(
        [
            column(&page, "words"),
            column(&page, "wide"),
            column(&page, "aside")
        ],
        [30, 0, 70]
    );
    assert!(page.iter().any(|row| row.contains("lost")), "{page:?}");

    // Repeated names count on, and a list that never ends is given up without an error.
    let page = rows(
        "<style>body{margin:0}</style><div style='display:grid;grid-template-columns:repeat(4,[c] 1fr) [end]'><p style='grid-column:c'>first</p><p style='grid-column-start:end;grid-column-end:auto'>x</p></div>",
        80,
    );
    assert_eq!(column(&page, "first"), 0, "{page:?}");
    let endless = format!(
        "<div style='display:grid;grid-template-columns:{}1fr'><p>kept</p></div><div style='display:grid;grid-template-columns:[open 1fr'><p>also</p></div>",
        "[a] 1fr ".repeat(400)
    );
    let page = rows(&endless, 80).join("\n");
    assert!(page.contains("kept") && page.contains("also"), "{page}");
}

#[test]
fn a_word_wider_than_its_button_is_not_cut() {
    let button = |style: &str| {
        rows(
            &format!(
                "<style>body{{margin:0}}</style><div style='display:flex'><button style='{style};padding:0;border:0'>Settings</button><p>next</p></div>"
            ),
            60,
        )
    };
    for style in ["width:40px", "max-width:40px", "width:3em"] {
        let page = button(style);
        assert!(page.join("\n").contains("Settings"), "{style}: {page:?}");
        assert!(page.join("\n").contains("next"), "{style}: {page:?}");
    }
    // Figures are words too.
    let page = rows(
        "<div style='display:flex'><b style='width:30px'>1,234,567</b><p>next</p></div>",
        60,
    );
    assert!(page.join("\n").contains("1,234,567"), "{page:?}");
    // A word nothing could hold is still broken, and the columns of a grid keep their places.
    let long = "x".repeat(300);
    let page = rows(&format!("<div style='width:50px'>{long}</div>"), 60);
    assert!(
        page.len() > 10 && page.iter().all(|row| row.len() <= 60),
        "{page:?}"
    );
    let grid = "<style>body{margin:0}</style><div style='display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr)'><p>international</p><p>side</p></div>";
    // (Half of the row, and the cell that keeps touching words apart.)
    let page = rows(grid, 20);
    assert_eq!(
        page.iter().find_map(|row| row.find("side")),
        Some(11),
        "{page:?}"
    );
}

#[test]
fn a_launcher_as_small_as_its_icon_still_takes_one_row() {
    let page = lay(
        "<style>.top{position:fixed;bottom:20px;right:20px;width:40px;height:40px;max-width:40px;border:1px solid;text-align:center}</style>\
         <p>Page</p><a class=top href='#'>Back to the top</a>",
        60,
    );
    let dock = page.dock.expect("pinned");
    assert_eq!(page.lines.len() - dock, 1, "{:?}", page.lines);
    assert!(
        page.lines[dock].ends_with("Back to the top"),
        "{:?}",
        page.lines
    );
}

#[test]
fn a_clipped_box_still_sets_its_boxes_in_a_row_and_its_columns_side_by_side() {
    for clip in ["", "overflow:hidden"] {
        let chip = |name: &str| format!("<span class=c><div><b>{name}</b></div></span>");
        let html = format!(
            "<style>body{{margin:0}}#k{{{clip}}}.c{{display:inline-flex}}</style><div id=k>{}{}{}</div>",
            chip("All"),
            chip("Shorts"),
            chip("Videos")
        );
        let page = lay(&html, 60);
        assert!(
            page.lines[0].contains("All") && page.lines[0].contains("Videos"),
            "{clip}: {:?}",
            page.lines
        );
        let html =
            format!("<style>body{{margin:0}}ul{{columns:2;margin:0;list-style:none;{clip}}}</style><ul><li>one<li>two</ul>");
        let page = lay(&html, 60);
        assert!(
            page.lines[0].contains("one") && page.lines[0].contains("two"),
            "{clip}: {:?}",
            page.lines
        );
    }
}

#[test]
fn an_icon_button_in_a_row_has_room_for_its_name_whatever_its_padding_leaves() {
    for style in [
        "padding:0",
        "padding:0 16px",
        "padding:0 16px;min-width:0;white-space:nowrap",
    ] {
        let html = format!(
            "<style>body{{margin:0}}button{{width:40px;box-sizing:border-box;border:0;flex:none;{style}}}v{{display:flex}}</style>\
             <div style='display:flex'><v><button data-metis-node-id=1 aria-label='Dislike this video'><i></i></button></v>\
             <v><button data-metis-node-id=2 aria-label=Share><i></i></button></v></div>"
        );
        let page = lay(&html, 70);
        let text = page.lines.join("\n");
        assert!(
            text.contains("[1]") && text.contains("Dislike") && text.contains("Share"),
            "{style}: {text}"
        );
    }
}

#[test]
fn a_link_laid_over_a_card_does_not_repeat_the_cards_headline() {
    let card = |before: &str, after: &str| {
        format!(
            "<style>body{{margin:0}}.card{{position:relative;display:flex}}.over{{position:absolute;inset:0}}.gone{{display:none}}</style>\
             <div class=card>{before}<a class=over href=/a aria-label='New embassy alarm'></a>{after}</div><p>Next story</p>"
        )
    };
    let words = "<div><h3>New embassy alarm</h3><p>Families fear change</p></div>";
    let first = lay(&card("", words), 60).lines.join("\n");
    assert_eq!(first.matches("New embassy alarm").count(), 1, "{first}");
    assert!(first.contains("[1]New embassy alarm"), "{first}");
    let last = lay(&card(words, ""), 60).lines.join("\n");
    assert_eq!(last.matches("New embassy alarm").count(), 1, "{last}");
    assert!(last.contains("[1]"), "{last}");
    // A name the card does not say is still needed, and words out of sight take no number along.
    let other = lay(&card("", "<p>Watch now</p>"), 60).lines.join("\n");
    assert!(other.contains("New embassy alarm"), "{other}");
    let hidden = lay(&card("", "<p class=gone>New embassy alarm</p>"), 60)
        .lines
        .join("\n");
    assert!(
        hidden.contains("[1]") && !hidden.contains("[1]Next"),
        "{hidden}"
    );
}

#[test]
fn grid_items_stand_where_justify_and_place_put_them() {
    let column = |container: &str, item: &str| {
        let page = lay(
            &format!(
                "<style>body{{margin:0}}div{{display:grid;grid-template-columns:400px;{container}}}p{{margin:0;{item}}}</style>\
                 <div><p>Word</p></div>"
            ),
            60,
        );
        let line = page
            .lines
            .iter()
            .find(|line| line.contains("Word"))
            .unwrap();
        line.find("Word").unwrap()
    };
    assert_eq!(column("", ""), 0);
    assert_eq!(column("justify-items:center", ""), 18);
    assert_eq!(column("justify-items:center", "justify-self:end"), 36);
    assert_eq!(column("place-items:center", ""), 18);
    assert_eq!(column("place-items:start end", ""), 36);
    assert_eq!(column("", "place-self:center"), 18);
    // What cannot be read changes nothing.
    assert_eq!(column("justify-items:sideways", "justify-self:12px"), 0);
}

#[test]
fn a_switch_drawn_by_its_label_can_be_pressed_there() {
    let page = |hidden: &str| {
        lay_as(
            &format!(
                "<style>input{{{hidden}}}</style>\
                 <nav><input id=menu type=checkbox data-metis-node-id=5><label for=menu>Show more</label>\
                 <label for=menu>Again</label></nav>\
                 <p><label><input type=radio name=look checked data-metis-node-id=6><span>Dark theme</span></label></p>\
                 <input id=lone type=checkbox data-metis-node-id=7>\
                 <input id=dot type=radio data-metis-node-id=8 style='display:none'><label for=dot></label>"
            ),
            60,
            None,
            true,
        )
    };
    for hidden in [
        "display:none",
        "visibility:hidden",
        "position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(1px,1px,1px,1px)",
        "position:absolute;opacity:0;width:20px;height:20px",
    ] {
        let page = page(hidden);
        let text = page.lines.join("\n");
        assert!(text.contains("[1][ ]Show more"), "{hidden}: {text}");
        assert!(text.contains("[2][x]Dark theme"), "{hidden}: {text}");
        assert_eq!(page.links[0].node_id, Some(5), "{hidden}");
        assert_eq!(page.links[1].node_id, Some(6), "{hidden}");
        // One number for one switch, however many labels it has.
        assert_eq!(
            page.links
                .iter()
                .filter(|link| link.node_id == Some(5))
                .count(),
            1,
            "{text}"
        );
        assert!(
            text.contains("Again") && !text.contains("]Again"),
            "{hidden}: {text}"
        );
    }
    // One in plain sight keeps its own place, once.
    let page = page("margin:0");
    let ids: Vec<_> = page.links.iter().map(|link| link.node_id).collect();
    assert_eq!(ids, [Some(5), Some(6), Some(7)]);
}

#[test]
fn words_of_items_that_share_a_grid_cell_do_not_cover_each_other() {
    let page = lay(
        "<style>body{margin:0}nav{display:grid;grid-template-columns:1fr}nav>*{grid-column:1;grid-row:1}.end{align-self:end;margin:4px 0 0}</style>\
         <nav><b>Site name</b><p class=end>News Opinion Sport</p><i>Show more</i></nav><p>Story</p>",
        40,
    );
    let text = page.lines.join("\n");
    let row = |words: &str| {
        page.lines
            .iter()
            .position(|line| line.contains(words))
            .unwrap_or_else(|| panic!("{words} is covered: {text}"))
    };
    assert!(row("Site name") < row("News Opinion Sport"), "{text}");
    assert!(row("News Opinion Sport") < row("Show more"), "{text}");
    assert!(row("Show more") < row("Story"), "{text}");
    // Items at two ends of one cell are both readable where they are.
    let apart = lay(
        "<style>body{margin:0}nav{display:grid;grid-template-columns:1fr}nav>*{grid-column:1;grid-row:1}</style>\
         <nav><b>Site name</b><i style='justify-self:end'>Menu</i></nav>",
        40,
    );
    assert!(apart.lines[0].starts_with("Site name") && apart.lines[0].ends_with("Menu"));
}

#[test]
fn a_box_to_tick_is_never_cut_in_two() {
    for style in ["width:20px", "width:10px;padding:0", "max-width:5px"] {
        let page = lay(
            &format!("<style>body{{margin:0}}input{{{style}}}</style><div style='display:flex'><input type=checkbox><span>Flex</span></div>\
                <div><input type=radio checked> Plain</div>"),
            40,
        );
        let text = page.lines.join("\n");
        assert!(
            text.contains("[ ]") && text.contains("[x]"),
            "{style}: {text}"
        );
        assert!(
            text.contains("Flex") && !text.contains("]Fl]"),
            "{style}: {text}"
        );
    }
}

#[test]
fn a_closed_disclosure_set_in_a_line_stays_in_it() {
    let page = |style: &str| {
        lay_as(
            &format!(
                "<style>body{{margin:0}}details{{{style}}}</style><div>13 hours ago | \
                 <details><summary data-metis-node-id=4>caches</summary><ul><li>Archive</ul></details> | 21 comments</div>"
            ),
            60,
            None,
            true,
        )
        .lines
    };
    assert_eq!(
        page("display:inline-block"),
        ["13 hours ago | [1]+ caches | 21 comments"]
    );
    // By itself it is a box of its own.
    assert_eq!(page("").len(), 3);
}

#[test]
fn elements_are_told_where_they_are() {
    let page = lay_as(
        "<style data-metis-scope=1>body{margin:0}.row{display:flex}.a{width:100px}</style>\
         <div class=row data-metis-node-id=2><div class=a data-metis-node-id=3>one</div>\
         <div data-metis-node-id=4>two <a href=/x data-metis-node-id=5>link</a> end</div></div>\
         <section data-metis-node-id=6><p style='margin:0' data-metis-node-id=7>alone</p></section>\
         <table data-metis-node-id=8><tr><td data-metis-node-id=9>cell</table>",
        40,
        None,
        true,
    );
    let at = |node| {
        let found = page.places.iter().find(|place| place.node == node);
        found.map(|p| (p.x, p.y, p.width, p.height))
    };
    assert_eq!(at(2), Some((0, 0, 40, 1)), "{:?}", page.places);
    assert_eq!(at(3), Some((0, 0, 10, 1)));
    // Its number `[1]` is part of the link.
    assert_eq!(at(5), Some((14, 0, 7, 1)));
    // A box that only wraps another is where the other is.
    assert_eq!(at(6), Some((0, 1, 40, 1)));
    assert_eq!(at(7), at(6));
    assert_eq!(at(9).map(|p| (p.1, p.2)), Some((2, 4)));
    // Without scripts nothing asks for them.
    let still = lay("<p data-metis-node-id=2>one</p>", 40);
    assert!(still.places.is_empty());
}

#[test]
fn rows_closed_up_move_the_elements_below_them() {
    let page = lay_as(
        "<div>top</div><div style='height:96px' data-metis-node-id=3></div>\
         <div data-metis-node-id=4>below</div>",
        40,
        None,
        true,
    );
    let row = page.lines.iter().position(|line| line == "below").unwrap();
    let place = page.places.iter().find(|place| place.node == 4).unwrap();
    assert_eq!(place.y as usize, row, "{:?}", page.lines);
}

#[test]
fn an_icon_is_named_by_the_hint_the_page_keeps_out_of_sight() {
    let icon = |attributes: &str| {
        lay(
            &format!(
                "<style>.h{{display:none}}</style><button data-metis-node-id=1 {attributes}><svg></svg></button>\
                 <span id=a class=h>Open  <b>commit</b></span><span id=b class=h>details</span>"
            ),
            60,
        )
        .lines
        .join("|")
    };
    assert!(icon("aria-labelledby='a b'").contains("[1] Open commit details"));
    // What the page points to comes before a name of its own, unless nothing is there.
    assert!(icon("aria-labelledby=b aria-label=More").contains("[1] details"));
    assert!(icon("aria-labelledby=gone aria-label=More").contains("[1] More"));
    assert!(icon("aria-labelledby=gone").contains("[1]"));
}

#[test]
fn a_row_free_to_shrink_does_not_shrink_under_its_words() {
    // The bar over a list of files: a long title and two icons, then what may not shrink.
    let html = "<style>body{margin:0}.bar,.l,.m,.r{display:flex;gap:8px}.l{flex-grow:1}.l,.m,.t{min-width:0}\
         .t{display:flex}.x{min-width:1ch;overflow:hidden}.r{flex-shrink:0}\
         button{width:28px;padding:0;display:inline-grid;place-content:center;flex-shrink:0}.h{display:none}</style>\
         <div class=bar><div class=l><span>GuillaumeGomez</span><div class=m><div class=t><span class=x>\
         Merge pull request from another/allow-override-rust-hidelines</span></div>\
         <button data-metis-node-id=1 aria-labelledby=a></button><span id=a class=h>Open commit details</span></div></div>\
         <div class=r><span>fa459cc</span><span>&nbsp;·&nbsp;</span><span>yesterday</span><span>3,430 Commits</span></div></div>";
    for width in (64..=120).step_by(4) {
        let text = lay(html, width).lines.join(
            "
",
        );
        for whole in [
            "GuillaumeGomez",
            "another/allow-",
            "override-",
            "hidelines",
            "Open",
            "commit",
            "details",
            "fa459cc",
            "yesterday",
            "Commits",
        ] {
            assert!(
                text.contains(whole),
                "{width}: {whole} in
{text}"
            );
        }
    }
}

#[test]
fn a_menu_pinned_to_the_side_stands_beside_the_page() {
    let menu = |style: &str| {
        format!("<div style='position:fixed;width:160px;{style}'>One<br>Two<br>Three<br>Four</div>")
    };
    let page = |body: &str| lay(&format!("<style>body{{margin:0}}</style>{body}"), 60).lines;
    let main = "<div style='margin-left:180px'><p>First line</p><p>Second line</p></div>";
    for style in [
        "height:100%",
        "height:100vh;left:0",
        "top:0;bottom:0",
        "top:0;height:calc(100vh - 60px)",
    ] {
        let rows = page(&format!("{}{main}", menu(style)));
        let row = rows.iter().find(|row| row.contains("First")).unwrap();
        assert!(
            row.starts_with("One") || row.starts_with("Two"),
            "{style}: {rows:?}"
        );
        assert!(
            rows.iter().any(|row| row.trim_end() == "Four"),
            "{style}: {rows:?}"
        );
    }
    // At the right edge, and after the text in the page's source.
    let long = "word ".repeat(120);
    let rows = page(&format!(
        "<header>Top</header><div style='margin-right:200px'>{long}</div>{}",
        menu("right:0;height:100%")
    ));
    assert!(
        rows[0].starts_with("Top") && !rows[0].contains("One"),
        "{rows:?}"
    );
    assert!(
        rows[1].starts_with("word") && rows[1].trim_end().ends_with("One"),
        "{rows:?}"
    );
    // Without a margin for it, or as wide as a page of its own, it has rows of its own.
    for body in [
        format!("{}<p>First line</p>", menu("height:100%")),
        format!("{}{main}", menu("height:100%;width:500px")),
    ] {
        let rows = page(&body);
        let first = rows.iter().position(|row| row.contains("First")).unwrap();
        let last = rows.iter().position(|row| row.contains("Four")).unwrap();
        assert!(last < first, "{rows:?}");
    }
}

#[test]
fn a_box_drawn_by_a_label_that_is_a_row_stays_with_its_words() {
    let page = lay_as(
        "<style>body{margin:0}.r{display:flex;flex-direction:column;width:200px}\
         i{position:absolute;width:20px;height:20px;border:1px solid}\
         input{opacity:0;position:absolute;width:20px;height:20px}label{display:inline-flex;padding-left:26px}</style>\
         <div class=r><input id=a type=radio name=n checked data-metis-node-id=5><i></i><label for=a><span>Small</span></label></div>\
         <div class=r><input id=b type=radio name=n data-metis-node-id=6><i></i><label for=b><span>Large</span></label></div>",
        60,
        None,
        true,
    );
    let text = page.lines.join("\n");
    assert!(
        text.contains("[1][x]Small") && text.contains("[2][ ]Large"),
        "{text}"
    );
    // The dot the page draws over the box takes no rows.
    assert_eq!(page.lines.len(), 2, "{text}");
    assert!(page.borders.is_empty(), "{:?}", page.borders);
}

#[test]
fn what_waits_outside_the_window_is_not_shown() {
    let shown = |css: &str| {
        lay_as(
            &format!("<div style='{css}'>Menu words</div><p>Page</p>"),
            60,
            None,
            true,
        )
        .lines
        .join("\n")
        .contains("Menu words")
    };
    for css in [
        "position:fixed;left:-625rem;top:0",
        "position:absolute;left:-999em",
        "position:fixed;left:-280px;width:280px;top:0",
        "position:fixed;right:-20rem;width:300px",
        "position:fixed;bottom:-64px;height:4rem",
    ] {
        assert!(!shown(css), "{css}");
    }
    for css in [
        "position:fixed;left:-20px;width:280px;top:0",
        "position:absolute;left:-280px;width:280px",
        "position:fixed;left:0;width:280px",
        "position:relative;left:-625rem",
        "position:fixed;left:-0px;width:0",
    ] {
        assert!(shown(css), "{css}");
    }
}

#[test]
fn see_through_colours_mix_with_what_lies_under_them() {
    let page = lay_as(
        "<style>body{margin:0}.s{background-color:#818b981a;width:100px;height:16px}\
         .d{background:#000;color:rgba(255,255,255,.5)}i{background:rgba(255,0,0,.5)}\
         .b{background:rgba(0,0,0,.6)}</style>\
         <div class=s></div><div class=d><div class=s></div>Dark <i>red</i></div>\
         <div class=b>57:35</div>",
        60,
        None,
        true,
    );
    let colors: Vec<_> = page.backgrounds.iter().map(|b| b.color.as_str()).collect();
    assert_eq!(
        colors,
        ["#f2f3f4", "#000", "#0d0e0f", "#666666"],
        "{colors:?}"
    );
    let run = |word: &str| {
        let run = page
            .runs
            .iter()
            .find(|run| page.lines[run.line][run.start..run.end].contains(word));
        run.unwrap().style.clone()
    };
    assert_eq!(run("Dark").color.as_deref(), Some("#808080"));
    assert_eq!(run("red").background.as_deref(), Some("#800000"));
    // The words of a box name its colour too, and it is painted once.
    assert_eq!(run("57:35").background.as_deref(), Some("#666666"));
    // The text over the red word mixes with the red.
    assert_eq!(run("red").color.as_deref(), Some("#c08080"));
}

#[test]
fn a_box_around_a_padded_button_has_room_for_its_first_word() {
    let page = lay_as(
        "<style>.o{display:flex;width:40px;flex:none}.g{display:flex;flex:1}\
         .b{display:block;flex:1;min-width:0;width:40px;padding:0 20px}</style>\
         <div style='display:flex'><div class=o><div class=g>\
         <a class=b href=/n aria-label=Next><svg width=24 height=24></svg></a></div></div><p>after</p></div>",
        60,
        None,
        true,
    );
    let text = page.lines.join("\n");
    assert!(text.contains("[1] Next"), "{text}");
    assert!(text.lines().any(|line| line.contains("after")), "{text}");
}

#[test]
fn what_a_text_area_holds_keeps_its_lines() {
    let page = lay_as(
        "<p>before</p><textarea>fn main() {\n    run();\n}</textarea><p>after   all</p>",
        60,
        None,
        true,
    );
    let text = page.lines.join("\n");
    assert!(text.contains("fn main() {\n    run();\n}"), "{text}");
    assert!(text.contains("after all"), "{text}");
}

#[test]
fn parts_a_drawing_only_refers_to_are_not_text() {
    let page = lay_as(
        "<a href=/in><svg><defs><mask id=m><text>Hidden</text></mask></defs>\
         <symbol><text>Unused</text></symbol><text>Drawn</text></svg><span>Sign in</span></a>\
         <mask>Outside</mask>",
        60,
        None,
        true,
    );
    let text = page.lines.join("\n");
    assert!(
        !text.contains("Hidden") && !text.contains("Unused"),
        "{text}"
    );
    assert!(
        text.contains("Drawn") && text.contains("Sign in") && text.contains("Outside"),
        "{text}"
    );
}

#[test]
fn an_icon_too_small_to_draw_leaves_the_words_beside_it_alone() {
    let html = |side: u32| {
        format!(
            "<style>.f{{display:flex;align-items:center;gap:4px}}</style>\
             <a class=f href=/l><div style='width:{side}px;height:{side}px'>\
             <img alt=Laptop src=/i.png width={side} height={side} style='width:{side}px;height:{side}px'></div>\
             <span>Laptop</span></a><p><img alt=Alone src=/j.png width=20 height=20></p>"
        )
    };
    let text = |side| {
        let page = lay_as(&html(side), 60, Some(Pictures::default()), true);
        (page.lines.join("\n"), page.images)
    };
    let (small, images) = text(20);
    assert!(
        small.contains("[1]Laptop") || small.contains("[1] Laptop"),
        "{small}"
    );
    assert!(!small.contains('▪') && small.contains("Alone"), "{small}");
    assert_eq!(images.len(), 2);
    // One large enough is drawn, with a box of its own.
    let (_, images) = text(32);
    assert!(images[0].width >= 3 && images[0].height >= 2, "{images:?}");
}

#[test]
fn a_positioned_link_in_a_column_stays_in_that_column() {
    let page = lay_as(
        "<style>.f{display:flex;flex-direction:column;position:relative;width:400px;height:64px}\
         .f a{position:absolute;right:8px;top:3px}</style>\
         <div style='display:flex'><div class=f><p>Search here</p><a href=/p>Powered by it</a></div>\
         <div><a href=/l>Log in</a></div></div>",
        90,
        None,
        true,
    );
    let text = page.lines.join("\n");
    let at = |word: &str| page.lines.iter().find_map(|line| line.find(word)).unwrap();
    assert!(at("Powered by it") + "Powered by it".len() <= 40, "{text}");
    assert!(at("Log in") >= 40, "{text}");
}

#[test]
fn a_row_with_too_little_room_beside_floats_goes_below_them() {
    let html = |left: u32| {
        format!(
            "<style>.l{{float:left;width:{left}px}}.r{{display:flex;justify-content:flex-end;overflow:hidden}}</style>\
             <div style='overflow:hidden'><div class=l>Left part</div>\
             <div class=r><a href=/1>Paid courses</a><a href=/2>Spaces for you</a><a href=/3>Sign in</a></div></div>"
        )
    };
    let rows = |left| {
        let page = lay_as(&html(left), 80, None, true);
        let row = |word: &str| {
            page.lines
                .iter()
                .position(|line| line.contains(word))
                .unwrap()
        };
        (row("Left"), row("Paid"), row("Spaces"), row("Sign in"))
    };
    let (left, paid, spaces, sign) = rows(680);
    assert!(
        paid > left && paid == spaces && spaces == sign,
        "{left} {paid} {spaces} {sign}"
    );
    // With room enough they share the row.
    let (left, paid, spaces, sign) = rows(200);
    assert!(paid == left && paid == spaces && spaces == sign);
}

#[test]
fn a_grid_makes_room_for_a_button_without_coming_apart() {
    let html = |columns: &str| {
        format!(
            "<style>.g{{display:grid;grid-template-columns:{columns};column-gap:10px}}</style>\
             <div class=g><a href=/>Logo</a><p>One Two Three</p><a href=/s><b>Log in now</b></a></div>"
        )
    };
    let rows = |columns: &str| {
        let page = lay_as(&html(columns), 80, None, true);
        let row = |word: &str| page.lines.iter().position(|line| line.contains(word));
        (
            row("Logo"),
            row("Three"),
            row("Log in now"),
            page.lines.join("\n"),
        )
    };
    let (logo, text, button, page) = rows("min-content 1fr min-content");
    assert!(logo.is_some() && logo == text && text == button, "{page}");
    // Tracks that cannot give way: wherever they go, the words stay whole.
    let (_, text, button, page) = rows("400px 380px 20px");
    assert!(button.is_some() && text.is_some(), "{page}");
}

#[test]
fn a_label_centred_beside_two_lines_stands_on_the_first() {
    let page = lay_as(
        "<div style='display:flex;align-items:center;width:200px'><b style='flex:none'>Released: </b>\
         <span>17 days ago</span></div><p>next</p>",
        60,
        None,
        true,
    );
    let text = page.lines.join("\n");
    assert!(
        text.contains("Released: 17") || text.contains("Released:17"),
        "{text}"
    );
    assert_eq!(
        page.lines
            .iter()
            .filter(|line| line.contains("next"))
            .count(),
        1
    );
}

#[test]
fn the_field_behind_a_drawn_control_is_not_drawn_again() {
    let hidden = "position:fixed;top:0;left:0;width:1px;height:1px;margin:-1px;\
                  overflow:hidden;clip-path:inset(50%)";
    let page = |rest: &str| {
        rows(
            &format!(
                "<style>body{{margin:0}}</style><p>Tag <button>latest</button></p>\
                 <input {rest} tabindex=-1 value=latest style='{hidden}'>"
            ),
            60,
        )
    };
    let shown = page("aria-hidden=true").join("\n");
    assert_eq!(shown.matches("latest").count(), 1, "{shown}");
    // One that is read out is all some readers have: it stays.
    let shown = page("").join("\n");
    assert_eq!(shown.matches("latest").count(), 2, "{shown}");
}

#[test]
fn a_row_too_long_for_the_line_it_was_given_wraps_too() {
    let page = rows(
        "<style>body{margin:0}.o{display:flex;justify-content:space-between}\
         .b{display:flex;flex-grow:1;justify-content:flex-end}.n{display:flex}\
         .n a,.s{white-space:nowrap;padding:0 12px;flex:none}</style>\
         <div class=o><a href=/>Site</a><div class=b><div class=s>Search here</div>\
         <nav class=n><a href=/1>Documents</a><a href=/2>Playground</a><a href=/3>Ecosystem</a>\
         <a href=/4>About</a><a href=/5>Support</a></nav><div class=s>Theme</div></div></div>",
        78,
    )
    .join("\n");
    for word in [
        "Site",
        "Search here",
        "Documents",
        "Playground",
        "About",
        "Support",
        "Theme",
    ] {
        assert!(page.contains(word), "{word} is lost:\n{page}");
    }
}

#[test]
fn a_mark_in_the_corner_of_a_picture_is_not_a_picture_of_its_own() {
    let page = |corner: &str| {
        lay(
            &format!(
                "<style>.p{{position:relative;width:240px;height:160px}}\
                 .i{{position:absolute;bottom:7px;left:5px;width:24px;height:24px}}\
                 .i img{{width:100%;height:100%}}</style>\
                 <div class=p><img src=/photo.jpg width=240 height=160>{corner}</div><p>Story"
            ),
            60,
        )
    };
    let icon = "<img src=/camera.svg alt=camera>";
    assert_eq!(
        page(&format!("<span class=i>{icon}</span>")).images.len(),
        1
    );
    // One that can be pressed, or says something, stays.
    assert_eq!(
        page(&format!("<span class=i><a href=/x>{icon}</a></span>"))
            .images
            .len(),
        2
    );
    assert!(page("<span class=i>LIVE</span>").text().contains("LIVE"));
}

#[test]
fn a_badge_over_a_picture_is_as_wide_as_its_words() {
    let widths = |inside: &str| {
        let page = lay_as(
            &format!(
                "<style>body{{margin:0}}.w{{width:400px;position:relative}}\
                 .h{{position:absolute;bottom:0;right:0}}.f{{display:flex}}\
                 .b{{background:#a00}}</style><div class=w>{inside}</div>"
            ),
            60,
            None,
            true,
        );
        let boxes = page.backgrounds.iter();
        boxes.map(|b| (b.column, b.width)).collect::<Vec<_>>()
    };
    let nested = "<div><div class='f b'><div>57:35</div></div></div>";
    let row = format!("<div class='h f'>{nested}</div>");
    assert_eq!(widths(&row), [(0, 5)]);
    let more = format!("<div class='h f'><x-e></x-e>{nested}<div hidden>1</div></div>");
    assert_eq!(widths(&more), [(0, 5)]);
    let linked = format!("<a href=/x style='display:block'><img src=/a.png><div>{more}</div></a>");
    assert_eq!(widths(&linked), [(0, 5)]);
    assert_eq!(widths("<p>words</p><div class='h b'>LIVE</div>"), [(36, 4)]);
    // One stretched between two edges, or of a stated width, keeps it.
    assert_eq!(
        widths("<div class='h b' style='left:0'>LIVE</div>"),
        [(0, 40)]
    );
    assert_eq!(
        widths("<div class='h b' style='width:100px'>LIVE</div>"),
        [(0, 10)]
    );
}

#[test]
fn a_panel_stands_where_a_script_put_it() {
    let page = |position: &str, style: &str, row: usize| {
        let html = format!(
            "<style>body{{margin:0}}.p{{position:{position};left:0;top:0}}</style>\
             <p>one<p>two<p>three<p>four<p>five<p>six<p>seven\
             <div class=p style='{style}'><div role=menu><a href=/x>Copy</a></div></div>"
        );
        let mut parsed =
            ParsedDocument::parse(html.as_bytes(), crate::limits::ResourceMode::Standard).unwrap();
        parsed.new_layout = true;
        parsed.live = true;
        parsed.row = row;
        let none = Default::default();
        let sources = crate::css_import::Sources {
            raw: &none,
            expanded: &none,
        };
        let page = render_parsed(&parsed, 60, sources, "https://metis.invalid/", &[]).unwrap();
        page.validate().unwrap();
        page
    };
    let at = |page: &Page| {
        assert!(page.text().contains("Copy"));
        page.layers.first().map(|layer| (layer.column, layer.line))
    };
    let moved = "transform: translate(200px, 48px)";
    assert_eq!(at(&page("fixed", moved, 0)), Some((20, 3)));
    assert_eq!(at(&page("fixed", moved, 4)), Some((20, 7)));
    assert_eq!(at(&page("absolute", moved, 4)), Some((20, 3)));
    assert_eq!(
        at(&page("absolute", "left:100px;top:32px", 0)),
        Some((10, 2))
    );
    assert_eq!(
        at(&page("fixed", "transform:translate3d(1500px,9000px,0)", 0)).map(|(x, _)| x < 60),
        Some(true)
    );
    // A column held at both ends belongs to the page.
    let column = page("fixed", "left:200px;top:48px;bottom:0", 0);
    assert!(column.layers.is_empty() && column.text().contains("Copy"));
    // Not one of these: a share of its own size, a turn, no place at all.
    for style in [
        "transform:translate(-50%,20px)",
        "transform:rotate(3deg)",
        "color:red",
    ] {
        assert_eq!(at(&page("absolute", style, 0)), None, "{style}");
    }
}

#[test]
fn an_empty_box_a_few_pixels_thick_is_a_line() {
    let page = lay(
        "<style>.h{height:1px;background:#ccc}.v{width:2px;background:#ccc;align-self:stretch}</style>\
         <p>Above<div class=h></div><p>Below\
         <div style='display:flex'><i class=v></i>One</div>\
         <div class=h>Words</div><div style='height:8px;background:#ccc'></div>",
        40,
    );
    let lines =
        |side: fn(&crate::engine::Border) -> bool| page.borders.iter().filter(|b| side(b)).count();
    assert_eq!(lines(|b| b.sides[0].cells() == 1 && b.width == 40), 1);
    assert_eq!(lines(|b| b.sides[3].cells() == 1 && b.width == 1), 1);
    assert_eq!(page.borders.len(), 2, "{:?}", page.borders);
    // Any other box without an inside is still refused.
    for sides in [[0, 1, 0, 1], [1, 0, 0, 1], [0, 1, 0, 0], [0, 0, 0, 2]] {
        let mut wrong = page.clone();
        let border = wrong.borders.iter_mut().find(|b| b.width == 1).unwrap();
        let line = border.sides[3].clone();
        for (side, width) in border.sides.iter_mut().zip(sides) {
            *side = line.clone();
            side.width = width;
        }
        assert!(wrong.validate().is_err(), "{sides:?}");
    }
    let row = |text: &str| page.lines.iter().position(|l| l.contains(text)).unwrap();
    assert_eq!(row("Below"), row("Above") + 2);
    assert!(page.text().contains("Words"));
}

#[test]
fn text_that_is_for_nobody_is_left_out() {
    let hidden = "position:fixed;width:1px;height:1px;overflow:hidden";
    let text = lay(
        &format!(
            "<span role=presentation style='{hidden}'>measured</span>\
             <div aria-hidden=true style='{hidden}'>silent</div>\
             <div style='{hidden}'>Spoken status</div>\
             <a href='#main' style='position:fixed;top:0'>Skip to content</a>\
             <div role=presentation>Drawn as usual</div><main id=main>Page</main>"
        ),
        60,
    )
    .text();
    assert!(
        !text.contains("measured") && !text.contains("silent"),
        "{text}"
    );
    assert!(!text.contains("Skip to"), "{text}");
    for kept in ["Spoken status", "Drawn as usual", "Page"] {
        assert!(text.contains(kept), "{text}");
    }
}

/// The files of the drawings on a page, as the decoder gets them, with their boxes.
fn drawings(html: &str) -> Vec<(String, usize, usize)> {
    let page = lay_with(html, 80, Some(Pictures::new()));
    page.validate().unwrap();
    page.images
        .iter()
        .map(|image| {
            let data = image.target.strip_prefix(crate::engine::DRAWING).unwrap();
            let file = data.replace("%23", "#").replace("%25", "%");
            (file, image.width, image.height)
        })
        .collect()
}
fn colors_of(file: &str) -> Vec<[u8; 4]> {
    let request = crate::media::ImageRequest::new(file.as_bytes(), 40, 40).unwrap();
    let frame = crate::media::decode(request).unwrap_or_else(|error| panic!("{error:#} {file}"));
    let mut seen: Vec<[u8; 4]> = Vec::new();
    for pixel in frame.rgba.as_chunks::<4>().0 {
        if pixel[3] == 255 && !seen.contains(pixel) {
            seen.push(*pixel);
        }
    }
    seen
}

#[test]
fn a_drawing_in_the_page_is_a_picture_with_the_colours_of_its_stylesheet() {
    let square = "<path d='M0 0h20v20H0z'/>";
    for (html, color) in [
        (format!("<svg width=100 height=100 viewBox='0 0 20 20' fill='#ff0000'>{square}</svg>"), [255, 0, 0, 255]),
        // The size comes from CSS and the proportions of the view box.
        (format!("<style>svg{{height:100px;fill:#00ff00}}</style><svg viewBox='0 0 20 20'>{square}</svg>"), [0, 255, 0, 255]),
        // `currentColor`, as an attribute and in a rule that wins over the attribute.
        (format!("<p style='color:#0000ff'><svg width=100 height=100 viewBox='0 0 20 20' fill=currentColor>{square}</svg>"), [0, 0, 255, 255]),
        (format!("<style>path{{fill:currentColor}}</style><p style='color:#0000ff'><svg width=100 height=100 viewBox='0 0 20 20' fill=red>{square}</svg>"), [0, 0, 255, 255]),
        // Parts kept elsewhere in the page.
        ("<svg hidden><symbol id=logo viewBox='0 0 20 20'><use href='#part'/></symbol><path id=part fill='#ff00ff' d='M0 0h20v20H0z'/></svg>\
          <svg width=100 height=100 viewBox='0 0 20 20'><use xlink:href='#logo'/></svg>".to_owned(), [255, 0, 255, 255]),
    ] {
        let found = drawings(&html);
        assert_eq!(found.len(), 1, "{html}");
        assert_eq!((found[0].1, found[0].2), (10, 5), "{html}");
        assert_eq!(colors_of(&found[0].0), [color], "{html}");
    }
}

#[test]
fn a_drawn_logo_takes_the_number_of_its_link_and_no_invented_name() {
    let html = "<a href='/home' aria-label='Acme home'><svg width=100 height=100 viewBox='0 0 2 2'><path d='M0 0h2v2H0z'/></svg></a><p>After</p>";
    let page = lay_with(html, 80, Some(Pictures::new()));
    assert_eq!(page.links.len(), 1);
    assert_eq!(
        (page.images[0].label.as_str(), page.images[0].column),
        ("Acme home", 3)
    );
    assert_eq!(
        page.text().matches("Acme home").count(),
        1,
        "{}",
        page.text()
    );
    // Where no pictures are shown its name stands alone, as it always did.
    let plain = lay_with(html, 80, None);
    assert!(plain.images.is_empty() && plain.text().contains("Acme home"));
}

#[test]
fn drawings_that_say_more_in_words_or_are_unfit_stay_as_they_were() {
    let svg = |size: &str, inside: &str| {
        format!("<p>Before <svg {size} viewBox='0 0 20 20'>{inside}</svg> after</p>")
    };
    let path = "<path d='M0 0h20v20H0z'/>";
    let big = "width=100 height=100";
    let long = format!("<path d='M0 0{}'/>", "h1".repeat(30_000));
    let many = "<g></g>".repeat(2_100);
    let deep = format!("{}{}", "<g>".repeat(40), "</g>".repeat(40));
    for html in [
        svg("width=24 height=24", path),
        svg("width='100%'", path),
        svg("", path),
        svg(big, "<text>Sales by year</text>"),
        svg(big, "<image href='/photo.png' width=9 height=9 />"),
        svg(big, "<foreignObject><p>in</p></foreignObject>"),
        svg(big, "<use href='/sprite.svg#logo'/>"),
        svg(big, "<use href='#missing'/>"),
        svg(big, &long),
        svg(big, &many),
        svg(big, &deep),
        format!(
            "<svg width=100 height=100 style='visibility:hidden' viewBox='0 0 2 2'>{path}</svg>"
        ),
    ] {
        assert!(
            drawings(&html).is_empty(),
            "{}",
            &html[..html.len().min(200)]
        );
    }
    // All drawings of a page together are bounded too, and so are parts that hold themselves.
    let half = format!("<path d='M0 0{}'/>", "h1".repeat(20_000));
    let page = svg(big, &half).repeat(20);
    assert!((1..20).contains(&drawings(&page).len()));
    let round = "<svg hidden><symbol id=a><use href='#b'/></symbol><symbol id=b><use href='#a'/></symbol></svg>";
    drawings(&format!("{round}{}", svg(big, "<use href='#a'/>")));
}

#[test]
fn a_drawing_cannot_smuggle_markup_or_addresses_into_its_file() {
    let html = "<svg width=100 height=100 viewBox='0 0 20 20' onload='go()'><script>go()</script><style>path{fill:url(http://evil.example/)}</style>\
        <path d='M0 0h20v20H0z' id='\"><image href=\"file:///etc/passwd\"/>' onclick='go()' fill='#123456'/></svg>";
    let found = drawings(html);
    let file = &found[0].0;
    for word in ["go()", "<image", "<script", "evil.example"] {
        assert!(!file.contains(word), "{word}: {file}");
    }
    assert_eq!(colors_of(file), [[0x12, 0x34, 0x56, 255]]);
}

#[test]
fn the_name_of_a_button_made_for_an_icon_stays_on_one_line() {
    let page = |inside: &str| {
        let html = format!("<style>body{{margin:0}}.b{{width:28px;display:block}}</style>{inside}");
        lay_as(&html, 60, None, true).lines
    };
    let icon =
        "<button class=b data-metis-node-id=1 aria-label='Open commit details'><svg width=16 height=16></svg></button>";
    assert!(
        page(icon)
            .iter()
            .any(|row| row.contains("Open commit details")),
        "{:?}",
        page(icon)
    );
    // A longer one, and words in a narrow box that is no control, still break.
    let long = icon.replace(
        "Open commit details",
        "Open the details of this commit in a panel",
    );
    assert!(
        page(&long)
            .iter()
            .filter(|row| !row.trim().is_empty())
            .count()
            > 2
    );
    let words = "<div class=b>Some words here</div>";
    assert!(
        page(words)
            .iter()
            .filter(|row| !row.trim().is_empty())
            .count()
            > 1
    );
    // A column wide enough for its words wraps them as before.
    let column = "<a href=/x style='display:block;width:120px'>Open commit details</a>";
    assert!(
        page(column)
            .iter()
            .filter(|row| !row.trim().is_empty())
            .count()
            > 1
    );
}

#[test]
fn a_frame_around_an_icon_takes_no_rows() {
    let row = |size: usize| {
        lay(
            &format!(
                "<style>body{{margin:0}}</style><table><tr><td><a href=/>\
                 <img src=/i.png width={size} height={size} style='border:1px solid white;display:block'></a>\
                 <td><b>Company</b></table>"
            ),
            40,
        )
    };
    let small = row(18);
    assert!(small.borders.is_empty());
    let line = small
        .lines
        .iter()
        .find(|line| line.contains("Company"))
        .unwrap();
    assert!(line.contains("[1]"), "{:?}", small.lines);
    assert_eq!(row(100).borders.len(), 1);
}

#[test]
fn colours_in_the_attributes_of_old_markup_are_used() {
    let page = lay(
        "<style>.r{background:#00ff00}body{margin:0}</style>\
         <body bgcolor=white><table width=100% bgcolor='#f6f6ef'><tr><td bgcolor=cc1010><font color=yellow>Bar</font></table>\
         <table class=r bgcolor=red><tr><td>Rule wins</table>\
         <table bgcolor='url(x)'><tr><td>Not a colour</table>",
        40,
    );
    let seen: Vec<_> = page.backgrounds.iter().map(|b| b.color.as_str()).collect();
    for color in ["#f6f6ef", "#cc1010", "#00ff00"] {
        assert!(seen.contains(&color), "{color}: {seen:?}");
    }
    assert!(
        !seen
            .iter()
            .any(|color| color.contains("red") || color.contains("url")),
        "{seen:?}"
    );
    let styles = format!("{:?}", page.runs);
    assert!(styles.contains("yellow"), "{styles}");
}

#[test]
fn a_spacer_picture_leaves_no_mark() {
    let page = |inside: &str| {
        let known = [("/dot.gif".to_owned(), (1, 1))].into_iter().collect();
        let html = format!("<style>body{{margin:0}}</style><p>Before {inside} after</p>");
        let page = lay_with(&html, 60, Some(known));
        let line = page.lines.join(" ");
        line.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    for spacer in [
        "<img src=/a.gif width=1 height=5>",
        "<img src=/a.gif width=12 height=14 alt=''>",
        "<img src=/a.gif width=300 height=1>",
        "<img src=/dot.gif>",
    ] {
        assert_eq!(page(spacer), "Before after", "{spacer}");
    }
    // One with a name says it, and one that is all a link shows keeps its mark and number.
    assert!(page("<img src=/a.gif width=12 height=12 alt=Star>").contains("Star"));
    assert!(page("<a href=/x><img src=/a.gif width=12 height=12></a>").contains("[1]"));
}

#[test]
fn a_background_picture_fitted_to_an_empty_box_is_drawn() {
    let pictures = |html: &str| {
        let page = lay_with(html, 80, Some(Pictures::new()));
        let images = page.images.iter();
        images
            .map(|i| (i.target.clone(), i.width, i.height))
            .collect::<Vec<_>>()
    };
    let size = "width:160px;height:96px";
    let expected = |target: &str| vec![(target.to_owned(), 16, 5)];
    let a = format!("<a href=/v style='display:block;{size};background-image:url(/Movie.JPG);background-size:cover'></a>");
    // The number of the link stands beside it in the same box.
    assert_eq!(pictures(&a), [("/Movie.JPG".to_owned(), 13, 4)]);
    let b = format!(
        "<div style='{size};background:#eee url(\"b.png\") center / contain no-repeat'></div>"
    );
    assert_eq!(pictures(&b), expected("b.png"));
    // An address in a sheet is relative to its file, so only a whole one is used.
    let sheet = |address: &str| {
        format!("<style>.p{{{size};background-size:cover;--p:url({address});background-image:var(--p)}}</style><div class=p></div>")
    };
    assert_eq!(
        pictures(&sheet("https://cdn.example/A.png")),
        expected("https://cdn.example/A.png")
    );
    assert!(pictures(&sheet("a.png")).is_empty());
    let style = format!("{size};background-image:url(/a.png)");
    for none in [
        // A pattern, words over it, no size, laid over something else, and taken back.
        format!("<div style='{style}'></div>"),
        format!("<div style='{style};background-size:20px'></div>"),
        format!("<div style='{style};background-size:cover'>Words</div>"),
        "<div style='background:url(/a.png) 0 0/cover'></div>".to_owned(),
        format!("<div style='{style};background-size:cover;position:absolute'></div>"),
        format!("<div style='{style};background:red'></div>"),
        format!("<div style='{style};background-size:cover;visibility:hidden'></div>"),
        format!("<div style='{size};background-size:cover;background-image:linear-gradient(red,blue)'></div>"),
        format!("<div style='{size};background-size:cover;background-image:url('></div>"),
    ] {
        assert!(pictures(&none).is_empty(), "{none}");
    }
    let page = lay_with(&a, 80, Some(Pictures::new()));
    assert_eq!(page.links.len(), 1);
    assert_eq!(page.images[0].column, 3);
}

#[test]
fn the_preview_beside_a_title_is_drawn_without_a_number() {
    let html = "<style>body{margin:0}.p{display:block;width:128px;aspect-ratio:16/9;background-size:cover}</style>\
        <div style='display:flex'><a class=p href=/v aria-hidden=true tabindex=-1 style='background-image:url(/v.jpg)'></a>\
        <a href=/v>The title</a></div>";
    let page = lay_with(html, 60, Some(Pictures::new()));
    assert_eq!((page.links.len(), page.images.len()), (1, 1));
    assert_eq!((page.images[0].column, page.images[0].width), (0, 13));
    assert!(page.lines[0].contains("[1]The title"), "{:?}", page.lines);
    // Where nothing is drawn it takes no room.
    assert!(rows(html, 60)[0].starts_with("[1]The title"));
}

#[test]
fn a_wall_of_pictures_behind_the_page_is_not_put_above_it() {
    let page = |inside: &str| {
        rows(
            &format!(
                "<style>body{{margin:0}}.f{{position:fixed;top:0;left:0;width:300px}}</style>\
                 <div class=f>{inside}</div><h1>Title</h1><p>Words</p>"
            ),
            60,
        )
    };
    let at = |rows: &[String], word: &str| rows.iter().position(|row| row.contains(word));
    let logos = "<div><img src=/a.png alt=Acme></div>".repeat(4);
    // Captions that are not shown yet are no words.
    let later = "<p style='position:absolute;opacity:0;pointer-events:none'>Later</p>";
    let wall = page(&format!("{logos}{later}"));
    assert!(at(&wall, "Title") < at(&wall, "Acme"), "{wall:?}");
    // A bar has words or something to press.
    let bar = page(&format!("{logos}<b>Shop</b>"));
    assert!(at(&bar, "Shop") < at(&bar, "Title"), "{bar:?}");
    let links = page(&format!("<a href=/>{logos}</a>"));
    assert!(at(&links, "Acme") < at(&links, "Title"), "{links:?}");
}

#[test]
fn the_text_of_a_tall_button_is_in_its_middle() {
    for button in [
        "<button style='height:64px;border:0;background:#06f'>Press</button>",
        "<a href=/x style='display:inline-flex;align-items:center;height:64px;background:#06f'>Press</a>",
        "<a href=/x style='display:flex;align-items:center;height:64px;background:#06f'><span>Press</span></a>",
    ] {
        let page = lay(&format!(
            "<div style='display:flex;height:64px'><p>Top</p>{button}</div><p>Below</p>"
        ), 80);
        let row = |text: &str| page.lines.iter().position(|line| line.contains(text)).unwrap();
        assert_eq!((row("Top"), row("Press")), (0, 1), "{button}\n{}", page.text());
        assert!(row("Below") >= 3, "{button}\n{}", page.text());
    }
    // One line has no middle in two rows, so such a button is one row; a drawn frame stays.
    let page = lay(
        "<div><button style='height:40px;border:0'>Press</button></div><p>Below</p>",
        80,
    );
    assert_eq!(page.lines.len(), 2, "{}", page.text());
}

#[test]
fn a_form_with_one_field_is_opened_by_the_number_of_that_field() {
    let page = lay(
        "<form action=/find><input type=hidden name=a value=1><input name=q placeholder=Find><button>Go</button></form><p>After</p>",
        80,
    );
    assert!(page.text().contains("[1][Find]"), "{}", page.text());
    assert!(!page.text().contains("open form"), "{}", page.text());
    let at = |text: &str| page.lines.iter().position(|line| line.contains(text));
    assert_eq!(page.links[0].form, Some(0));
    assert_eq!(Some(page.links[0].line), at("[1]"));
    // With more to fill in, or a field that is not on the page, the form keeps its own words.
    for fields in [
        "<input name=user><input name=pass type=password>",
        "<input name=q><select name=in><option>All</select>",
        "<input name=q style='display:none'><b>Search</b>",
        "<textarea name=text></textarea>",
    ] {
        let page = lay(&format!("<form action=/find>{fields}</form>"), 80);
        assert_eq!(
            page.text().matches("[1: open form]").count(),
            1,
            "{fields}\n{}",
            page.text()
        );
        assert_eq!(page.links[0].form, Some(0), "{fields}");
    }
}

#[test]
fn a_negative_margin_takes_back_the_padding_of_the_same_box() {
    let bar = |style: &str| {
        rows(
            &format!(
                "<ul style='display:flex;margin:0;padding:0'><li style='{style}'>Resources</li>\
                 <li>Pricing</li></ul>"
            ),
            40,
        )
    };
    let level = |lines: &[String]| {
        let row = |word: &str| lines.iter().position(|line| line.contains(word)).unwrap();
        row("Resources") == row("Pricing")
    };
    assert!(level(&bar("margin-block:-20px;padding-block:20px")));
    assert!(level(&bar("margin:calc(-1 * 20px) 0;padding:20px 0")));
    // Far more than there is to take back.
    assert!(level(&bar("margin-top:-999999px;padding-top:20px")));
    // A later margin that is not negative takes nothing back.
    assert!(!level(&bar(
        "margin-top:-20px;margin-top:0;padding-top:20px"
    )));
}

#[test]
fn a_positioned_link_without_top_or_bottom_stays_level_with_its_row() {
    let bar = |place: &str| {
        let lines = rows(
            &format!(
                "<nav style='position:relative;display:flex;align-items:center'>\
                 <div style='width:100%'>Jobs</div>\
                 <div style='position:absolute;{place}'><a href=/a style='display:flex;\
                 align-items:center;height:40px'>Apply</a></div></nav>"
            ),
            60,
        );
        let row = |word: &str| lines.iter().position(|line| line.contains(word)).unwrap();
        row("Jobs") == row("Apply")
    };
    assert!(bar("right:20px"));
    // Its own two links are not squeezed onto two rows by the column beside it.
    let pair = rows(
        "<nav style='display:flex;align-items:center'><div style='width:100%'>Jobs</div>\
         <div style='position:absolute;right:0;display:flex'><a href=/l>Log in</a>\
         <a href=/a>Apply</a></div></nav>",
        60,
    );
    assert!(
        pair[0].contains("Jobs") && pair[0].contains("Apply"),
        "{pair:?}"
    );
    // One placed by its top may be anywhere: it keeps a line to itself.
    assert!(!bar("right:0;top:0"));
}
