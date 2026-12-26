use super::*;
#[test]
fn long_tokens_break_after_separators_and_keep_their_link_marker_on_the_row() {
    let narrow = "<div style=\"width:120px\"><a href=\"/x\">Azure/azure-sdk-for-go</a></div>";
    let text = render(narrow.as_bytes(), 80).unwrap().text();
    let rows: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert!(
        rows[0].starts_with("[1]") && rows[0].contains("Azure/"),
        "{text}"
    );
    assert!(
        text.contains("sdk-for-go") && !text.contains("sdk-fo\n"),
        "{text}"
    );
    // Nothing but a plain word: still moves whole to the next row rather than being cut.
    let plain = "<div style=\"width:100px\">go to <b>Documentation</b></div>";
    let text = render(plain.as_bytes(), 80).unwrap().text();
    assert!(text.contains("Documentation"), "{text}");
    // A URL wider than the page breaks after a slash, not inside a path segment.
    let url = "<p>https://example.test/some/very/long/path/segment/that/goes/on/and/on/forever/and/ever/index.html</p>";
    let text = render(url.as_bytes(), 40).unwrap().text();
    for row in text.lines() {
        assert!(row.chars().count() <= 40, "{row}");
    }
    assert!(text.lines().next().unwrap().ends_with('/'), "{text}");
    assert_eq!(break_pieces("a/b--c.d"), ["a/", "b--", "c.", "d"]);
    assert_eq!(break_pieces("trailing/"), ["trailing/"]);
    assert!(!has_break_point("plain") && !has_break_point("end/") && has_break_point("a-b"));
}

#[test]
fn replaced_elements_do_not_pad_their_box_out_to_the_css_height() {
    let tall = "<style>img{display:block;height:150px;width:100%}</style><p>before</p>\
        <img src=\"/a.png\" alt=\"thumb\"><img src=\"/b.png\" alt=\"other\"><p>after</p>";
    let page = render(tall.as_bytes(), 80).unwrap();
    let rows = page.text().lines().count();
    assert!(rows <= 10, "{rows} rows:\n{}", page.text());
    // The room a text block asks for below its text is one empty row.
    let boxed = "<style>div{height:96px}</style><p>before</p><div>text</div><p>after</p>";
    let rows = render(boxed.as_bytes(), 80).unwrap().text().lines().count();
    assert_eq!(rows, 4);
}
#[test]
fn player_wrappers_collapse_only_the_unused_height_of_visible_video() {
    for source in ["", "src='/movie.webm'"] {
        for columns in [40, 80, 120] {
            let html = format!(
                r#"<main style="width:640px;height:360px;background:navy">
                <div><div><video {source}></video></div></div>
                <p>Playback controls</p></main>
                <h2>Transcript</h2><a href="/captions">Captions</a>"#
            );
            let page = render(html.as_bytes(), columns).unwrap();
            assert!(page.lines[0].contains("[video]"), "{:?}", page.lines);
            assert_eq!(page.lines[1].trim(), "Playback controls");
            assert_eq!(page.backgrounds[0].height, 2);
            assert_eq!(page.headings, [2]);
            assert_eq!(page.links[0].line, 3);
            assert_eq!(page.videos.len(), usize::from(!source.is_empty()));
            page.validate().unwrap();
        }
    }
    for other in [
        "<video hidden></video>",
        "<video style='visibility:hidden'></video>",
        "",
    ] {
        let html = format!(
            "<video></video><div style='height:360px;background:navy'>{other}Article</div><p>After</p>"
        );
        let page = render(html.as_bytes(), 80).unwrap();
        // Its text and one row of the room below it.
        assert_eq!(page.backgrounds[0].height, 2, "{other}");
    }
}

#[test]
fn an_empty_icon_anchor_repeating_the_previous_link_gets_no_marker_of_its_own() {
    let html = "<figure><a href=\"/file\" title=\"Play video\"><span></span></a>\
        <a href=\"/file\"></a><figcaption>caption text</figcaption></figure>";
    let page = render(html.as_bytes(), 80).unwrap();
    assert_eq!(page.links.len(), 1, "{:?}", page.text());
    assert!(!page.text().contains("[2]"), "{}", page.text());
    // Text that repeats the destination is painted without a second number.
    let page = render(b"<a href=\"/a\">go</a> <a href=\"/a\">again</a>", 80).unwrap();
    assert_eq!(page.text().trim(), "[1]go again");
    // A different destination, a name, or a described image keeps its own marker.
    for other in [
        "<a href=\"/a\">go</a><a href=\"/b\"></a>",
        "<a href=\"/a\">go</a><a href=\"/a\" title=\"Enlarge\"></a>",
        "<a href=\"#\">go</a><a href=\"#\">again</a>",
        "<a href=\"/a\">go</a><a href=\"/a\"><img src=\"/i.png\" alt=\"pic\"></a>",
    ] {
        let page = render(other.as_bytes(), 80).unwrap();
        assert_eq!(page.links.len(), 2, "{other}: {:?}", page.text());
    }
    // Far away on the page the empty link is not a duplicate of the earlier one.
    let far = format!(
        "<a href=\"/a\">go</a>{}<a href=\"/a\"></a>",
        "<p>filler line</p>".repeat(8)
    );
    assert_eq!(render(far.as_bytes(), 80).unwrap().links.len(), 2);
}
#[test]
fn a_search_result_is_numbered_once_and_its_logo_is_not_named_from_the_address() {
    let html = "<div><h2><a href=\"/l/?u=1\">Rust Language</a></h2>\
        <div><span><a href=\"/l/?u=1\"><img src=i alt=\"\"></a></span> \
        <a href=\"/l/?u=1\">rust-lang.org</a></div>\
        <a href=\"/l/?u=1\">A language for everyone.</a></div>\
        <div><span><a href=\"/l/?u=2\"><img src=i alt=\"\"></a></span>\
        <a href=\"/l/?u=2\">Second</a></div>";
    let page = render(html.as_bytes(), 80).unwrap();
    assert_eq!(page.links.len(), 2, "{}", page.text());
    assert!(page.text().contains("[1]Rust Language"), "{}", page.text());
    assert!(page.text().contains("[2]Second"), "{}", page.text());
    assert!(page.text().contains("rust-lang.org"));
    assert!(!page.text().contains(" l "), "{}", page.text());
}
#[test]
fn an_action_and_a_plain_link_to_the_same_url_are_both_reachable() {
    for attribute in ["onclick='return false'", "data-metis-click", "download"] {
        let action = format!("<a href='/file' {attribute}><img alt='' src='i'></a>");
        let plain = "<a href='/file'>Open file</a>";
        for pair in [format!("{action}{plain}"), format!("{plain}{action}")] {
            let page = render(format!("<div>{pair}</div>").as_bytes(), 80).unwrap();
            assert_eq!(page.links.len(), 2, "{pair}: {}", page.text());
        }
    }
}
#[test]
fn heading_rows_follow_visible_content_columns_and_collapsed_spacing() {
    let page = render(
        br#"<h1>Guide</h1>
    <h2 hidden>Secret</h2><h2 aria-hidden="true">Decoration</h2><h3> </h3>
    <div style="height:14ch"></div>
    <table><tr><td>Left<br>Left</td><td><h2>Table section</h2></td></tr>
    <tr><td><span role=heading>Next</span></td><td><h3>Same row</h3></td></tr></table>
    <div role=heading><div style="padding-top:2ch">Final</div></div>"#,
        90,
    )
    .unwrap();
    let labels = page
        .headings
        .iter()
        .map(|&row| page.lines[row].trim())
        .collect::<Vec<_>>();
    assert_eq!(labels.len(), 4, "{labels:?} {:?}", page.lines);
    for (label, expected) in labels
        .iter()
        .zip(["Guide", "Table section", "Next", "Final"])
    {
        assert!(label.contains(expected), "{label}");
    }
    for invalid in [vec![usize::MAX], vec![0, 0], vec![page.headings[1], 0]] {
        let mut broken = page.clone();
        broken.headings = invalid;
        assert!(broken.validate().is_err());
    }
}

#[test]
fn a_list_of_links_to_one_address_keeps_every_number() {
    let items = (0..6)
        .map(|n| format!("<li><a href='/donate'>Sponsor {n}</a></li>"))
        .collect::<String>();
    let page = render(format!("<ul>{items}</ul>").as_bytes(), 80).unwrap();
    assert_eq!(page.links.len(), 6, "{}", page.text());
}
#[test]
fn closed_selects_show_only_their_current_choice() {
    let show = |html: &str| render(html.as_bytes(), 80).unwrap().text();
    let html = "<select><option>All regions</option><option>Austria</option></select>";
    assert_eq!(show(html).trim(), "[All regions ▾]");
    let html = "<select><option>A</option><option selected>B</option></select>";
    assert_eq!(show(html).trim(), "[B ▾]");
    let html = "<select multiple><option selected>A</option><option>B</option>\
        <option selected>C</option></select>";
    assert_eq!(show(html).trim(), "[A, C ▾]");
    assert_eq!(show("<select></select>").trim(), "[ ▾]");
}
#[test]
fn module_scripts_and_explicit_anonymous_scripts_request_an_origin_grant() {
    let page = render(
        br#"<script type=module src="m"></script>
        <script src="classic"></script><script crossorigin src="anon"></script>
        <script crossorigin=use-credentials src="private"></script>
        <link rel=modulepreload href="hint">"#,
        80,
    )
    .unwrap();
    let flags: Vec<_> = page
        .resources
        .iter()
        .map(|r| (r.target.as_str(), r.cors, r.use_credentials))
        .collect();
    assert_eq!(
        flags,
        [
            ("m", true, false),
            ("classic", false, false),
            ("anon", true, false),
            ("private", true, true),
            ("hint", true, false)
        ]
    );
}
#[test]
fn module_preload_hints_never_crowd_out_stylesheets_and_scripts() {
    let mut html = String::new();
    for n in 0..40 {
        html.push_str(&format!("<link rel=modulepreload href=\"/m{n}.js\">"));
    }
    for n in 0..3 {
        html.push_str(&format!("<link rel=stylesheet href=\"/s{n}.css\">"));
    }
    html.push_str("<script src=\"/app.js\"></script><p>x</p>");
    let page = render_resources(html.as_bytes(), 80, &Default::default()).unwrap();
    let targets: Vec<&str> = page.resources.iter().map(|r| r.target.as_str()).collect();
    for needed in ["/s0.css", "/s1.css", "/s2.css", "/app.js"] {
        assert!(
            targets.contains(&needed),
            "{needed} missing from {targets:?}"
        );
    }
    assert!(targets.len() <= 32, "{}", targets.len());
    assert!(
        targets.iter().any(|t| t.starts_with("/m")),
        "hints should fill spare slots"
    );
}

#[test]
fn visibility_preserves_cells_and_allows_visible_descendants() {
    let page=render("<div>A<span style='visibility:hidden'>界é👨‍👩‍👧‍👦<b>secret</b><em style='visibility:visible'>shown</em></span>Z</div>".as_bytes(),80).unwrap();
    assert_eq!(page.lines, vec![format!("A{}shownZ", " ".repeat(11))]);
    assert!(!page.text().contains("secret"));
    let hidden=render(b"<div style='visibility:hidden;display:none'><b style='visibility:visible'>no escape</b></div><p>after</p>",80).unwrap();
    assert_eq!(hidden.text(), "after");
    let hidden_pre = render(
        "<pre style='visibility:hidden'>界\té\n🦀</pre><p>after</p>".as_bytes(),
        80,
    )
    .unwrap();
    assert_eq!(hidden_pre.lines, vec!["     ", "  ", "after"]);
}
#[test]
fn terminal_numbered_icon_label_can_use_more_cells_than_the_css_icon() {
    let html = r#"
      <header style="display:flex">
        <div>UCTalent</div>
        <div>
          <button style="display:inline-flex;box-sizing:border-box;width:40px;height:40px;padding:12px"
                  data-metis-node-id="1" aria-label="Menu tài khoản"><svg><path d="M0 0"/></svg></button>
        </div>
      </header>
    "#;
    let page = render(html.as_bytes(), 80).unwrap();
    assert_eq!(page.links.len(), 1);
    assert!(
        page.lines[page.links[0].line].contains("[1] Menu tài khoản"),
        "{}",
        page.text()
    );
}

#[test]
fn labelled_icon_actions_render_a_fallback_when_children_paint_no_text() {
    let html = br#"
        <a href="/settings" aria-label="Open settings"><svg><path d="M0 0"/></svg></a>
        <button data-metis-node-id="1" title="Toggle menu"><span style="display:none">Hidden</span></button>
        <a href="/help" aria-label="Alternative help label">Help</a>
        <a href="/invisible" style="visibility:hidden" aria-label="Secret"></a>
    "#;
    let page = render(html, 100).unwrap();
    let text = page.text();
    assert!(text.contains("[1] Open settings"), "{text}");
    assert!(text.contains("[2] Toggle menu"), "{text}");
    assert!(text.contains("Help"), "{text}");
    assert!(
        !text.contains("Alternative help label") && !text.contains("Secret"),
        "{text}"
    );
    assert_eq!(page.links.len(), 3);
}

