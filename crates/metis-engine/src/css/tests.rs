use super::*;
#[test]
fn unmatched_rules_preserve_inheritance_and_html_hints() {
    let html = scraper::Html::parse_document(
        "<b style='--ink:blue;color:red'><span><img width=80><i style='color:var(--ink)'>x</i></span></b><div hidden></div>",
    );
    let node = |tag: &str| html.select(&Selector::parse(tag).unwrap()).next().unwrap();
    let mut sheet = Sheet::default();
    for _ in 0..2 {
        let parent = sheet.style(node("b"), &Style::default());
        let middle = sheet.style(node("span"), &parent);
        assert!(middle.bold);
        assert_eq!(middle.color.as_deref(), Some("red"));
        assert_eq!(
            sheet.style(node("i"), &middle).color.as_deref(),
            Some("blue")
        );
        assert_eq!(
            sheet.style(node("img"), &middle).width,
            Some(Length::Cells(10))
        );
        assert!(sheet.style(node("div"), &parent).hidden);
        sheet.add(".unrelated { display: none }");
    }
}

#[test]
fn borders_expand_cascade_reset_and_keep_variable_components_pending() {
    let html = scraper::Html::parse_document("<div id='parent' style='border:3ch dotted red;color:blue'><p id='child' style='--frame:2px solid rgb(10, 20, 30);border:var(--frame);border-left-width:12ch;border-top:none;border-bottom-color:transparent'></p></div><p id='invalid' style='border:solid red;border-style:nonsense;border-left-width:-1px'></p>");
    let mut sheet = Sheet::default();
    sheet.add("#child { border-right-color:lime !important; }");
    let parent = sheet.style(
        html.select(&Selector::parse("#parent").unwrap())
            .next()
            .unwrap(),
        &Style::default(),
    );
    let child = sheet.style(
        html.select(&Selector::parse("#child").unwrap())
            .next()
            .unwrap(),
        &parent,
    );
    assert_eq!(child.borders[0].cells(), 0);
    assert_eq!(child.borders[1].style, BorderStyle::Solid);
    assert_eq!(child.borders[1].color.as_deref(), Some("lime"));
    assert_eq!(child.borders[2].color.as_deref(), Some("transparent"));
    assert_eq!(child.borders[3].cells(), 3);
    assert_eq!(
        crate::colors::rgb(child.borders[3].color.as_deref().unwrap()),
        Some((10, 20, 30))
    );
    let invalid = sheet.style(
        html.select(&Selector::parse("#invalid").unwrap())
            .next()
            .unwrap(),
        &parent,
    );
    assert!(invalid
        .borders
        .iter()
        .all(|side| side.style == BorderStyle::Solid && side.cells() == 1));
    let child_html = scraper::Html::parse_document(
        "<div style='border:solid blue;border:var(--missing)'></div>",
    );
    let style = sheet.style(
        child_html
            .select(&Selector::parse("div").unwrap())
            .next()
            .unwrap(),
        &parent,
    );
    assert!(
        style.borders.iter().all(|side| side.cells() == 0),
        "invalid computed shorthand cannot reveal older declarations"
    );
    let no_border = sheet.style(
        html.select(&Selector::parse("#invalid").unwrap())
            .next()
            .unwrap(),
        &Style::default(),
    );
    assert_eq!(no_border.borders[0].color.as_deref(), Some("red"));
}
use scraper::Html;
#[test]
fn custom_properties_inherit_computed_values_and_expand_shorthands_in_order() {
    let html=Html::parse_document("<div id=parent><p id=child style='--Tone:blue; padding:var(--Spacing);padding-left:5ch; margin-left:7ch;margin:var(--missing);color:var(--Alias);width:var(--n)px'>text</p></div>");
    let mut sheet = Sheet::default();
    sheet.add("#parent{--Tone:RED;--Alias:var(--Tone);--Spacing:1ch 2ch;--n:20} #child{--Tone:green!important} ");
    let parent = sheet.style(
        html.select(&Selector::parse("#parent").unwrap())
            .next()
            .unwrap(),
        &Style::default(),
    );
    let child = sheet.style(
        html.select(&Selector::parse("#child").unwrap())
            .next()
            .unwrap(),
        &parent,
    );
    assert_eq!(child.color.as_deref(), Some("red"));
    assert_eq!(child.padding, [1, 2, 1, 5]);
    assert_eq!(child.margin, [0; 4]);
    assert_eq!(
        child.width, None,
        "variable tokens cannot join a following unit"
    );
    assert_eq!(
        child.variables.get("--Tone").and_then(Option::as_deref),
        Some("green")
    );
}
#[test]
fn variables_fallback_cycles_case_and_inline_policy_do_not_corrupt_styles() {
    let html=Html::parse_document("<p style='--Accent:blue;color:var(--accent,var(--Accent));background:var(--bad,var(--missing,rgb(1, 2, 3)));--bad:var(--bad);--kept:red;--kept:var(bad)'>Text</p>");
    let element = html.select(&Selector::parse("p").unwrap()).next().unwrap();
    let mut sheet = Sheet::default();
    sheet.add("p{--Accent:rebeccapurple;color:var(--Accent)}");
    let style = sheet.style(element, &Style::default());
    assert_eq!(style.color.as_deref(), Some("blue"));
    assert_eq!(
        crate::colors::rgb(style.background.as_deref().unwrap()),
        Some((1, 2, 3))
    );
    assert_eq!(
        style.variables.get("--kept").and_then(Option::as_deref),
        Some("red")
    );
    let blocked = sheet.style_allowed(element, &Style::default(), false);
    assert_eq!(blocked.color.as_deref(), Some("rebeccapurple"));
    assert!(blocked.background.is_none());
}
#[test]
fn cascade_specificity_inheritance_and_important() {
    let html = Html::parse_document(
        "<div id='parent'><span class='code' style='color: blue'>x</span></div>",
    );
    let el = html
        .select(&Selector::parse("span").unwrap())
        .next()
        .unwrap();
    let mut sheet = Sheet::default();
    sheet.add(
        "span { color: red; } #parent .code {color: green !important;} .code {font-weight: bold;}",
    );
    let result = sheet.style(
        el,
        &Style {
            white_space: WhiteSpace::Preserve,
            ..Style::default()
        },
    );
    assert_eq!(result.color.as_deref(), Some("green"));
    assert!(result.bold);
    assert_eq!(result.white_space, WhiteSpace::Preserve);
}