#[test]
fn invisible_boxes_keep_geometry_without_links_media_or_paint() {
    let page=render(b"<div style='visibility:hidden;border:solid red;background:blue;padding:1ch'><a href='/secret'>secret</a><img src='/secret.png' alt='hidden'><video src='/secret.webm'>hidden</video><button data-metis-node-id='1'>hidden</button><div style='visibility:visible;color:lime;border:solid green'>visible</div></div><a href='/public'>public</a>",80).unwrap();
    assert_eq!(page.links.len(), 1);
    assert_eq!(page.links[0].target, "/public");
    assert!(page.images.is_empty() && page.videos.is_empty());
    assert_eq!(page.borders.len(), 1);
    assert!(
        page.text().contains("visible")
            && !page.text().contains("secret")
            && !page.text().contains("hidden")
    );
    assert!(page
        .runs
        .iter()
        .all(|run| run.style.color.as_deref() != Some("red")));
    page.validate().unwrap();
}
#[test]
fn visibility_cascade_invalid_values_inheritance_and_variables() {
    let page=render(b"<style>.hidden {visibility:hidden} .child{visibility:visible} .hidden{visibility:invalid}</style><div class='hidden' style='--mode:visible'>secret<span class='child'>shown</span><i style='visibility:initial'>initial</i><b style='visibility:unset'>secret</b><em style='visibility:var(--mode)'>variable</em></div>",80).unwrap();
    assert!(page.text().contains("showninitial") && page.text().contains("variable"));
    assert!(!page.text().contains("secret"));
}
#[test]
fn border_boxes_reserve_cells_outside_padding_and_exclude_margins() {
    let page=render("<div style='border:1ch solid currentColor;color:lime;background:red;margin:1ch;padding:1ch;width:12ch'><div style='background:blue'>日本語</div></div>".as_bytes(),40).unwrap();
    assert_eq!(page.borders.len(), 1, "borders are not inherited");
    let border = &page.borders[0];
    assert_eq!(
        (border.line, border.column, border.width, border.height),
        (1, 1, 16, 5)
    );
    assert!(border
        .sides
        .iter()
        .all(|side| side.cells() == 1 && side.color.as_deref() == Some("lime")));
    assert_eq!(page.lines[3], "   日本語");
    assert_eq!(
        (
            page.backgrounds[0].line,
            page.backgrounds[0].column,
            page.backgrounds[0].width,
            page.backgrounds[0].height
        ),
        (1, 1, 16, 5)
    );
    let clipped = render(
        b"<div style='margin:120ch;padding:120ch;border:120ch double red'>x</div>",
        10,
    )
    .unwrap();
    // Borders and at least one content cell take priority; the remaining
    // three cells accommodate the clamped left margin inside this viewport.
    assert_eq!(
        (clipped.borders[0].column, clipped.borders[0].width),
        (3, 7)
    );
    assert_eq!(clipped.borders[0].column + clipped.borders[0].width, 10);
    assert!(clipped.lines.iter().any(|line| line.contains('x')));
    assert!(clipped.borders[0]
        .sides
        .iter()
        .all(|side| side.cells() <= 3));
}
#[test]
fn border_boxes_remap_through_columns_and_untrusted_paints_are_bounded() {
    let mut page=render(b"<main style='display:grid;grid-template-columns:1fr 1fr;gap:2ch'><div style='border:solid red'>left</div><div style='border:double blue'>right</div></main>",42).unwrap();
    assert_eq!(page.borders.len(), 2);
    assert_eq!(
        (
            page.borders[0].line,
            page.borders[0].column,
            page.borders[0].width
        ),
        (0, 0, 20)
    );
    assert_eq!(
        (
            page.borders[1].line,
            page.borders[1].column,
            page.borders[1].width
        ),
        (0, 22, 20)
    );
    let valid = page.borders[1].clone();
    page.borders[1].sides[0].width = usize::MAX;
    assert!(page.validate().is_err());
    page.borders[1] = valid.clone();
    page.borders[1].column = usize::MAX;
    assert!(page.validate().is_err());
    page.borders[1] = valid.clone();
    page.borders[1].height = usize::MAX;
    assert!(page.validate().is_err());
    page.borders[1] = valid.clone();
    page.borders[1].sides[0].color = Some("red\x1b]52;unsafe".into());
    assert!(page.validate().is_err());
    page.borders[1] = valid.clone();
    page.borders[1].width = MAX_OUTPUT;
    assert!(
        page.validate().is_err(),
        "paint work must be bounded, not only coordinates"
    );
    page.borders[1] = valid;
    page.validate().unwrap();
    let table=render(b"<table><tr><td style='border:solid red'>a</td><td style='border:solid blue'>b</td></tr></table>",40).unwrap();
    assert_eq!(table.borders.len(), 2);
    assert!(table.borders[1].column > table.borders[0].column + table.borders[0].width);
    assert_eq!(table.borders[0].line, table.borders[1].line);
    let denied = render_with_policy(
        b"<div style='border:solid red'>visible</div>",
        40,
        &Default::default(),
        "https://fixture.invalid/",
        &["style-src 'none'".into()],
    )
    .unwrap();
    assert!(denied.borders.is_empty());
}
#[test]
fn video_sources_remap_through_columns_and_validate() {
    let html=b"<main style='display:grid;grid-template-columns:1fr 1fr'><div><video src='/first.webm' title='WebM'><source src='/ignored.mp4'></video></div><table><tr><td><video title='MP4'><source src='/second.mp4'><source src='/third.webm'></video></td></tr></table></main><video src='/hidden.webm' hidden></video><video src='/trailing.mp4' title='   '></video>";
    for width in [12, 80] {
        let mut page = render(html, width).unwrap();
        page.validate().unwrap();
        assert_eq!(page.videos.len(), 4);
        assert_eq!(page.videos[0].target, "/first.webm");
        assert_eq!(page.videos[1].target, "/second.mp4");
        for video in &page.videos[..3] {
            assert!(
                page.lines[video.line].contains(&video.label),
                "{}",
                page.text()
            );
        }
        page.videos[0].line = usize::MAX;
        assert!(page.validate().is_err());
    }
}
#[test]
fn video_source_candidates_skip_incompatible_type_hints() {
    let page = render(
        b"<video><source src='/manifest' type='application/dash+xml'><source src='/audio' type='audio/ogg'><source src='/movie' type='Video/WebM; codecs=vp8'><source src='/ogg' type='application/ogg'><source src='/unknown'></video>",
        80,
    )
    .unwrap();
    assert_eq!(
        page.videos
            .iter()
            .map(|video| video.target.as_str())
            .collect::<Vec<_>>(),
        ["/movie", "/ogg", "/unknown"]
    );
}
#[test]
fn block_backgrounds_cover_padding_and_layer_children_inside_margins() {
    let page=render("<div style='background:red;margin:1ch;padding:1ch 2ch;width:12ch'><div style='background:blue'>日本語</div></div>".as_bytes(),40).unwrap();
    page.validate().unwrap();
    assert_eq!(page.backgrounds.len(), 2);
    let outer = &page.backgrounds[0];
    let inner = &page.backgrounds[1];
    assert_eq!(
        (outer.line, outer.column, outer.width, outer.height),
        // The empty row above is the box's own, not the margin outside it.
        (0, 1, 16, 3)
    );
    assert_eq!(
        (inner.line, inner.column, inner.width, inner.height),
        (1, 3, 12, 1)
    );
    assert_eq!(outer.color, "#ff0000");
    assert_eq!(inner.color, "#0000ff");
    assert!(
        page.lines[outer.line].is_empty(),
        "padding paints even without text"
    );
    assert!(page.lines[inner.line].contains("日本語"));
}
#[test]
fn block_auto_margins_align_the_outer_box_without_clipping_text() {
    let html = b"<section style='max-width:14ch;margin:0 auto;background:red;padding:0 2ch'>Centered</section>
        <section style='width:50%;margin-left:auto;background:blue'>Right</section>
        <section style='width:70ch;margin:0 auto;background:green'>Full width</section>";
    for viewport in [20, 40] {
        let page = render(html, viewport).unwrap();
        page.validate().unwrap();
        let positions: Vec<_> = page
            .backgrounds
            .iter()
            .map(|b| (b.column, b.width))
            .collect();
        assert_eq!(
            positions,
            [
                ((viewport - 18) / 2, 18),
                (viewport / 2, viewport / 2),
                (0, viewport)
            ]
        );
        assert!(page.text().contains("Centered") && page.text().contains("Right"));
    }
}
#[test]
fn block_box_sizing_resolves_percentages_before_padding_and_borders() {
    let html = b"<style>
        section { width:50%; height:6ch; padding:1ch 2ch; border:1ch solid red }
        .border { box-sizing:border-box; box-sizing:invalid }
        </style>
        <section class=border>Border box</section>
        <section>Content box</section>
        <section class=border style='width:1ch;min-width:12ch'>Minimum</section>
        <section class=border style='max-width:12ch'>Maximum</section>
        <section class=border style='width:1ch'>A</section>";
    for viewport in [40, 80] {
        let page = render(html, viewport).unwrap();
        page.validate().unwrap();
        let sizes: Vec<_> = page.borders.iter().map(|b| (b.width, b.height)).collect();
        assert_eq!(
            sizes,
            [
                // One empty row is left of the six asked for.
                (viewport / 2, 5),
                (viewport / 2 + 6, 5),
                (12, 6),
                (12, 6),
                (7, 5)
            ]
        );
        assert!(page.text().contains("A"));
    }
}
#[test]
fn column_backgrounds_remap_and_hostile_rectangles_fail_validation() {
    let mut page=render(b"<main style='display:grid;grid-template-columns:10ch 1fr;gap:2ch;background:#fff'><div style='background:red'>Left</div><div style='background:blue'>Right</div></main>",40).unwrap();
    page.validate().unwrap();
    assert_eq!(page.backgrounds.len(), 3);
    assert_eq!(page.backgrounds[2].column, 12);
    assert_eq!(page.backgrounds[2].width, 28);
    let valid = page.backgrounds[2].clone();
    page.backgrounds[2].height = usize::MAX;
    assert!(page.validate().is_err());
    page.backgrounds[2] = valid.clone();
    page.backgrounds[2].column = usize::MAX;
    assert!(page.validate().is_err());
    page.backgrounds[2] = valid.clone();
    page.backgrounds[2].color = "red\x1b]52;c;unsafe".into();
    assert!(page.validate().is_err());
    page.backgrounds[2] = valid;
    page.validate().unwrap();
}
#[test]
fn media_rules_and_link_media_reflow_at_viewport_width() {
    let html=b"<style>/* heading */ .wide{display:none} @supports (bad:value){p{display:none}} @media screen and (min-width:640px){@media (max-width:1200px){.wide{display:block;color:/*tone*/red}}} @media print{p{display:none}}</style><style media='print'>p{display:none}</style><link rel=stylesheet href='/wide.css' media='(min-width:640px)'><p class=wide>Wide only</p><p class=always>Always visible</p>";
    let resources = std::collections::BTreeMap::from([(
        "/wide.css".into(),
        ".always{font-weight:bold}".into(),
    )]);
    let wide = render_resources(html, 100, &resources).unwrap();
    let narrow = render_resources(html, 60, &resources).unwrap();
    assert!(wide.text().contains("Wide only"));
    assert!(wide
        .runs
        .iter()
        .any(|r| r.style.color.as_deref() == Some("red")));
    assert!(wide.runs.iter().any(|r| r.style.bold));
    assert!(!narrow.text().contains("Wide only"));
    assert!(!narrow.runs.iter().any(|r| r.style.bold));
    assert!(narrow.text().contains("Always visible"));
    assert_eq!(
        narrow.resources.len(),
        1,
        "retain stylesheet reference so future resize can use cached bytes"
    );
    wide.validate().unwrap();
    narrow.validate().unwrap();
}
#[test]
fn images_remap_through_columns_and_trailing_images_remain_valid() {
    let html = b"<div style='display:grid;grid-template-columns:1fr 1fr'><div><p>Above</p><img src='/left.png' alt='Left image'></div><table><tr><td><img src='/right.png' alt='Right image'></td></tr></table></div><img src='/hidden.png' hidden><img src='/trailing.png'>";
    for width in [12, 60] {
        let page = render(html, width).unwrap();
        page.validate().unwrap();
        assert_eq!(page.images.len(), 3);
        for image in &page.images[..2] {
            assert!(
                page.lines[image.line].contains(&image.label),
                "{}",
                page.text()
            );
        }
        assert_eq!(page.images[2].target, "/trailing.png");
    }
}
#[test]
fn root_background_paints_the_canvas_even_when_the_body_sets_none() {
    // YouTube's dark theme: html[dark]{background-color:#0f0f0f!important}
    let page = render(
        b"<style>html[dark]{background-color:#0f0f0f!important}body{color:#fff}</style><html dark><body>Visible</body></html>",
        40,
    )
    .unwrap();
    assert_eq!(page.canvas.background.as_deref(), Some("#0f0f0f"));
    assert_eq!(page.canvas.color.as_deref(), Some("#fff"));
    let body_only = render(b"<style>body{background:#123456}</style><p>x</p>", 40).unwrap();
    assert_eq!(body_only.canvas.background.as_deref(), Some("#123456"));
    let both = render(
        b"<style>html{background:#111}body{background:#222}</style><p>x</p>",
        40,
    )
    .unwrap();
    assert_eq!(both.canvas.background.as_deref(), Some("#111"));
}
#[test]
fn responsive_columns_keep_unicode_links_and_canvas_colors() {
    let html = "<style>body{background:#fff;color:rgb(32,33,36)}.layout{display:grid;grid-template-columns:12ch 1fr;gap:1ch 2ch}</style><main class=layout><aside><h2>目录</h2><a href='/next'>日本語</a></aside><article style='color:rebeccapurple'>Tiếng Việt 😀</article><div>Row two</div><div>Second column</div></main>";
    let wide = render(html.as_bytes(), 60).unwrap();
    assert_eq!(wide.canvas.background.as_deref(), Some("#fff"));
    assert!(
        wide.lines
            .iter()
            .any(|line| line.contains("目录") && line.contains("Tiếng Việt")),
        "{}",
        wide.text()
    );
    assert!(wide
        .lines
        .iter()
        .any(|line| line.contains("Row two") && line.contains("Second column")));
    assert!(wide.lines[wide.links[0].line].contains("日本語"));
    assert!(wide
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("rebeccapurple")));
    wide.validate().unwrap();
    let narrow = render(html.as_bytes(), 12).unwrap();
    assert!(narrow
        .lines
        .iter()
        .all(|line| UnicodeWidthStr::width(line.as_str()) <= 12));
    assert!(narrow.text().contains("目录"));
    narrow.validate().unwrap();
}
#[test]
fn fixed_header_before_content_stays_first_in_every_container_kind() {
    for parent in [
        "<div>",
        "<x-app>",
        "<x-app style='display:block'>",
        "<div style='display:flex'>",
        "<div style='display:grid'>",
    ] {
        let html = format!(
            "<style>x-mast{{position:fixed;top:0;width:100%}}</style>{parent}<x-mast>HEADER</x-mast><x-page><p>CONTENT</p></x-page></body>"
        );
        let page = render(html.as_bytes(), 40).unwrap();
        let text = page.text();
        assert!(
            text.find("HEADER").unwrap() < text.find("CONTENT").unwrap(),
            "{parent}: {text:?}"
        );
    }
}
#[test]
fn list_style_none_drops_markers_and_pixel_gutters_round_to_rows() {
    let html =
        "<style>ul.nav{list-style:none;padding:0}ul.nav li a{display:block;padding:16.5px 0}\
        ol.kept{list-style:disc}ul.type{list-style-type:none}</style>\
        <ul class=nav><li><a href='/a'>First</a></li><li><a href='/b'>Second</a></li></ul>\
        <ul><li>Plain item</li></ul><ul class=type><li>Typed</li></ul>";
    let text = render(html.as_bytes(), 60).unwrap().text();
    let line = |needle: &str| {
        text.lines()
            .find(|l| l.contains(needle))
            .unwrap()
            .to_owned()
    };
    assert!(!line("First").contains('\u{2022}'), "{text}");
    assert!(!line("Typed").contains('\u{2022}'), "{text}");
    assert!(line("Plain item").contains('\u{2022}'), "{text}");
    // 16.5px of padding is one row above and below, not two, and the two meet as one.
    let first = text.lines().position(|l| l.contains("First")).unwrap();
    let second = text.lines().position(|l| l.contains("Second")).unwrap();
    assert_eq!(second - first, 2, "{text}");
}
#[test]
fn large_sheets_index_rules_and_visually_hidden_text_stays_readable() {
    // A 300 KB sheet used to be dropped whole; rules past the first
    // two thousand were ignored. The dropdown rule below sits after both.
    let mut css = String::new();
    for i in 0..6000 {
        css.push_str(&format!(
            ".pad{i}{{color:#123456}}.pad{i} a:hover{{color:red}}\n"
        ));
    }
    css.push_str(
        ".menu .drop{visibility:hidden}.menu:not(.open) > .drop{display:none}\
        .sm\\:x{display:none}.vh{position:absolute;width:1px;height:1px;overflow:hidden}",
    );
    let html = format!(
        "<style>{css}</style><div class=menu><button>Products</button>\
         <div class=drop><a href='/d'>HIDDEN DROPDOWN</a></div></div>\
         <p class='sm:x'>ESCAPED HIDDEN</p><span class=vh>Navigation Menu</span>"
    );
    assert!(html.len() > 200_000);
    let text = render(html.as_bytes(), 60).unwrap().text();
    assert!(text.contains("Products"), "{text}");
    assert!(!text.contains("HIDDEN DROPDOWN"), "{text}");
    assert!(!text.contains("ESCAPED HIDDEN"), "{text}");
    assert!(
        text.lines().any(|l| l.contains("Navigation Menu")),
        "visually hidden text must not wrap per character: {text}"
    );
}
#[test]
fn a_hidden_clause_after_a_link_label_is_for_the_voice_alone() {
    let html = "<style>.vh{position:absolute;width:1px;height:1px;overflow:hidden}</style>\
        <a href=/a><div>Help</div><div><div class=vh>; Opens a new tab</div></div></a>\
        <a href=/b><div>Docs</div><div><div class=vh>Opens a new tab</div></div></a>\
        <p><span class=vh>, and more</span></p>";
    let text = render(html.as_bytes(), 60).unwrap().text();
    assert_eq!(text.matches("Opens a new tab").count(), 1, "{text}");
    // Outside a link or button it may be the only words there are.
    assert!(text.contains("and more"), "{text}");
}

#[test]
fn layer_and_supports_blocks_apply_and_unlayered_rules_win() {
    let html = "<style>\
        @layer reset, base;\
        @layer base{.tip{display:none}.t{color:red}p{margin:0}}\
        @layer base{#hl.t{color:blue}}\
        .t{color:green}\
        @supports (display:grid){.grid{display:none}}\
        @supports not (display:grid){.fallback{display:none}}\
        @supports not ((-webkit-mask-image:none) or (mask-image:none)){.nomask{display:none}}\
        </style>\
        <p class=tip>TIP</p><p class=grid>GRID</p><p class=fallback>FALLBACK</p>\
        <p class=nomask>NOMASK</p><p id=hl class=t>COLORED</p>";
    let page = render(html.as_bytes(), 60).unwrap();
    let text = page.text();
    assert!(!text.contains("TIP"), "{text}");
    assert!(!text.contains("GRID"), "{text}");
    assert!(
        text.contains("FALLBACK") && text.contains("NOMASK"),
        "{text}"
    );
    // The unlayered `.t{color:green}` beats the layered `#hl.t{color:blue}`.
    let styled = crate::css::Sheet::new(60);
    let mut sheet = styled;
    sheet.add("@layer base{#a{color:blue}}.t{color:green}");
    let doc = scraper::Html::parse_fragment("<p id=a class=t>x</p>");
    let el = doc
        .select(&scraper::Selector::parse("p").unwrap())
        .next()
        .unwrap();
    let style = sheet.style(el, &crate::css::Style::default());
    assert_eq!(style.color.as_deref(), Some("green"));
}
#[test]
fn closed_dropdowns_and_popovers_take_no_rows_and_ratio_boxes_stay() {
    let html = "<style>.dd{position:absolute;visibility:hidden;opacity:0;height:0;overflow:hidden}\
        .clip{height:0;overflow:hidden}.ratio{height:0;overflow:hidden;padding-bottom:56%}\
        .tip{display:none}.tip[popover].open{display:block}</style>\
        <p>TOP</p><div class=dd><ul><li><a href='/m'>MENU ITEM</a></li></ul></div>\
        <div class=clip>CLIPPED</div><div class=ratio><a href='/v'>RATIO CHILD</a></div>\
        <span popover>POPOVER</span><dialog>CLOSED DIALOG</dialog><dialog open>OPEN DIALOG</dialog><p>BOTTOM</p>";
    let text = render(html.as_bytes(), 60).unwrap().text();
    for gone in ["MENU ITEM", "CLIPPED", "POPOVER", "CLOSED DIALOG"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    for kept in ["RATIO CHILD", "OPEN DIALOG"] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    let top = text.lines().position(|l| l.contains("TOP")).unwrap();
    let ratio = text
        .lines()
        .position(|l| l.contains("RATIO CHILD"))
        .unwrap();
    assert!(
        ratio - top <= 3,
        "no blank rows for the closed dropdown: {text}"
    );
}
#[test]
fn layout_tables_give_long_titles_the_spare_width_and_accept_empty_spacer_spans() {
    let html = "<table border=0><tr><td align=right>1.</td><td><a href='/v'>vote</a></td>\
        <td><a href='/x'>A very long story title that runs well past the old forty cell column cap by a lot of words</a></td></tr>\
        <tr><td colspan=2></td><td>155 points by someone</td></tr></table>";
    let text = render(html.as_bytes(), 110).unwrap().text();
    let line = text.lines().find(|l| l.contains("A very long")).unwrap();
    assert!(
        line.contains("well past the old forty"),
        "title must not wrap at 40 cells: {text}"
    );
    assert!(!line.contains(" | "), "border=0 is a layout table: {text}");
    let points = text.lines().find(|l| l.contains("155 points")).unwrap();
    // The empty `colspan=2` spacer keeps the points under the title column.
    assert_eq!(points.find("155"), line.find("[2]"), "{text}");
}
#[test]
fn flex_length_shorthand_grows_alt_text_stays_whole_and_hidden_duplicates_go() {
    let html = "<style>.row{display:flex;flex-wrap:wrap;column-gap:16px}.title{flex:300px;min-width:0}\
        .av{width:24px;height:24px;flex-shrink:0}\
        .vh:not(:focus):not(:active){position:absolute;width:1px;height:1px;overflow:hidden}</style>\
        <div class=row><div class=title><div style='display:flex'>\
        <img class=av alt='rust-lang' src='https://a.example/x.png' width=24 height=24>\
        <span>Public</span></div></div>\
        <div><a href='/f'>Fork <span class=vh>(16.7k)</span></a>\
        <a href='/s'><span class=vh>Sign in</span></a></div></div>";
    let text = render(html.as_bytes(), 100).unwrap().text();
    assert!(
        text.contains("rust-lang"),
        "alt text must not wrap per letter: {text}"
    );
    assert!(
        !text.contains("(16.7k)"),
        "duplicate spoken text is dropped: {text}"
    );
    assert!(
        text.contains("Sign in"),
        "a lone visually hidden label stays: {text}"
    );
    assert_eq!(crate::css::flex_grow_for_test("300px"), Some(1.0));
}
#[test]
fn text_only_a_screen_reader_needs_is_not_shown() {
    let html = "<style>.sr{position:absolute;width:1px;height:1px;overflow:hidden}</style>\
        <a class=sr href='#main'>Skip to content</a>\
        <nav aria-labelledby=n><span id=n class=sr>Main Navigation</span><a href='/d'>Docs</a></nav>\
        <h2 class=sr>Footer links</h2>\
        <button><span class=sr>Menu</span></button><a href='/h'><span class=sr>Home</span></a>";
    let text = render(html.as_bytes(), 80).unwrap().text();
    for gone in ["Skip to content", "Main Navigation", "Footer links"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    // The only name of a control stays.
    assert!(text.contains("Home"), "{text}");
}
#[test]
fn an_icons_title_names_its_control_and_is_not_text_otherwise() {
    let html = "<p><svg><title>Decoration</title><desc>Comment Icon</desc></svg>42 replies</p>\
        <a href='/c'><svg><title>Comments</title><desc>Bubble</desc></svg></a>\
        <a href='/d'><svg><title>Ignored</title></svg>7</a>";
    let text = render(html.as_bytes(), 80).unwrap().text();
    for gone in ["Decoration", "Comment Icon", "Bubble", "Ignored"] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    assert!(text.contains("[1] Comments"), "{text}");
    assert!(text.contains("[2]7"), "{text}");
}
#[test]
fn flex_buttons_keep_their_marker_on_the_label_line() {
    let html = "<style>.b{display:inline-flex;padding:4px 12px}.c{display:flex}</style>\
        <a class=b href='/a'><span class=c><span>Notifications</span></span></a> \
        <a class=b href='/s'><span class=c>Sponsor</span></a>";
    let text = render(html.as_bytes(), 80).unwrap().text();
    assert!(text.contains("[1]Notifications"), "{text}");
    assert!(text.contains("[2]Sponsor"), "{text}");
    assert_eq!(
        text.lines().filter(|l| !l.trim().is_empty()).count(),
        1,
        "{text}"
    );
}
#[test]
fn floated_siblings_form_a_row_and_empty_boxes_and_markers_stay_compact() {
    let html = "<style>.f{float:left;width:33%}.slot{padding:48px 0;margin:2em 0}\
        .w{width:24px}.vote{float:left;width:30px}</style>\
        <ul><li class=f><a href='/a'>Alpha</a></li><li class=f><a href='/b'>Beta</a></li>\
        <li class=f><a href='/c'>Gamma</a></li></ul>\
        <p>Before</p><div class=slot></div><div class=slot><div class=slot></div></div><p>After</p>\
        <a href='/m'><div>Block label</div></a>\
        <div class=w>Lobsters wide word</div>\
        <div class=vote><a href='/v'>63</a></div>";
    let text = render(html.as_bytes(), 90).unwrap().text();
    let row = text.lines().find(|l| l.contains("Alpha")).unwrap();
    assert!(
        row.contains("Beta") && row.contains("Gamma"),
        "floats share a row: {text}"
    );
    let before = text.lines().position(|l| l.contains("Before")).unwrap();
    let after = text.lines().position(|l| l.contains("After")).unwrap();
    assert!(after - before <= 4, "empty slots must stay compact: {text}");
    assert!(
        text.contains("[4]Block label"),
        "marker joins its block label: {text}"
    );
    assert!(
        text.contains("Lobsters"),
        "a narrow width must not chop words: {text}"
    );
    assert!(
        text.contains("[5]63"),
        "marker and score stay together: {text}"
    );
}
#[test]
fn text_with_no_contrast_against_its_backdrop_loses_its_colour() {
    let html = b"<style>body{background:#fff}.hero{color:#f6f7f9}.dark{background:#111;color:#f6f7f9}</style><p class=hero>Over a photo</p><p class=dark>On dark</p><p style='background:#78766f;color:#404ed3'>Muddy</p><p style='color:#555'>Normal</p>";
    let page = render(html, 40).unwrap();
    let colour_of = |needle: &str| {
        page.runs
            .iter()
            .find(|r| page.lines[r.line][r.start..r.end].contains(needle))
            .map(|r| r.style.color.clone())
    };
    assert_eq!(colour_of("Over a photo"), Some(None));
    assert_eq!(colour_of("On dark"), Some(Some("#f6f7f9".to_string())));
    assert_eq!(colour_of("Normal"), Some(Some("#555".to_string())));
    assert_eq!(colour_of("Muddy"), Some(None));
}

#[test]
fn small_images_without_alt_text_take_one_cell_not_a_bordered_placeholder() {
    let html = b"<p><img src=logo.svg width=18 height=18> Brand</p><p><img src=photo.jpg> Photo</p><p><img src=x.png width=18 alt='Avatar of Sam'> Sam</p>";
    let page = render(html, 40).unwrap();
    let text = page.text();
    assert!(text.contains("\u{25aa} Brand"), "{text}");
    assert!(text.contains("[image] Photo"), "{text}");
    assert!(text.contains("Avatar"), "{text}");
    assert_eq!(page.images.len(), 3);
}

#[test]
fn icon_font_ligature_text_is_not_printed() {
    let html = b"<style>.mi{font-family:'Material Icons'}.fa{font-family:\"Font Awesome 6 Free\",sans-serif}.ok{font-family:Arial,'Material Icons'}</style><a href=/x>Docs <span class=mi>arrow_drop_down</span></a><i class=fa>home</i><p class=ok>Plain text</p>";
    let page = render(html, 40).unwrap();
    let text = page.text();
    assert!(
        !text.contains("arrow_drop_down") && !text.contains("home"),
        "{text}"
    );
    assert!(
        text.contains("Docs") && text.contains("Plain text"),
        "{text}"
    );
}

#[test]
fn explicit_grid_lines_pin_items_and_leave_leading_columns_empty() {
    let html = b"<style>.g{display:grid;grid-template-columns:repeat(12,minmax(0,1fr))}.t{grid-column-start:2;grid-column-end:-2}.s{grid-column:1 / span 6}.e{grid-column:7/13}</style><div class=g><h1 class=t>Wide title that spans the middle ten columns</h1><p class=t>Second centred item</p></div><div class=g><p class=s>Left half</p><p class=e>Right half</p></div>";
    let page = render(html, 120).unwrap();
    let text = page.text();
    let title = text.lines().find(|l| l.contains("Wide title")).unwrap();
    assert!(
        title.starts_with(' ') && title.contains("Wide title that spans the middle ten columns"),
        "{text}"
    );
    let halves = text.lines().find(|l| l.contains("Left half")).unwrap();
    assert!(
        halves.contains("Right half") && halves.find("Right").unwrap() > 50,
        "{text}"
    );
}

#[test]
fn aria_hidden_copies_of_the_previous_sibling_are_not_printed_twice() {
    let html = b"<h1>Financial infrastructure to grow your revenue.</h1><h1 aria-hidden=true>Financial infrastructure to grow  your revenue.</h1><p aria-hidden=true>Different but hidden text</p><span aria-hidden=true>x</span>";
    let text = render(html, 80).unwrap().text();
    assert_eq!(
        text.matches("Financial infrastructure").count(),
        1,
        "{text}"
    );
    assert!(text.contains("Different but hidden text"), "{text}");
}

#[test]
fn an_image_link_repeating_a_neighbouring_text_link_does_not_print_the_title_twice() {
    let html = "<div><a href=/story><img src=t.jpg alt='A very long story title here'></a></div><h3><a href=/story>A very long story title here</a></h3><a href=/o><img src=o.jpg alt='Unrelated photo caption text'></a>".as_bytes();
    let text = render(html, 80).unwrap().text();
    assert_eq!(
        text.matches("A very long story title here").count(),
        1,
        "{text}"
    );
    assert!(text.contains("Unrelated photo caption text"), "{text}");
}

#[test]
fn named_grid_areas_place_sidebar_beside_content_and_footer_below() {
    let html = b"<style>.g{display:grid;grid-template:min-content 1fr min-content / 10ch minmax(0,1fr);grid-template-areas:'top top' 'side main' 'foot foot'}.a{grid-area:top}.b{grid-area:side}.c{grid-area:main}.d{grid-area:foot}</style><div class=g><footer class=d>FOOTER</footer><main class=c>MAIN CONTENT</main><nav class=b>SIDEBAR</nav><header class=a>TOPBAR</header></div>";
    let text = render(html, 80).unwrap().text();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert!(lines[0].contains("TOPBAR"), "{text}");
    assert!(
        lines[1].contains("SIDEBAR") && lines[1].contains("MAIN CONTENT"),
        "{text}"
    );
    assert!(lines[1].find("SIDEBAR") < lines[1].find("MAIN"), "{text}");
    assert!(lines[2].contains("FOOTER"), "{text}");
}

#[test]
fn long_alt_text_is_shortened_and_carousel_clones_are_not_repeated() {
    let long = "word ".repeat(40);
    let html = format!("<img src=a.jpg alt='{long}'><div><img src=l.png alt='NVIDIA Logo'> <img src=m.png alt='Barclays Logo'></div><div aria-hidden=true><img src=l.png alt='NVIDIA Logo'> <img src=m.png alt='Barclays Logo'></div><ul><li>Real</li><li class='slick-cloned'>Clone only</li></ul>");
    let text = render(html.as_bytes(), 120).unwrap().text();
    assert!(text.contains('…') && !text.contains(&long), "{text}");
    assert_eq!(text.matches("NVIDIA Logo").count(), 1, "{text}");
    assert!(
        text.contains("Real") && !text.contains("Clone only"),
        "{text}"
    );
}

#[test]
fn empty_aria_hidden_card_links_and_stretched_links_do_not_strand_markers() {
    let html = b"<style>.s{position:absolute;inset:0}</style><div><a aria-hidden=true tabindex=-1 href=/card></a><h2>Card title</h2></div><div><a class=s href=/stretched></a><p>Stretched card</p></div>";
    let page = render(html, 60).unwrap();
    let text = page.text();
    assert!(
        !text.contains("[1]") || text.contains("[1]Stretched") || text.contains("[1]Card"),
        "{text}"
    );
    assert!(
        !page.lines.iter().any(|l| l
            .trim()
            .chars()
            .all(|c| c == '[' || c == ']' || c.is_ascii_digit())
            && !l.trim().is_empty()),
        "{text}"
    );
}

#[test]
fn text_inside_a_zero_width_parent_overflows_instead_of_breaking_into_letters() {
    let html = b"<div style='width:0px'><div><p>Generated more than seventy billion dollars</p></div></div>";
    let text = render(html, 60).unwrap().text();
    assert!(text.contains("Generated"), "{text}");
    assert!(
        text.lines().filter(|l| l.trim().len() == 1).count() == 0,
        "{text}"
    );
}

#[test]
fn off_canvas_drawers_and_far_offscreen_boxes_are_not_printed() {
    let html = b"<style>.d{position:fixed;right:0;transform:translateX(100%)}.d.on{transform:translateX(0)}.s{position:absolute;left:-9999px}.k{position:absolute;transform:translate(0,-100%)}</style><p>Page</p><aside class=d>Drawer menu</aside><aside class='d on'>Open drawer</aside><a class=s href=#x>Skip link</a><div class=k>Parked</div>";
    let text = render(html, 60).unwrap().text();
    assert!(
        text.contains("Page") && text.contains("Open drawer"),
        "{text}"
    );
    assert!(
        !text.contains("Drawer menu") && !text.contains("Skip link") && !text.contains("Parked"),
        "{text}"
    );
}

#[test]
fn a_link_whose_first_block_is_empty_keeps_its_marker_with_the_label() {
    let html = b"<ul><li><a href=/x><div><img src=a.png alt=''></div><div><b>Stream now</b><p>Comedy</p></div></a></li></ul>";
    let text = render(html, 60).unwrap().text();
    let line = text.lines().find(|l| l.contains("Stream now")).unwrap();
    assert!(line.contains("[1]"), "{text}");
}

#[test]
fn a_grid_link_with_an_empty_first_track_keeps_its_marker_on_the_label_row() {
    let html = b"<ul><li style='display:flex'><a href=/x style='display:grid;background:#000;color:#fff'><div><img src=a.png alt=''></div><div><b>Stream now</b><p>Comedy</p></div></a></li></ul>";
    let page = render(html, 60).unwrap();
    let text = page.text();
    let row = page
        .lines
        .iter()
        .position(|l| l.contains("Stream now"))
        .unwrap();
    assert!(page.lines[row].contains("[1]"), "{text}");
    assert!(!text.contains('•'), "a flex li has no bullet: {text}");
    assert!(page.links.iter().all(|l| l.line == row), "{text}");
}

#[test]
fn an_aria_hidden_thumbnail_link_beside_its_title_link_is_not_printed_twice() {
    let html = b"<div><a href=/v aria-hidden=true tabindex=-1><img src=a.jpg alt=''><span>React Conf</span></a><a href=/v><h3>Keynote</h3></a></div><a href=/o aria-hidden=true tabindex=-1><span>Solo</span></a>";
    let page = render(html, 60).unwrap();
    let text = page.text();
    assert!(text.contains("Keynote") && text.contains("Solo"), "{text}");
    assert!(!text.contains("React Conf"), "{text}");
    assert_eq!(page.links.len(), 2, "{text}");
}

#[test]
fn a_link_that_paints_no_text_is_labelled_from_its_address() {
    let html = b"<a href='/payments/online-checkout.html'><img src=a.png alt=''></a><a href='https://www.example.org/'><svg></svg></a><a href='#top'><svg></svg></a><a href='/x' aria-label='Named'><svg></svg></a>";
    let text = render(html, 80).unwrap().text();
    assert!(text.contains("online checkout"), "{text}");
    assert!(text.contains("example.org"), "{text}");
    assert!(text.contains("Named"), "{text}");
    assert!(!text.contains("top"), "{text}");
}

#[test]
fn long_empty_gaps_shrink_but_links_and_paint_keep_their_rows() {
    let html = "<p>top</p><div style='height:900px'></div><div style='height:900px'></div>\
        <p>middle <a href='/m'>link</a></p><div style='height:900px'></div>\
        <div style='height:900px'></div><div style='height:900px'></div><p>end</p>";
    let page = render(html.as_bytes(), 60).unwrap();
    let text = page.text();
    let longest = text.split('\n').fold((0, 0), |(best, run), line| {
        let run = if line.trim().is_empty() { run + 1 } else { 0 };
        (best.max(run), run)
    });
    assert_eq!(longest.0, 1, "gaps stay short: {text:?}");
    let link_line = page.links[0].line;
    assert!(page.lines[link_line].contains("link"), "{text:?}");
    page.validate().unwrap();
}
#[test]
fn top_fixed_bar_late_in_the_dom_is_laid_out_first_once() {
    // YouTube-style: the player shell precedes the app shell that holds the
    // fixed masthead; a browser paints that bar over the top of the page.
    let html = "<style>\
        x-mast{position:fixed;top:0;width:100%}\
        .cookie{position:fixed;bottom:0}\
        .plain{position:fixed}\
        </style>\
        <div id=player><p>PLAYER</p></div>\
        <x-app><x-mast><a href='/'>HEADER</a></x-mast><p>GUIDE</p></x-app>\
        <div class=cookie>COOKIE</div><div class=plain>PLAIN</div>";
    let page = render(html.as_bytes(), 40).unwrap();
    let text = page.text();
    let at = |n: &str| text.find(n).unwrap_or_else(|| panic!("{n} in {text:?}"));
    assert_eq!(text.matches("HEADER").count(), 1, "{text:?}");
    assert!(at("HEADER") < at("PLAYER"), "{text:?}");
    assert!(
        at("PLAYER") < at("GUIDE") && at("GUIDE") < at("COOKIE"),
        "{text:?}"
    );
    assert_eq!(page.links.len(), 1);
    assert_eq!(page.links[0].line, 0);
    // A bar that is not hoisted (hidden) is not rendered anywhere.
    let hidden = render(
        b"<style>x-mast{position:fixed;top:0}</style><p>BODY</p><x-mast hidden>HID</x-mast>",
        40,
    )
    .unwrap();
    assert!(!hidden.text().contains("HID"));
}
#[test]
fn a_closed_details_dropdown_is_not_printed_but_an_accordion_body_is() {
    let html = "<style>.menu{position:absolute;right:0}</style>\
        <details class=lang><summary>EN</summary><div class=menu><a href='/en'>English</a><a href='/vi'>Tieng Viet</a></div></details>\
        <details><summary>Question</summary><p>Answer in the flow</p></details>\
        <details open><summary>Open menu</summary><div class=menu><a href='/x'>Shown</a></div></details>";
    let page = render(html.as_bytes(), 60).unwrap();
    let text = page.text();
    assert!(text.contains("EN") && text.contains("Question"), "{text:?}");
    assert!(
        !text.contains("English") && !text.contains("Tieng Viet"),
        "{text:?}"
    );
    assert!(text.contains("Answer in the flow"), "{text:?}");
    assert!(
        text.contains("Shown"),
        "an open details keeps its menu: {text:?}"
    );
    assert_eq!(page.links.len(), 1, "{:?}", page.links);
}
#[test]
fn layout_accepts_deep_content_and_rejects_excessive_depth() {
    let nested = |depth| {
        format!(
            "{}<button data-metis-node-id='1'>Action</button>{}",
            "<div>".repeat(depth),
            "</div>".repeat(depth)
        )
    };
    let page = render(nested(250).as_bytes(), 80).unwrap();
    assert_eq!(page.links.len(), 1);
    assert!(page.text().contains("Action"));
    let err = render(nested(260).as_bytes(), 80).unwrap_err();
    assert!(err.to_string().contains("DOM complexity limit"));
}

#[test]
fn fixed_headers_use_the_space_reserved_by_body_padding() {
    let html = b"<style>body{padding-top:3ch}</style><link rel=stylesheet href='/nav.css'><body><p>Article</p><header>Top<br>More</header></body>";
    let resources = std::collections::BTreeMap::from([(
        "/nav.css".into(),
        "header{position:fixed;top:0}".into(),
    )]);
    let pinned = render_resources(html, 80, &resources).unwrap();
    assert_eq!(&pinned.lines[..4], ["Top", "More", "", "Article"]);
    let ordinary = render(html, 80).unwrap();
    assert_eq!(&ordinary.lines[..2], ["", "Article"]);
}

#[test]
fn pinned_bars_follow_active_external_styles_and_inline_position() {
    let html = b"<link rel=stylesheet href='/nav.css' media='(min-width:640px)'><div class=chat>Help</div><p>Article</p><header>Navigation</header>";
    let resources = std::collections::BTreeMap::from([(
        "/nav.css".into(),
        "header{position:FIXED;top:0}.chat{--pin:fixed;position:var(--pin);right:0;bottom:0}"
            .into(),
    )]);
    let wide = render_resources(html, 100, &resources).unwrap();
    assert_eq!(wide.lines[0], "Navigation");
    assert_eq!(wide.lines[wide.dock.unwrap()], "Help");
    let narrow = render_resources(html, 60, &resources).unwrap();
    assert_eq!(narrow.lines[0], "Help");
    assert!(narrow.dock.is_none());
    let inline = render(
        b"<p>Article</p><header style='POSITION:FIXED;top:0'>Navigation</header>",
        80,
    )
    .unwrap();
    assert_eq!(inline.lines[0], "Navigation");
}

#[test]
fn a_bottom_fixed_banner_first_in_the_dom_is_laid_out_after_the_content() {
    let html = "<style>.cookie{position:fixed;bottom:0;left:0;right:0}</style>\
        <div class=cookie><p>We use cookies to run this site.</p><a href='/accept'>Accept</a></div>\
        <header><a href='/'>Home</a></header><main><p>Article body</p></main>";
    let page = render(html.as_bytes(), 60).unwrap();
    let text = page.text();
    let at = |n: &str| text.find(n).unwrap_or_else(|| panic!("{n} in {text:?}"));
    assert!(
        at("Home") < at("Article body") && at("Article body") < at("We use cookies"),
        "{text:?}"
    );
    assert_eq!(text.matches("We use cookies").count(), 1, "{text:?}");
    assert_eq!(page.links.len(), 2);
    assert!(
        page.lines[page.links[1].line].contains("Accept"),
        "{:?}",
        page.links
    );
}
#[test]
fn a_bottom_right_launcher_becomes_the_dock_at_the_end_of_the_page() {
    let html = "<style>.chat{position:fixed;right:20px;bottom:20px}.cookie{position:fixed;bottom:0;left:0;right:0}</style>\
        <div class=chat><a href='/ask'>Ask Phat</a></div>\
        <div class=cookie><p>We use cookies to run this site.</p></div>\
        <p>Body one</p><p>Body two</p>";
    let page = render(html.as_bytes(), 60).unwrap();
    let dock = page.dock.expect("launcher is docked");
    assert_eq!(page.lines.len() - dock, 1, "{:?}", page.lines);
    assert!(page.lines[dock].contains("Ask Phat"), "{:?}", page.lines);
    let cookie = page
        .lines
        .iter()
        .position(|l| l.contains("We use cookies"))
        .unwrap();
    assert!(
        cookie < dock,
        "the banner stays above the pinned launcher: {:?}",
        page.lines
    );
    assert_eq!(page.links[0].line, dock);
    page.validate().unwrap();
    // Only a launcher is pinned; a bottom-left control, a banner or a plain page are not.
    for html in [
        "<style>.b{position:fixed;left:0;bottom:0}</style><p>Body</p><div class=b><a href='/x'>Up</a></div>",
        "<style>.b{position:fixed;right:0;bottom:0}</style><p>Body</p><div class=b><p>We use cookies to improve this site and measure how you use it every day.</p><p>Accept</p><p>Decline</p></div>",
        "<p>Body</p>",
    ] {
        let page = render(html.as_bytes(), 60).unwrap();
        assert!(page.dock.is_none() || page.lines.len() - page.dock.unwrap() <= MAX_DOCK_ROWS, "{:?}", page.dock);
    }
    let plain = render(b"<p>Body</p>", 60).unwrap();
    assert!(plain.dock.is_none());
    // Blank rows removed after layout keep the dock on its row.
    let gaps = render(
        b"<style>.chat{position:fixed;right:0;bottom:0}</style><div class=chat><a href='/ask'>Ask</a></div><p>One</p><div style='height:900px'></div><p>Two</p>",
        60,
    )
    .unwrap();
    let dock = gaps.dock.unwrap();
    assert!(
        gaps.lines[dock].contains("Ask") && dock == gaps.lines.len() - 1,
        "{:?}",
        gaps.lines
    );
}
#[test]
fn a_navigation_row_that_fits_the_line_is_not_squeezed_by_its_neighbours() {
    let html = "<style>.bar{display:flex;align-items:center;justify-content:space-between}\
        .nav{display:flex}.nav a{display:flex;padding:0 2px}p{margin:0}</style>\
        <div class=bar><div><p>Brand</p></div>\
        <div class=nav><a href='/a'><p>Jobs</p></a><a href='/b'><p>Refer and earn rewards</p></a>\
        <a href='/c'><p>Mock interview</p></a></div>\
        <div><button data-metis-node-id=9>Post a new job today</button> <button data-metis-node-id=10>Sign in</button></div></div>";
    let page = render(html.as_bytes(), 80).unwrap();
    let nav = page
        .lines
        .iter()
        .find(|l| l.contains("Jobs"))
        .unwrap_or_else(|| panic!("{:?}", page.lines));
    for label in ["Jobs", "Refer and earn rewards", "Mock interview"] {
        assert!(
            nav.contains(label),
            "{label} stays on the nav row: {:?}",
            page.lines
        );
    }
    // The neighbour gives way (its words wrap) instead of the labels being cut.
    assert!(
        page.lines.iter().any(|l| l.contains("Sign in")),
        "{:?}",
        page.lines
    );
}
#[test]
fn a_launcher_pinned_to_the_bottom_right_floats_at_the_right_edge() {
    let html = "<style>.chat{position:fixed;right:20px;bottom:20px}.top{position:fixed;left:0;bottom:0}</style>\
        <p>Body text</p><div class=chat><a href='/ask'>Ask Phat</a></div><div class=top><a href='/up'>Up</a></div>";
    let page = render(html.as_bytes(), 40).unwrap();
    let row = page.lines.iter().find(|l| l.contains("Ask Phat")).unwrap();
    assert!(
        row.starts_with(' ') && row.trim_end().len() >= 36,
        "right aligned: {row:?}"
    );
    let left = page.lines.iter().find(|l| l.contains("Up")).unwrap();
    assert!(
        left.trim_start().len() == left.len() || left.starts_with('['),
        "left stays left: {left:?}"
    );
    assert_eq!(page.links.len(), 2);
    // A banner with real text stays an ordinary block, and a panel marked hidden is not counted.
    let banner = render(
        b"<style>.b{position:fixed;right:0;bottom:0}</style><p>Body</p><div class=b><p>We use cookies to improve this site and measure traffic.</p><p>Accept</p></div>",
        60,
    )
    .unwrap();
    assert!(
        banner.lines.iter().any(|l| l.starts_with("We use cookies")),
        "{:?}",
        banner.lines
    );
    let with_panel = render(
        b"<style>.c{position:fixed;right:20px;bottom:20px}</style><p>Body</p><div class=c><button data-metis-node-id=3>Ask</button><section hidden><p>A long hidden panel with plenty of text that must not count as visible.</p></section></div>",
        40,
    )
    .unwrap();
    let ask = with_panel.lines.iter().find(|l| l.contains("Ask")).unwrap();
    assert!(ask.starts_with(' '), "{ask:?}");
}
#[test]
fn positioned_actions_keep_links_without_reserving_flex_tracks() {
    let page = render(
        br#"<style>
          .floating { position:relative; position:fixed; position:invalid }
          .overlay { position:absolute }
        </style>
        <main style="display:flex">
          <a class="floating" href="/assistant">Open assistant</a>
          <div>Primary content keeps the full width</div>
          <button class="overlay" data-metis-node-id="7">Close</button>
        </main>"#,
        40,
    )
    .unwrap();
    // A leading overlay keeps its document position (a fixed header bar);
    // later overlays follow the content.
    let text = page.text();
    let at = |needle: &str| text.find(needle).unwrap();
    assert!(at("Open assistant") < at("Primary content keeps the full width"));
    assert!(at("Primary content keeps the full width") < at("Close"));
    assert!(text.contains("Primary content keeps the full width"));
    assert_eq!(page.links.len(), 2);
    assert!(page.lines[page.links[0].line].contains("Open assistant"));
    assert!(page.lines[page.links[1].line].contains("Close"));
}

#[test]
fn table_tracks_respect_row_group_visibility_and_inheritance() {
    let page = render(
        br#"<table>
          <thead hidden><tr style="display:table-row"><td><a href="/group">Hidden group</a></td></tr></thead>
          <tbody style="color:green">
            <tr style="display:none"><td><a href="/row">Hidden row</a></td></tr>
            <tr hidden style="display:table-row">
              <td><a href="/first">First</a></td>
              <td hidden><a href="/cell">Hidden cell</a></td>
              <td><a href="/second">Second</a></td>
            </tr>
            <tr style="visibility:hidden"><td><a href="/invisible">Invisible</a></td></tr>
          </tbody>
        </table>"#,
        80,
    ).unwrap();
    assert_eq!(
        page.links
            .iter()
            .map(|link| link.target.as_str())
            .collect::<Vec<_>>(),
        ["/first", "/second"]
    );
    let line = &page.lines[page.links[0].line];
    assert_eq!(page.links[0].line, page.links[1].line);
    assert_eq!(line.matches(" | ").count(), 1, "{line}");
    assert!(line.ends_with("[2]Second"), "{line}");
    assert!(page
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("green")));
    assert!(!page.text().contains("Hidden"));
}

#[test]
fn author_display_can_reveal_an_html_hidden_element_in_flex() {
    let html = br#"
      <style>.shown { display: block } .off { display: none !important }</style>
      <main style="display:flex">
        <div hidden class="shown"><a href="/visible">Visible</a></div>
        <div hidden class="off" style="display:block"><a href="/off">Off</a></div>
        <div hidden="until-found" class="shown"><a href="/find">Find later</a></div>
        <div hidden style="display:invalid"><a href="/invalid">Invalid</a></div>
        <template style="display:block"><a href="/inert">Inert</a></template>
        <div hidden style="display:block"><a href="/inline">Inline reveal</a></div>
      </main>
    "#;
    let page = render(html, 80).unwrap();
    assert_eq!(
        page.links
            .iter()
            .map(|link| link.target.as_str())
            .collect::<Vec<_>>(),
        ["/visible", "/inline"]
    );
    let blocked = render_with_policy(
        html,
        80,
        &Default::default(),
        "https://fixture.invalid/",
        &["style-src 'none'".into()],
    )
    .unwrap();
    assert!(blocked.links.is_empty(), "{:?}", blocked.links);
}

fn flex_columns(html: &str, width: usize) -> Vec<String> {
    render(html.as_bytes(), width)
        .unwrap()
        .lines
        .into_iter()
        .filter(|line| !line.trim().is_empty())
        .collect()
}
#[test]
fn flex_items_size_by_content_grow_and_basis_not_equal_tracks() {
    // `flex: 1` takes the rest; the fixed 20px (3 cell) sidebar does not.
    let lines = flex_columns(
        "<div style='display:flex'><div style='flex:1'>Main</div><div style='flex:0 0 200px'>Side</div></div>",
        60,
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].find("Side"), Some(40), "{lines:?}");
    // Without grow, items stay content-sized and left-aligned, but their words apart.
    let lines = flex_columns(
        "<div style='display:flex'><span>One</span><span>Two</span></div>",
        60,
    );
    assert_eq!(lines[0].trim_end(), "One Two");
}
#[test]
fn a_flex_shorthand_resets_an_earlier_flex_basis() {
    // YouTube search: the basis left over from the first rule squeezed the page to one column.
    let lines = flex_columns(
        "<style>.c{flex:1;flex-basis:0.000001px;min-width:0}.c.c{width:100%;flex:none}</style>
         <div style='display:flex;justify-content:center'><div class='c'>One two three</div></div>",
        60,
    );
    assert_eq!(lines, ["One two three"]);
    // The other order still lets the longhand win.
    let lines = flex_columns(
        "<div style='display:flex'><div style='flex:none;flex-basis:20ch'>A</div><div>B</div></div>",
        60,
    );
    assert_eq!(lines[0].find('B'), Some(20), "{lines:?}");
}
#[test]
fn inline_flex_neighbours_share_a_row_and_wrap() {
    let html = "<style>.chip{display:inline-flex;margin-right:1ch}.chip div{display:block}</style>
        <div><i class='chip'><div>Alpha</div></i><i class='chip'><div>Beta</div></i><i class='chip'><div>Gamma</div></i></div>";
    assert_eq!(flex_columns(html, 60)[0].trim_end(), "Alpha Beta Gamma");
    let narrow = flex_columns(html, 12);
    assert_eq!(narrow.len(), 2, "{narrow:?}");
}
#[test]
fn a_label_row_inside_a_card_link_keeps_its_layout() {
    let row = "<div style='display:flex;gap:2ch'><div>Hanoi</div><div>Full time</div></div>";
    let lines = flex_columns(&format!("<a href='/job'><h6>Engineer</h6>{row}</a>"), 60);
    assert!(
        lines.iter().any(|line| line.contains("Hanoi  Full time")),
        "{lines:?}"
    );
    // Right after the number, a short flex label still stays beside it.
    let lines = flex_columns(
        "<a href='/x'><span style='display:flex'>Label</span></a>",
        60,
    );
    assert_eq!(lines[0].trim_end(), "[1]Label");
}
#[test]
fn flex_percentage_items_do_not_compound_in_nested_containers() {
    // MUI-style Grid: container > item(50%) > container > item(50%).
    let html = "<div style='display:flex;flex-wrap:wrap;width:100%'>
        <div style='flex-basis:50%;max-width:50%'>
          <div style='display:flex;flex-wrap:wrap;width:100%'>
            <div style='flex-basis:50%;max-width:50%'>AAAA BBBB CCCC DDDD</div>
            <div style='flex-basis:50%;max-width:50%'>EEEE FFFF GGGG HHHH</div>
          </div>
        </div>
        <div style='flex-basis:50%;max-width:50%'>IIII</div>
      </div>";
    for width in [80usize, 160, 240] {
        let lines = flex_columns(html, width);
        // The first inner item gets a quarter of the page, not an eighth.
        let first = lines[0].find("AAAA").unwrap();
        let second = lines[0].find("EEEE").unwrap();
        assert_eq!(second - first, width / 4, "width {width}: {lines:?}");
        assert_eq!(lines[0].find("IIII"), Some(width / 2), "width {width}");
    }
}
#[test]
fn flex_justify_content_distributes_leftover_space() {
    let html = |justify: &str| {
        format!("<div style='display:flex;justify-content:{justify}'><span>L</span><span>R</span></div>")
    };
    let between = flex_columns(&html("space-between"), 40);
    assert_eq!(between[0].find('R'), Some(39), "{between:?}");
    let end = flex_columns(&html("flex-end"), 40);
    assert_eq!(end[0].find('L'), Some(38), "{end:?}");
    let center = flex_columns(&html("center"), 40);
    assert_eq!(center[0].find('L'), Some(19), "{center:?}");
}
#[test]
fn flex_row_reverse_flips_order_and_packing() {
    let lines = flex_columns(
        "<div style='display:flex;flex-direction:row-reverse'><span>A</span><span>B</span></div>",
        20,
    );
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].trim(), "BA");
    assert!(
        lines[0].starts_with(' ') && lines[0].len() >= 19,
        "{:?}",
        lines[0]
    );
    let order = flex_columns(
        "<div style='display:flex'><span style='order:2'>C</span><span>A</span><span style='order:1'>B</span></div>",
        20,
    );
    assert_eq!(order[0].trim(), "ABC");
}
#[test]
fn flex_align_items_places_short_items_in_the_row() {
    let tall = "<div>x<br>y<br>z</div>";
    let row = |align: &str, own: &str| {
        let html =
            format!("<div style='display:flex;{align}'>{tall}<span style='{own}'>M</span></div>");
        render(html.as_bytes(), 20)
            .unwrap()
            .lines
            .iter()
            .position(|line| line.contains('M'))
            .unwrap()
    };
    assert_eq!(row("", ""), 0);
    assert_eq!(row("align-items:center", ""), 1);
    assert_eq!(row("align-items:flex-end", ""), 2);
    assert_eq!(row("align-items:center", "align-self:flex-start"), 0);
    assert_eq!(row("align-items:bogus", ""), 0);
}
#[test]
fn flex_auto_margins_absorb_free_space() {
    let lines = flex_columns(
        "<div style='display:flex'><span>Logo</span><span style='margin-left:auto'>Menu</span></div>",
        30,
    );
    assert_eq!(lines.len(), 1);
    assert!(lines[0].starts_with("Logo"), "{:?}", lines[0]);
    assert!(lines[0].trim_end().ends_with("Menu"), "{:?}", lines[0]);
    assert_eq!(lines[0].trim_end().chars().count(), 30);
    let centered = flex_columns(
        "<div style='display:flex'><span style='margin:0 auto'>Mid</span></div>",
        21,
    );
    assert_eq!(centered[0].find("Mid"), Some(9), "{:?}", centered[0]);
}
#[test]
fn grid_auto_fit_columns_follow_the_available_width() {
    let items: String = (1..=8).map(|n| format!("<div>i{n}</div>")).collect();
    let grid = |width| {
        flex_columns(
            &format!(
                "<div style='display:grid;grid-template-columns:repeat(auto-fit,minmax(10ch,1fr))'>{items}</div>"
            ),
            width,
        )
    };
    let wide = grid(40);
    assert_eq!(wide.len(), 2, "{wide:?}");
    assert!(wide[0].contains("i1") && wide[0].contains("i4") && !wide[0].contains("i5"));
    let narrow = grid(22);
    assert_eq!(narrow.len(), 4, "{narrow:?}");
    assert!(narrow[0].contains("i1") && narrow[0].contains("i2") && !narrow[0].contains("i3"));
    let tiny = grid(9);
    assert_eq!(tiny.len(), 8, "{tiny:?}");
}
#[test]
fn grid_items_can_span_columns_and_auto_place_around_them() {
    let lines = flex_columns(
        "<div style='display:grid;grid-template-columns:1fr 1fr;gap:0'><div style='grid-column:1 / -1'>Header</div><div>L</div><div>R</div><div style='grid-column:span 2'>Footer</div></div>",
        20,
    );
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[0].trim(), "Header");
    assert!(lines[1].starts_with('L') && lines[1].trim_end().ends_with('R'));
    assert_eq!(lines[2].trim(), "Footer");
}
#[test]
fn unsupported_grid_templates_keep_a_single_column() {
    for template in [
        "[full-start] 1fr [full-end]",
        "subgrid",
        "repeat(auto-fit, 1fr 2fr)",
    ] {
        let lines = flex_columns(
            &format!("<div style='display:grid;grid-template-columns:{template}'><div>One</div><div>Two</div></div>"),
            30,
        );
        assert_eq!(lines.len(), 2, "{template}: {lines:?}");
    }
}
#[test]
fn flex_rows_wrap_when_minimum_sizes_do_not_fit() {
    let html = "<div style='display:flex'><div style='width:200px'>aaa</div><div style='width:200px'>bbb</div><div style='width:200px'>ccc</div></div>";
    // 25 cells each cannot share 40 columns without wrapping.
    let lines = flex_columns(html, 40);
    assert!(lines.len() >= 2, "{lines:?}");
    assert!(lines.iter().all(|line| line.chars().count() <= 40));
    let all = lines.join(" ");
    assert!(all.contains("aaa") && all.contains("bbb") && all.contains("ccc"));
}
#[test]
fn calc_and_fractional_percent_widths_resolve() {
    let lines = flex_columns(
        "<div style='display:flex;width:calc(100% - 16px)'><div style='flex-basis:33.333333%'>x</div><div>y</div></div>",
        48,
    );
    // calc(100% - 16px) is 48 - 2 = 46 cells; a third of that is 15.
    assert_eq!(lines[0].find('y'), Some(15), "{lines:?}");
}
#[test]
fn flex_layout_keeps_words_whole_at_every_terminal_width() {
    let html = "<div style='display:flex;flex-wrap:wrap;width:100%;max-width:1280px'>
        <div style='flex-basis:50%;max-width:50%'>
          <div style='display:flex;border:1px solid #000;padding:16px 28px'>
            <button style='display:inline-flex'>Khám phá việc làm</button>
          </div>
          <p>Tìm các vị trí công nghệ đã được xác minh</p>
        </div>
        <div style='flex-basis:50%;max-width:50%'><p>Mức thưởng giới thiệu minh bạch</p></div>
      </div>";
    let words = [
        "Khám",
        "phá",
        "việc",
        "làm",
        "Tìm",
        "các",
        "vị",
        "trí",
        "công",
        "nghệ",
        "Mức",
        "thưởng",
        "minh",
        "bạch",
    ];
    for width in [40usize, 60, 80, 110, 150, 190, 240] {
        let page = render(html.as_bytes(), width).unwrap();
        let tokens: std::collections::HashSet<&str> = page
            .lines
            .iter()
            .flat_map(|line| line.split_whitespace())
            .collect();
        for word in words {
            assert!(
                tokens.contains(word),
                "width {width}: {word} split\n{}",
                page.text()
            );
        }
        assert!(
            page.lines.iter().all(|line| line.chars().count() <= width),
            "width {width} overflowed"
        );
    }
}
#[test]
fn grid_and_flex_do_not_place_non_rendered_children_in_tracks() {
    for display in ["grid;grid-template-columns:1fr 1fr", "flex"] {
        let html = format!(
            "<main style='display:{display}'><div>Left</div>
             <div hidden>Hidden</div><template>Template</template>
             <script type='application/json'>{{}}</script><div style='display:none'>CSS hidden</div>
             <div style='visibility:hidden'>Invisible</div><div>Next row</div></main>"
        );
        let page = render(html.as_bytes(), 48).unwrap();
        let lines: Vec<_> = page
            .lines
            .iter()
            .filter(|line| !line.trim().is_empty())
            .collect();
        if display == "flex" {
            assert_eq!(lines.len(), 1, "{}", page.text());
            // Content-sized items: Left (4) and Invisible (9), each with a cell after it, precede
            // Next row. Hidden, template, script and CSS-hidden children contribute no cells.
            assert_eq!(lines[0].find("Next row"), Some(15), "{}", page.text());
        } else {
            assert_eq!(lines.len(), 2, "{}", page.text());
            assert_eq!(lines[0].trim(), "Left");
            assert_eq!(lines[1].trim_end(), "Next row");
        }
        assert!(!page.text().contains("Hidden"));
    }
}
#[test]
fn flex_column_and_background_cascade_are_stable() {
    let html=b"<div style='display:flex;flex-direction:column;background:#123;background-color:white'><p>First</p><p>Second</p></div>";
    for _ in 0..20 {
        let page = render(html, 60).unwrap();
        assert_eq!(page.lines, vec!["First", "Second"]);
        assert!(page
            .runs
            .iter()
            .all(|r| r.style.background.as_deref() == Some("white")));
    }
}
#[test]
fn presentational_table_keeps_centered_search_controls() {
    let page=render(b"<table cellpadding='0' cellspacing='0'><tr><td width='25%'></td><td align='center'><input value='Search'></td><td width='25%'><a href='/advanced'>Advanced</a></td></tr></table>",80).unwrap();
    let line = page
        .lines
        .iter()
        .find(|line| line.contains("[Search]"))
        .unwrap();
    assert!(!line.contains('|'));
    assert!((30..45).contains(&line.find("[Search]").unwrap()), "{line}");
    assert!(page.lines[page.links[0].line].contains("Advanced"));
    page.validate().unwrap();
}
#[test]
fn content_links_and_hidden_nodes() {
    let p=render(b"<title>Title</title><h1>Hello</h1><p>A <a href='/next'>next</a> page</p><script>secret</script><div hidden>hidden</div><div style='display: none'>gone</div>",80).unwrap();
    assert_eq!(p.title, "Title");
    assert_eq!(p.text(), "Hello\nA [1]next page");
    assert_eq!(p.links[0].target, "/next");
    assert_eq!(p.links[0].line, 1);
}
#[test]
fn display_rejects_invalid_overrides_and_respects_multi_keyword_flow() {
    let page = render(
        b"<style>.hidden {display:none} .hidden {display:bogus} .restored {display:block   flow-root}</style><div class=hidden>Secret <a href='/secret'>Hidden link</a></div><span>Lead</span><span class='hidden restored'>Restored</span><div>Start<div style='display:inline flow'> middle</div> end</div>",
        80,
    )
    .unwrap();
    assert_eq!(page.lines, ["Lead", "Restored", "Start middle end"]);
    assert!(page.links.is_empty());
}