/// Utility frameworks escape nearly every class name. Such a rule must be filed under the
/// name elements really carry, or each of them is tried against every element.
#[test]
fn escaped_names_are_indexed_as_the_element_spells_them() {
    let class = |name: &str| Some(('.', name.to_owned()));
    for (selector, key) in [
        (r".sm\:flex", class("sm:flex")),
        (r".w-1\/2", class("w-1/2")),
        (r".\!g-z-\[1002\]", class("!g-z-[1002]")),
        (r".bottom-\[24\%\]:hover", class("bottom-[24%]")),
        (r"div.a\ b", class("a b")),
        (r".\31 0px", class("10px")),
        (r".x\2d y", class("x-y")),
        (r"ul .b\.c:not(.d)", class("b.c")),
        (r".a\>b > .e\+f", class("e+f")),
        (r#"[title="a\"b"] .g"#, class("g")),
        (r"#x\:y", Some(('#', "x:y".to_owned()))),
        (".a—b", class("a—b")),
        (".tiếng-việt", class("tiếng-việt")),
        // Nothing reliable to key on: every element is tried, as before.
        (r"svg|a", None),
        (r"[data\-x]", None),
        (r"* > :root", None),
        ("\\", None),
    ] {
        assert_eq!(rule_key(selector), key, "{selector}");
    }
}

#[test]
fn rules_with_escaped_class_names_still_apply() {
    let html = scraper::Html::parse_document(
        "<p class='sm:hidden'>a</p><p class='10px'>b</p><p class='w-1/2 x-y'>c</p><p class='kept'>d</p>",
    );
    let mut sheet = Sheet::default();
    sheet.add(r".sm\:hidden{display:none} .\31 0px{display:none} .w-1\/2.x\2d y{display:none}");
    let hidden: Vec<bool> = html
        .select(&Selector::parse("p").unwrap())
        .map(|node| sheet.style(node, &Style::default()).hidden)
        .collect();
    assert_eq!(hidden, [true, true, true, false]);
}