#[test]
fn white_space_pre_wrap_keeps_spaces_and_breaks_but_wraps_long_lines() {
    let style = "<style>div{white-space:pre-wrap}</style>";
    let page = |body: &str| render(format!("{style}{body}").as_bytes(), 20).unwrap();
    let wrapped = page("<div>alpha  beta gamma delta epsilon\n  next <b>bold</b>word</div>");
    assert_eq!(
        wrapped.lines,
        ["alpha  beta gamma ", "delta epsilon", "  next boldword"]
    );
    // Spaces at the end of a full row do not indent the next one.
    assert_eq!(
        page("<div>abcdefghijklmnopqrst   next</div>").lines,
        ["abcdefghijklmnopqrst", "next"]
    );
    let long = page(&format!("<div>{}</div>", "x".repeat(50)));
    assert_eq!(long.lines.len(), 3, "{:?}", long.lines);
    // `pre` itself never wraps.
    let pre = render(b"<pre>one two three four five six</pre>", 20).unwrap();
    assert_eq!(pre.lines, ["one two three four five six"]);
    // A bubble inside a panel wraps within its own box.
    let bubble = render(b"<style>.log{display:flex;flex-direction:column}p{white-space:pre-wrap;max-width:80%;border:1px solid #999;padding:0 8px;align-self:flex-start}</style><div class=log><p>one two three four five six seven eight nine ten eleven twelve</p></div>", 40).unwrap();
    assert!(
        bubble
            .lines
            .iter()
            .all(|line| UnicodeWidthStr::width(line.trim_end()) <= 32),
        "{:?}",
        bubble.lines
    );
    assert!(bubble.text().contains("twelve"), "{:?}", bubble.lines);
}

#[test]
fn white_space_pre_line_preserves_breaks_without_collapsing_nonbreaking_spaces() {
    let page = render(
        b"<style>div{white-space:pre-line} div{white-space:invalid}</style><div>one&nbsp;&nbsp;two   three<span style='white-space:inherit'>\r\n\n four\t five</span><b style='white-space:initial'>\n six</b></div>",
        80,
    )
    .unwrap();
    assert_eq!(
        page.lines,
        ["one\u{a0}\u{a0}two three", "", "four five six"]
    );
}

#[test]
fn stylesheet_controls_visibility_and_preformatted_flow() {
    let p = render(b"<style>.hide {display:none} #code {white-space: pre}</style><div class='hide'>secret</div><div id='code'>a  b</div><div>visible</div>",80).unwrap();
    assert_eq!(p.lines, vec!["a  b", "visible"]);
}
#[test]
fn box_spacing_width_and_css_override_of_pre_defaults() {
    let page=render(b"<div style='width:12ch;padding:1ch 2ch;margin:1ch'>alpha beta gamma</div><p>after</p><pre style='white-space:normal'>a  b</pre>",40).unwrap();
    assert_eq!(
        page.lines,
        vec!["", "   alpha beta", "   gamma", "", "after", "a b"]
    );
}
#[test]
fn tables_align_columns_and_remap_links_and_styles() {
    let page=render("<table><tr><th>项目</th><th>Value</th></tr><tr><td><a href='/next'>A</a></td><td style='color:red'>12</td></tr><tr><td>Long</td><td>3</td></tr></table>".as_bytes(),40).unwrap();
    assert_eq!(page.lines, vec!["项目 | Value", "[1]A | 12", "Long | 3"]);
    assert_eq!(page.links[0].line, 1);
    assert!(page
        .runs
        .iter()
        .any(|r| r.line == 1 && r.style.color.as_deref() == Some("red")));
    page.validate().unwrap();
}
#[test]
fn table_padding_keeps_rows_aligned_without_standalone_column_dividers() {
    let page = render(
        br#"<table>
        <tr><td><div style="height:40px">Name</div></td><td>Value</td><td>Date</td></tr>
        <tr><td><a href="/one">One</a></td><td><br>42</td><td>Today</td></tr>
        <tr><td>Two</td><td style="color:blue">23</td><td>Today</td></tr>
        </table>"#,
        80,
    )
    .unwrap();
    assert!(page.lines[0].contains(" | Value"));
    assert!(page.lines[1].trim().is_empty(), "{:?}", page.lines);
    assert_eq!(page.links[0].line, 2);
    assert!(page.lines[2].contains("[1]One"));
    assert!(page.lines[3].contains("| 42"), "{:?}", page.lines);
    assert!(page
        .runs
        .iter()
        .any(|run| run.style.color.as_deref() == Some("blue")
            && page.lines[run.line][run.start..run.end].contains("23")));
    page.validate().unwrap();
}
#[test]
fn csp_controls_styles_forms_and_document_base() {
    let page=render_with_policy(b"<base href='https://evil.test/'><style>p {display:none}</style><p style='color:red'>visible</p><form action='/submit'></form>",80,&Default::default(),"https://example.com/",&["style-src 'none'; form-action 'none'; base-uri 'self'".into()]).unwrap();
    assert_eq!(page.base_url, "https://example.com/");
    assert!(page.text().contains("visible"));
    assert!(!page.forms[0].supported);
    assert!(!page
        .runs
        .iter()
        .any(|r| r.style.color.as_deref() == Some("red")));
}
#[test]
fn grapheme_clusters_are_not_split_or_overcounted() {
    let page = render("<p>12345678👨‍👩‍👧‍👦ab é</p>".as_bytes(), 10).unwrap();
    assert_eq!(page.lines[0], "12345678👨‍👩‍👧‍👦");
    assert_eq!(page.lines[1], "ab é");
}
#[test]
fn code_keeps_indentation_and_wide_lines() {
    let p = render(
        b"<pre>fn main() {\n\tprintln!(\"long code line\");\n}</pre>",
        10,
    )
    .unwrap();
    assert_eq!(
        p.lines,
        vec!["fn main() {", "    println!(\"long code line\");", "}"]
    );
}
#[test]
fn wraps_unicode_and_whitespace_across_elements() {
    let p = render("<p>hello <b>wide</b> world 世界世界</p>".as_bytes(), 10).unwrap();
    assert_eq!(p.lines, vec!["hello wide", "world", "世界世界"]);
}
#[test]
fn rejects_control_sequences_in_ipc() {
    let mut p = render(b"<p>ok</p>", 80).unwrap();
    p.lines[0].push('\x1b');
    assert!(p.validate().is_err());
}
#[test]
fn malformed_html_and_limits() {
    assert!(render(b"<p>broken<b>but readable", 80)
        .unwrap()
        .text()
        .contains("brokenbut readable"));
    assert!(render(&vec![b'x'; MAX_INPUT + 1], 80).is_err());
}
#[test]
fn flex_column_reverse_stacks_children_from_the_last_to_the_first() {
    let text = |html: &str| {
        render(html.as_bytes(), 40)
            .unwrap()
            .text()
            .lines()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        text("<div style='display:flex;flex-direction:column-reverse'><p>one</p><p>two</p><p>three</p></div>"),
        ["three", "two", "one"]
    );
    assert_eq!(
        text("<div style='display:flex;flex-flow:column-reverse wrap'><p>one</p><p>two</p></div>"),
        ["two", "one"]
    );
    // Plain column and row-reverse keep their own meaning.
    assert_eq!(
        text("<div style='display:flex;flex-direction:column'><p>one</p><p>two</p></div>"),
        ["one", "two"]
    );
    assert_eq!(
        text("<div style='display:block;flex-direction:column-reverse'><p>one</p><p>two</p></div>"),
        ["one", "two"]
    );
}
#[test]
fn grid_auto_flow_column_fills_each_column_before_the_next() {
    let rows = |html: &str| {
        render(html.as_bytes(), 40)
            .unwrap()
            .text()
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    };
    let items = "<a>A</a><a>B</a><a>C</a><a>D</a><a>E</a>";
    assert_eq!(
        rows(&format!("<div style='display:grid;grid-template-rows:repeat(2,auto);grid-auto-flow:column'>{items}</div>")),
        ["A C E", "B D"]
    );
    // `column dense` and three rows behave the same way.
    assert_eq!(
        rows(&format!("<div style='display:grid;grid-template-rows:auto auto auto;grid-auto-flow:column dense'>{items}</div>")),
        ["A D", "B E", "C"]
    );
    // Without explicit rows, or with the default flow, the grid fills rows first.
    assert_eq!(
        rows(&format!("<div style='display:grid;grid-template-columns:1fr 1fr 1fr;grid-template-rows:auto auto'>{items}</div>")),
        ["A B C", "D E"]
    );
    // Fewer items than rows leaves one item per row without empty ones.
    assert_eq!(
        rows("<div style='display:grid;grid-template-rows:repeat(5,auto);grid-auto-flow:column'><a>A</a><a>B</a></div>"),
        ["A", "B"]
    );
}
#[test]
fn a_min_content_grid_track_takes_the_width_its_item_states() {
    let lines = |html: &str| {
        render(html.as_bytes(), 60)
            .unwrap()
            .text()
            .lines()
            .map(|line| line.trim_end().to_string())
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
    };
    // Wikipedia's page body: a wide fixed track beside a `min-content` side panel. The panel is
    // 20 cells wide, and the main column gives way instead of leaving it one cell.
    let page = lines(
        "<div style='display:grid;grid-template-columns:minmax(0,50rem) min-content;grid-template-areas:\"main side\"'>\
         <div style='grid-area:main'>Main column text that is fairly long indeed</div>\
         <div style='grid-area:side;width:12.5rem'>Appearance panel with several words</div></div>",
    );
    let side = page[0]
        .find("Appearance")
        .expect("side panel on the first row");
    assert!((20..=40).contains(&side), "{page:?}");
    assert!(page.iter().all(|line| line.len() <= 60), "{page:?}");
    assert!(
        page.iter()
            .any(|line| line.trim_start().contains("with several words")),
        "{page:?}"
    );
    // With no stated width the track shares the row like `1fr`.
    let shared = lines(
        "<div style='display:grid;grid-template-columns:1fr min-content'><div>left side words</div><div>right side words</div></div>",
    );
    assert!(
        shared[0].contains("left side words") && shared[0].contains("right side words"),
        "{shared:?}"
    );
    let right = shared[0].find("right").unwrap();
    assert!((20..=40).contains(&right), "{shared:?}");
}
#[test]
fn grid_items_spanning_rows_stand_beside_the_rows_they_cover() {
    let rows = |html: &str, width: usize| {
        render(html.as_bytes(), width)
            .unwrap()
            .text()
            .lines()
            .map(|line| line.trim_end().to_string())
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
    };
    // A sidebar that spans the two rows beside it.
    let side = rows(
        "<div style='display:grid;grid-template-columns:10ch 1fr'>\
         <div style='grid-row:span 2'>Side<br>bar<br>text</div><div>Top</div><div>Bottom</div></div>",
        40,
    );
    assert_eq!(side.len(), 3, "{side:?}");
    assert!(
        side[0].starts_with("Side") && side[0].contains("Top"),
        "{side:?}"
    );
    assert!(
        side[1].starts_with("bar") && side[1].contains("Bottom"),
        "{side:?}"
    );
    assert!(side[2].starts_with("text"), "{side:?}");
    let top = side[0].find("Top").unwrap();
    assert_eq!(side[1].find("Bottom"), Some(top), "{side:?}");
    // `grid-row: 1 / 3` and `grid-row-end: span 2` say the same thing.
    for rule in ["grid-row:1 / 3", "grid-row-start:1;grid-row-end:span 2"] {
        let lines = rows(
            &format!(
                "<div style='display:grid;grid-template-columns:10ch 1fr'>\
                 <div style='{rule}'>Side<br>bar</div><div>Top</div><div>Bottom</div></div>"
            ),
            40,
        );
        assert!(
            lines[0].contains("Top") && lines[1].contains("Bottom"),
            "{rule}: {lines:?}"
        );
    }
    // A named area taller than one row, as in Wikipedia's article skin.
    let area = rows(
        "<div style='display:grid;grid-template-columns:1fr 12ch;grid-template-areas:\"head .\" \"body panel\" \"foot panel\"'>\
         <div style='grid-area:head'>Head</div><div style='grid-area:body'>Body text</div>\
         <div style='grid-area:foot'>Foot text</div><div style='grid-area:panel'>Panel<br>of tools</div></div>",
        40,
    );
    assert_eq!(area.len(), 3, "{area:?}");
    assert_eq!(area[0].trim(), "Head");
    assert!(
        area[1].starts_with("Body text") && area[1].contains("Panel"),
        "{area:?}"
    );
    assert!(
        area[2].starts_with("Foot text") && area[2].contains("of tools"),
        "{area:?}"
    );
    let panel = area[1].find("Panel").unwrap();
    assert_eq!(area[2].find("of tools"), Some(panel), "{area:?}");
    // Rows after the span start a new band below it.
    let below = rows(
        "<div style='display:grid;grid-template-columns:10ch 1fr'>\
         <div style='grid-row:span 2'>Side</div><div>One</div><div>Two</div><div>Three</div><div>Four</div></div>",
        40,
    );
    assert_eq!(below.len(), 3, "{below:?}");
    assert!(
        below[2].starts_with("Three") && below[2].contains("Four"),
        "{below:?}"
    );
}
#[test]
fn grid_auto_flow_dense_fills_holes_left_by_wide_items() {
    let rows = |flow: &str| {
        render(
            format!(
                "<div style='display:grid;grid-template-columns:1fr 1fr 1fr;{flow}'>\
                 <div style='grid-column:span 2'>A</div><div style='grid-column:span 2'>B</div><div>C</div></div>"
            )
            .as_bytes(),
            30,
        )
        .unwrap()
        .text()
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
    };
    assert_eq!(rows(""), ["A", "B C"]);
    assert_eq!(rows("grid-auto-flow:row dense"), ["A C", "B"]);
}

#[test]
fn a_single_line_in_a_pixel_sized_row_is_not_padded_to_a_blank_row() {
    let rows = "<style>.row{display:flex;align-items:center;height:40px}</style>\
        <div class=row><a href=/a>first</a></div><div class=row><a href=/b>second</a></div>\
        <table><tr><td><div class=row>third</div></td></tr><tr><td><div class=row>fourth</div></td></tr></table>";
    let text = render(rows.as_bytes(), 80).unwrap().text();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let at = |word: &str| lines.iter().position(|l| l.contains(word)).unwrap();
    assert_eq!(at("second"), at("first") + 1, "{text}");
    assert_eq!(at("fourth"), at("third") + 1, "{text}");
    // Without centring, or with a fill, an edge or a clearly tall box, the size stays.
    let centred = "display:flex;align-items:center;";
    for kept in [
        "<div style='height:40px'>x</div>".to_string(),
        format!("<div style='{centred}height:40px;background:navy'>x</div>"),
        format!("<div style='{centred}height:40px;border:1px solid red'>x</div>"),
        format!("<div style='{centred}height:96px'>x</div>"),
    ] {
        let page = format!("<p>before</p>{kept}<p>after</p>");
        let text = render(page.as_bytes(), 80).unwrap().text();
        let plain = render(b"<p>before</p><div>x</div><p>after</p>", 80)
            .unwrap()
            .text();
        assert!(
            text.lines().count() > plain.lines().count(),
            "{kept}\n{text}"
        );
    }
}

#[test]
fn a_checkbox_that_acts_as_a_menu_button_shows_its_name_instead_of_an_empty_box() {
    let page = |html: &str| render(html.as_bytes(), 80).unwrap().text();
    let labelled = page("<input type=checkbox role=button id=m aria-label='Main menu'><label for=m>Main menu</label>");
    assert!(!labelled.contains("[ ]"), "{labelled}");
    assert_eq!(labelled.matches("Main menu").count(), 1, "{labelled}");
    let bare = page("<input type=checkbox role=button aria-label=Tools>");
    assert!(bare.contains("Tools") && !bare.contains("[ ]"), "{bare}");
    // An ordinary checkbox keeps its box and state, and so does a button with no name.
    let plain =
        page("<input type=checkbox id=a><label for=a>Agree</label><input type=checkbox checked>");
    assert!(plain.contains("[ ]") && plain.contains("[x]"), "{plain}");
    assert!(page("<input type=checkbox role=button>").contains("[ ]"));
    let open = page("<input type=checkbox role=button checked aria-label=Tools>");
    assert!(open.contains("[x]Tools"), "{open}");
}

#[test]
fn a_menu_label_is_dropped_only_when_its_toggle_shows_the_same_name() {
    let page = |style: &str, label: &str| {
        let html = format!(
            "<style>.gone{{display:none}}.unseen{{visibility:hidden}}</style>\
             <input type=checkbox role=button id=m {style} aria-label='Main menu'>{label}"
        );
        render(html.as_bytes(), 80).unwrap().text()
    };
    let same = "<label for=m> main  Menu </label>";
    // A page that hides the checkbox leaves its label as the only name.
    for hidden in [
        "style='display:none'",
        "class=gone",
        "class=unseen",
        "hidden",
    ] {
        let text = page(hidden, same);
        assert_eq!(
            text.to_lowercase().matches("menu").count(),
            1,
            "{hidden}: {text}"
        );
    }
    let text = page("", same);
    assert_eq!(text.to_lowercase().matches("menu").count(), 1, "{text}");
    // A toggle hidden from assistive technology is still drawn once.
    let html = b"<main><p>Text</p><input type=checkbox role=button id=m aria-hidden=true aria-label=Menu><label for=m>Menu</label></main>";
    let text = render(html, 80).unwrap().text();
    assert_eq!(text.matches("Menu").count(), 1, "{text}");
    // Other words are not a repetition, unless the page marks them as decoration.
    let text = page("", "<label for=m>Show 12 filters</label>");
    assert!(
        text.contains("Main menu") && text.contains("Show 12 filters"),
        "{text}"
    );
    let text = page("", "<label for=m aria-hidden=true>12 languages</label>");
    assert!(
        text.contains("Main menu") && !text.contains("12 languages"),
        "{text}"
    );
}

#[test]
fn horizontal_margins_on_inline_elements_keep_words_apart() {
    let text = |html: &str| render(html.as_bytes(), 80).unwrap().text();
    let spaced = text(
        "<p><span>Issues</span><span style='margin-left:8px'>5k</span></p>\
         <p><span style='margin-right:8px'>Code</span><span>6k</span></p>",
    );
    assert!(spaced.contains("Issues 5k"), "{spaced}");
    assert!(spaced.contains("Code 6k"), "{spaced}");
    let logical = text(
        "<style>.c{margin-inline-start:var(--x,.5rem)}</style>\
         <p><span>Pulls</span><span class=c>7k</span></p>",
    );
    assert!(logical.contains("Pulls 7k"), "{logical}");
    // No margin, or only padding (code spans before punctuation), stays joined.
    let joined = text(
        "<p><span>micro</span><span>scope</span></p>\
         <p>Run <code style='padding:2px 4px'>cargo</code>.</p>",
    );
    assert!(joined.contains("microscope"), "{joined}");
    assert!(joined.contains("Run cargo."), "{joined}");
}

#[test]
fn a_picture_column_gives_its_unused_width_to_squeezed_text() {
    let words = "lễ khai mạc Triển lãm quốc phòng quốc tế diễn ra tại sân bay Gia Lâm sáng nay";
    let row = |picture: &str| {
        let html = format!(
            "<div style='display:flex'>{picture}<div style='width:calc(100% - 385px)'>{words}</div></div>"
        );
        render(html.as_bytes(), 50).unwrap().text()
    };
    let widest = |text: &str| {
        text.lines()
            .map(|l| l.trim().chars().count())
            .max()
            .unwrap()
    };
    let freed = row("<a href=/a style='width:380px'><img src=/a.png></a>");
    assert!(widest(&freed) >= 30, "{freed}");
    // A column with words of its own keeps the width the page gave it.
    let kept = row("<div style='width:380px'>caption</div>");
    assert!(
        kept.lines().filter(|l| !l.trim().is_empty()).count() >= 6,
        "{kept}"
    );
    // So does a box with a control in it, even beside a picture.
    let form = row("<div style='width:380px'><img src=/a.png><input value=search></div>");
    assert!(
        form.lines().filter(|l| !l.trim().is_empty()).count() >= 6,
        "{form}"
    );
}

#[test]
fn main_content_row_is_recorded_only_for_a_visible_landmark() {
    let page = render(b"<nav><p>Menu</p></nav><main><h1>Title</h1></main>", 80).unwrap();
    assert_eq!(page.lines[page.main.unwrap()].trim(), "Title");
    for html in [
        "<p>No landmark</p>",
        "<main style='display:none'><p>Hidden</p></main><p>Shown</p>",
        "<p>Shown</p><main></main>",
    ] {
        assert_eq!(render(html.as_bytes(), 80).unwrap().main, None, "{html}");
    }
}

#[test]
fn a_description_does_not_run_down_an_icon_column() {
    let page = render(
        b"<table><tr><td style='width:40px'><img src=i.png alt='File:Question book new'></td>\
         <td>Sources are needed for this article</td></tr></table>",
        80,
    )
    .unwrap();
    assert!(page.text().contains('▪'), "{}", page.text());
    assert!(!page.text().contains("File"), "{}", page.text());
}

#[test]
fn an_unnamed_image_link_does_not_spell_its_address_down_a_column() {
    let page = render(
        b"<table><tr><td><div style='width:52px'><a href='/wiki/File:Question_book-new.svg'>\
          <img src=i.png alt=''></a></div></td><td>Sources are needed for this article, \
          please help by adding them to reliable published work.</td></tr></table>",
        80,
    )
    .unwrap();
    assert!(!page.text().contains("Que"), "{}", page.text());
}

#[test]
fn an_unusable_resource_reference_costs_only_itself() {
    let long = "a".repeat(9000);
    for tag in [
        format!("<link rel=stylesheet href='/x?{long}'>"),
        "<link rel=stylesheet href='/a\n.css'>".into(),
        format!("<link rel=modulepreload href='/x?{long}'>"),
        format!("<script src='/x?{long}'></script>"),
        format!("<script src=/a.js nonce={long}></script>"),
        format!("<script src=/a.js integrity={long}></script>"),
    ] {
        let page = render(
            format!("{tag}<script src=/kept.js></script><p>Readable content</p>").as_bytes(),
            80,
        )
        .unwrap();
        page.validate().unwrap();
        assert!(page.text().contains("Readable content"));
        let targets: Vec<_> = page.resources.iter().map(|r| r.target.as_str()).collect();
        assert_eq!(targets, ["/kept.js"]);
        assert!(page.warnings.iter().any(|w| w.starts_with("Skipped 1 ")));
    }
}

#[test]
fn oversized_form_state_keeps_the_page_and_blocks_only_that_form() {
    let long = "a".repeat(9000);
    let state = "v".repeat(70_000);
    for form in [
        format!("<form action='/x?{long}'><input name=q></form>"),
        format!("<form><input type=hidden name=state value={state}><input name=q></form>"),
        format!("<form><input name=q><button formaction='/x?{long}'>Go</button></form>"),
    ] {
        let page = render(
            format!("{form}<form action='/a\nb' method=something-else><input name=ok type='&#1;'><button type=SUBMIT>Send</button></form><p>Readable</p>").as_bytes(),
            80,
        )
        .unwrap();
        page.validate().unwrap();
        assert!(page.text().contains("Readable"));
        assert!(!page.forms[0].supported);
        // Nothing shortened is left to send by accident.
        assert!(page.forms[0].fields.iter().all(|f| f.value.is_empty()));
        let other = &page.forms[1];
        assert!(other.supported);
        assert_eq!(
            (other.method.as_str(), other.action.as_str()),
            ("GET", "/ab")
        );
        assert_eq!(other.fields[0].kind, "text");
        assert_eq!(other.buttons().count(), 1);
    }
}

#[test]
fn frames_open_as_pages_and_written_ones_show_their_text() {
    let page = render_with_policy(
        b"<p>Before</p><iframe src='/form?a=1' title=' Order  form '>fallback</iframe>\
          <div style='display:flex'><iframe src='https://player.example.net/v'></iframe></div>\
          <iframe src=/pixel width=1 height=1></iframe><iframe src=/none style='display:none'></iframe>\
          <iframe src=/hidden aria-hidden=true></iframe><iframe src='javascript:alert(1)'></iframe>\
          <iframe src='https://blocked.example/'></iframe><iframe></iframe>\
          <iframe srcdoc=\"<h2>Note</h2><a href=/x>Read</a><form><input></form><iframe srcdoc='deep'></iframe>\"></iframe><p>After</p>",
        80,
        &Default::default(),
        "https://shop.test/cart",
        &["frame-src 'self' https://player.example.net".into()],
    )
    .unwrap();
    page.validate().unwrap();
    let text = page.text();
    let targets: Vec<_> = page.links.iter().map(|link| link.target.as_str()).collect();
    assert_eq!(
        targets,
        ["https://shop.test/form?a=1", "https://player.example.net/v"],
        "{text}"
    );
    assert!(
        text.contains("[1]Open frame: Order form \u{b7} shop.test"),
        "{text}"
    );
    assert!(text.contains("[2]Open frame: player.example.net"), "{text}");
    assert!(text.contains("Note") && text.contains("Read") && text.contains("After"));
    for absent in ["fallback", "deep", "[1]Read", "open form", "pixel"] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
    // Writing more documents than are laid out leaves the rest of the page.
    let many = "<iframe srcdoc='<p>inner</p>'></iframe>".repeat(9) + "<p>Rest</p>";
    let text = render(many.as_bytes(), 80).unwrap().text();
    assert!(
        text.matches("inner").count() == 4 && text.contains("Rest"),
        "{text}"
    );
}
#[test]
fn state_selectors_follow_the_attributes_of_the_snapshot() {
    let html = br"<style>.panel{display:none}#two:checked ~ .second{display:block}
        button:disabled{display:none}a:not(:link){display:none}.a\:checked{display:none}
        section:has(> .bad){display:none}</style>
        <input type=radio name=t id=one><input type=radio name=t id=two checked>
        <div class='panel first'>First panel</div><div class='panel second'>Second panel</div>
        <button disabled>Gone button</button><button>Kept button</button>
        <a>Bare anchor</a><a href=/x>Real link</a><p class='a:checked'>Escaped name</p>
        <section><p class=bad>Bad part</p></section><section><p>Good part</p></section>";
    let text = render(html, 80).unwrap().text();
    for shown in ["Second panel", "Kept button", "Real link", "Good part"] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    for hidden in [
        "First panel",
        "Gone button",
        "Bare anchor",
        "Escaped name",
        "Bad part",
    ] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
}
#[test]
fn lengths_are_computed_and_tracks_follow_their_content() {
    let row = |html: &str, word: &str| {
        let text = render(html.as_bytes(), 80).unwrap().text();
        let line = text.lines().find(|line| line.contains(word));
        line.unwrap_or_else(|| panic!("{word}: {text}")).to_owned()
    };
    let at = |html: &str, first: &str, second: &str| {
        let line = row(html, first);
        let column = |word: &str| line.find(word).unwrap_or_else(|| panic!("{word}: {line}"));
        column(second) - column(first)
    };
    // A column stands for ten pixels here.
    let grid = |tracks: &str| {
        format!("<style>:root{{--half:50%}}.g{{display:grid;grid-template-columns:{tracks}}}</style><div class=g><p>Left</p><p>Right</p><p>Next</p></div>")
    };
    let fixed = at(&grid("calc(320px - 5 * 8px) 1fr"), "Left", "Right");
    assert!((27..=30).contains(&fixed), "{fixed}");
    let least = at(&grid("min(240px, 90%) 1fr"), "Left", "Right");
    assert!((23..=26).contains(&least), "{least}");
    // An automatic column is as wide as its text and the fraction takes the rest.
    let fitted = at(&grid("auto 1fr"), "Left", "Right");
    assert!((4..=12).contains(&fitted), "{fitted}");
    let halves = at(&grid("1.5fr repeat(1, 0.5fr)"), "Left", "Right");
    assert!((56..=62).contains(&halves), "{halves}");
    // Nonsense leaves the page readable.
    for broken in [
        "calc(1px / 0) 1fr",
        "calc((((",
        "min() 1fr",
        "repeat(-1, 1fr)",
    ] {
        assert!(row(&grid(broken), "Left").contains("Left"), "{broken}");
    }
}
#[test]
fn runs_of_empty_rows_shrink_except_in_preformatted_text() {
    let html = b"<div><p>One</p><div style='height:200px;margin:90px 0'></div><p><br><br><br></p><p>Two</p></div><pre>a\n\n\n\nb</pre>";
    let text = render(html, 40).unwrap().text();
    let gap = |from: &str, to: &str| {
        let lines: Vec<_> = text.lines().map(str::trim).collect();
        let find = |word: &str| lines.iter().position(|line| *line == word).unwrap();
        find(to) - find(from)
    };
    assert_eq!(gap("One", "Two"), 2, "{text:?}");
    assert_eq!(gap("a", "b"), 4, "{text:?}");
}
#[test]
fn neighbours_in_a_row_never_run_together() {
    let item = |name: &str| format!("<div><a href=/{name}>{name}</a></div>");
    for names in [
        &["Signin", "Signup"][..],
        &["Signin", "Signup", "Somewhere", "Elsewhere", "Nowhere"],
    ] {
        let row: String = names.iter().map(|name| item(name)).collect();
        for wrap in ["nowrap", "wrap"] {
            let html = format!("<div style='display:flex;flex-wrap:{wrap}'>{row}</div>");
            let text = render(html.as_bytes(), 40).unwrap().text();
            assert!(
                !text.contains("Signin[") && !text.contains("SigninS"),
                "{wrap}: {text}"
            );
        }
    }
}
#[test]
fn labels_of_no_size_ignore_the_box_of_their_icon() {
    let html = |size: &str| {
        format!("<style>label{{display:flex;font-size:{size};width:45px;height:65px;position:absolute;left:0;top:-65px}}</style><input type=checkbox id=t><label for=t>Toggle All Items</label><p>Next</p>")
    };
    for size in ["0", "0px", "0rem"] {
        let text = render(html(size).as_bytes(), 80).unwrap().text();
        assert!(text.contains("Toggle All Items"), "{size}: {text}");
    }
    let text = render(html("16px").as_bytes(), 80).unwrap().text();
    assert!(!text.contains("Toggle All Items"), "{text}");
    // On a container it only removes the gaps between its children.
    let grid = b"<div style='font-size:0;width:100px'><span style='font-size:16px'>Several words in here</span></div>";
    assert!(!render(grid, 80)
        .unwrap()
        .text()
        .contains("Several words in here"));
}

#[test]
fn console_output_from_the_worker_is_checked() {
    let page = |console: Vec<String>| Page {
        version: 1,
        console,
        ..Page::default()
    };
    assert!(page(vec!["log: fine".into()]).validate().is_ok());
    assert!(page(vec![String::new(); CONSOLE_LINES + 1])
        .validate()
        .is_err());
    assert!(page(vec!["x".repeat(CONSOLE_WIDTH + 1)])
        .validate()
        .is_err());
    assert!(page(vec!["\u{1b}[2J".into()]).validate().is_err());
}

#[test]
fn discovery_asks_for_what_a_full_render_asks_for() {
    let html = br#"<title>Survey</title><base href="https://cdn.invalid/assets/">
        <meta http-equiv="content-security-policy" content="script-src https://cdn.invalid">
        <link rel=stylesheet href=site.css><link rel=stylesheet media=print href=print.css>
        <link rel=modulepreload href=dep.js><style>p{color:red}</style>
        <script src=app.js type=module></script><script src=old.js></script>
        <script src="bad
address.js"></script><p>Body text</p>"#;
    let url = "https://site.invalid/page";
    let headers = vec!["img-src 'none'".to_owned()];
    let full = render_with_policy(html, 80, &Default::default(), url, &headers).unwrap();
    let survey = discover(
        html,
        crate::Viewport::new(80, 24),
        url,
        &headers,
        crate::limits::ResourceMode::Standard,
    )
    .unwrap();
    let wanted = |page: &Page| {
        serde_json::to_string(&(
            &page.title,
            &page.base_url,
            &page.policies,
            &page.resources,
            &page.warnings,
        ))
        .unwrap()
    };
    assert_eq!(wanted(&survey), wanted(&full));
    assert_eq!(survey.resources.len(), 5, "{:?}", survey.resources);
    // Nothing is laid out: that is the whole point.
    assert!(survey.lines.is_empty() && survey.links.is_empty());
    assert!(!full.lines.is_empty());
    // A document over the node limit is refused here as it is by a render.
    let huge = "<p></p>".repeat(crate::engine::MAX_NODES + 1);
    assert!(discover(
        huge.as_bytes(),
        crate::Viewport::new(80, 24),
        url,
        &[],
        crate::limits::ResourceMode::Standard,
    )
    .is_err());
}

#[test]
fn many_small_stylesheets_leave_room_for_scripts() {
    let listed = |html: &str| {
        let page = render(html.as_bytes(), 80).unwrap();
        page.validate().unwrap();
        let scripts = page.resources.iter().filter(|file| file.script).count();
        let names: Vec<_> = page
            .resources
            .iter()
            .map(|file| file.target.clone())
            .collect();
        (names.len() - scripts, scripts, names)
    };
    let styles = |count: usize| -> String {
        (0..count)
            .map(|i| format!("<link rel=stylesheet href='/{i}.css'>"))
            .collect()
    };
    let scripts = |count: usize| -> String {
        (0..count)
            .map(|i| format!("<script src='/{i}.js'></script>"))
            .collect()
    };
    // Everything fits: nothing changes, and a file named twice takes one place.
    let (css, js, names) = listed(&format!("{}{}{}", styles(20), scripts(5), styles(20)));
    assert_eq!((css, js), (20, 5));
    assert_eq!((&*names[0], &*names[20]), ("/0.css", "/0.js"));
    // Too many: each kind keeps its first files and takes what the other leaves.
    let (css, js, names) = listed(&format!("{}{}", styles(60), scripts(7)));
    assert_eq!((css, js), (25, 7));
    assert_eq!((&*names[24], &*names[25]), ("/24.css", "/0.js"));
    let (css, js, _) = listed(&format!("{}{}", scripts(60), styles(7)));
    assert_eq!((css, js), (7, 25));
    let (css, js, _) = listed(&format!("{}{}", styles(60), scripts(60)));
    // Scripts that would be cut short anyway leave the places to the look of the page.
    assert_eq!((css, js), (28, 4));
    let (css, js, _) = listed(&format!("{}{}", styles(60), scripts(16)));
    assert_eq!((css, js), (16, 16));
    assert_eq!(listed(&scripts(700)).1, 32);
    // Advertising and telemetry of another site is never asked for, so it takes none.
    let refused: String = (0..20)
        .map(|i| format!("<script src='https://www.google-analytics.com/{i}.js'></script>"))
        .collect();
    let (css, js, names) = listed(&format!("{refused}{}{}", styles(60), scripts(4)));
    assert_eq!((css, js), (28, 4));
    assert!(
        !names.iter().any(|name| name.contains("analytics")),
        "{names:?}"
    );
    // Any other server's scripts are files of the page like its own.
    let (_, js, names) = listed("<script src='https://cdn.invalid/app.js'></script>");
    assert_eq!(js, 1, "{names:?}");
    let (css, js, names) = listed(&format!("{refused}{}{}", styles(10), scripts(4)));
    assert_eq!((css, js), (10, 4), "{names:?}");
    assert!(names.contains(&"/3.js".to_owned()));
    // Styles for another medium wait behind the ones in use.
    let print = "<link rel=stylesheet media=print href='/print.css'>";
    assert!(listed(&format!("{print}{}", styles(3)))
        .2
        .contains(&"/print.css".to_owned()));
    assert!(!listed(&format!("{print}{}", styles(32)))
        .2
        .contains(&"/print.css".to_owned()));
}

#[test]
fn a_page_that_hides_everything_is_shown_and_one_that_hides_a_part_is_not() {
    for new_layout in [false, true] {
        let text = |html: &str| {
            let mut parsed =
                ParsedDocument::parse(html.as_bytes(), crate::limits::ResourceMode::Standard)
                    .unwrap();
            parsed.new_layout = new_layout;
            let none = Default::default();
            let sources = crate::css_import::Sources {
                raw: &none,
                expanded: &none,
            };
            render_parsed(&parsed, 60, sources, "https://example.com/", &[])
                .unwrap()
                .text()
        };
        let all = text(
            "<body><div style='visibility:hidden'><h1>Courses</h1><a href=/c>Learn C</a>\
             <div style='position:absolute;visibility:hidden'>Closed menu</div>\
             <p style='display:none'>Never</p></div></body>",
        );
        assert!(
            all.contains("Courses") && all.contains("Learn C"),
            "{new_layout}: {all}"
        );
        assert!(
            !all.contains("Closed menu") && !all.contains("Never"),
            "{all}"
        );
        let part = text("<p>Shown</p><p style='visibility:hidden'>Secret</p>");
        assert!(part.contains("Shown") && !part.contains("Secret"), "{part}");
    }
}

#[test]
fn expanded_mode_loads_more_files_and_says_when_some_are_left_out() {
    let named = |count: usize, mode| {
        let html: String = (0..count)
            .map(|i| format!("<script src=/{i}.js></script>"))
            .collect();
        discover(
            html.as_bytes(),
            crate::Viewport::new(80, 24),
            "https://example.test/",
            &[],
            mode,
        )
        .unwrap()
    };
    let left_out =
        |page: &Page| (page.warnings.iter()).any(|w| w == crate::protocol::FILES_LEFT_OUT);
    use crate::limits::ResourceMode::{Expanded, Standard};
    let page = named(70, Expanded);
    assert_eq!((page.resources.len(), left_out(&page)), (70, false));
    let page = named(70, Standard);
    assert!(
        page.resources.len() <= 32 && left_out(&page),
        "{}",
        page.resources.len()
    );
    let page = named(300, Expanded);
    assert!(
        page.resources.len() <= 128 && left_out(&page),
        "{}",
        page.resources.len()
    );
    let mut page = named(70, Expanded);
    page.resources = [page.resources.clone(), page.resources].concat();
    assert!(
        page.validate().is_err(),
        "a renderer may not name more files than any mode loads"
    );
}

#[test]
fn a_block_of_thousands_of_variables_is_read_to_its_end() {
    let block = |count: usize| {
        let filler: String = (0..count).map(|i| format!("--token-{i}:{i}px;")).collect();
        let html = format!(
            "<style>:root{{{filler}--last:none}}.gone{{display:var(--last)}}</style>\
             <p>kept</p><p class=gone>hidden by the last variable</p>"
        );
        render(html.as_bytes(), 60).unwrap().text()
    };
    let text = block(3000);
    assert!(
        text.contains("kept") && !text.contains("hidden by"),
        "{text}"
    );
    // Past what is read the page still draws.
    assert!(block(20_000).contains("kept"));
}

#[test]
fn an_empty_box_of_the_colour_under_it_holds_no_row() {
    let gap = |style: &str| {
        let boxes = format!("<div style='height:48px;{style}'></div>").repeat(6);
        let html = format!("<p style='color:#111'>above</p>{boxes}<p>below</p>");
        let page = render(html.as_bytes(), 40).unwrap();
        let row = |word: &str| {
            page.lines
                .iter()
                .position(|line| line.contains(word))
                .unwrap()
        };
        row("below") - row("above")
    };
    assert!(
        gap("background:#ffffff") <= 3,
        "{}",
        gap("background:#ffffff")
    );
    // Boxes that show keep their rows.
    assert!(
        gap("background:#cc0000") > 6,
        "{}",
        gap("background:#cc0000")
    );
}

#[test]
fn a_see_through_box_draws_no_frame_and_keeps_its_row_level() {
    let page = |overlay: &str| {
        let html = format!(
            "<style>#t{{display:flex;align-items:center}}.r{{flex:1}}.s{{{overlay}}}</style>\
             <div id=t><span>Likes</span><div class=r>Reply<div class=s></div></div></div>"
        );
        render(html.as_bytes(), 60).unwrap()
    };
    let level = |page: &Page| {
        let row = |word: &str| {
            page.lines
                .iter()
                .position(|line| line.contains(word))
                .unwrap()
        };
        row("Likes") == row("Reply")
    };
    let clear = page("border:1px solid red;background:#c00;opacity:0");
    assert!(
        level(&clear) && clear.borders.is_empty(),
        "{:?}",
        clear.lines
    );
    assert!(!page("border:1px solid red").borders.is_empty());
    // Words that fade in are still there to read.
    let faded = render(b"<p style='opacity:0'>fading in</p>", 40).unwrap();
    assert!(faded.text().contains("fading in"));
}

#[test]
fn the_file_name_of_an_icon_is_not_read_as_its_description() {
    let html = b"<p><img alt=icon src=a.png> Free shipping</p>\
        <p><a href=/find><img alt=icon-search src=b.png></a></p>\
        <p><img alt=header_icon_location src=c.png> Deliver to</p>\
        <p><img alt='Icon of the year' src=d.png> <img alt=iconic src=e.png></p>";
    let none = Default::default();
    let sources = || crate::css_import::Sources {
        raw: &none,
        expanded: &none,
    };
    for new in [false, true] {
        let mut parsed =
            ParsedDocument::parse(html, crate::limits::ResourceMode::Standard).unwrap();
        parsed.new_layout = new;
        let page = render_parsed(&parsed, 80, sources(), "https://site.test/", &[]).unwrap();
        let text = page.text();
        for junk in ["icon-search", "header_icon", "icon Free"] {
            assert!(!text.contains(junk), "{new}: {text}");
        }
        assert!(
            text.contains("Free shipping") && text.contains("Deliver to"),
            "{text}"
        );
        // Words about icons are words, and the link that held only an icon still has a name.
        assert!(
            text.contains("Icon of the year") && text.contains("iconic"),
            "{text}"
        );
        assert_eq!(page.links.len(), 1, "{text}");
        assert!(text.contains("[1]"), "{text}");
    }
}

#[test]
fn the_default_layout_takes_back_padding_under_a_negative_margin_too() {
    let level = |style: &str| {
        let html = format!(
            "<ul style='display:flex;margin:0;padding:0'><li style='{style}'>Resources</li>\
             <li>Pricing</li></ul>"
        );
        let page = render(html.as_bytes(), 40).unwrap();
        let row = |word: &str| {
            page.lines
                .iter()
                .position(|line| line.contains(word))
                .unwrap()
        };
        row("Resources") == row("Pricing")
    };
    assert!(level("margin-block:-20px;padding-block:20px"));
    assert!(level("margin-top:-999999px;padding-top:20px"));
    assert!(!level("margin-top:-20px;margin-top:0;padding-top:20px"));
}
