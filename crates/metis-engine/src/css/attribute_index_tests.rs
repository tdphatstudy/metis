use super::*;

#[test]
fn attributes_filter_candidates_without_skipping_siblings_or_negations() {
    let doc = scraper::Html::parse_document(
        r#"<main data-title="] with spaces"><p data-name="item" title="A">First</p><p title="B">Second</p></main>"#,
    );
    let mut sheet = Sheet::new(80);
    sheet.add(r#"[data-name^="it"][TITLE]{color:red} [data-title="] with spaces"] > [title="B"]{color:blue} :not([data-name]){font-weight:bold} [data-name] + p{background-color:green}"#);
    assert!(sheet.index.attributes.contains_key("title"));
    assert!(sheet.index.attributes.contains_key("data-name"));
    let sel = Selector::parse("p").unwrap();
    let mut nodes = doc.select(&sel);
    let first = sheet.style(nodes.next().unwrap(), &Style::default());
    let next = sheet.style(nodes.next().unwrap(), &Style::default());
    assert_eq!(first.color.as_deref(), Some("red"));
    assert_eq!(next.color.as_deref(), Some("blue"));
    assert!(next.bold && !first.bold);
    assert_eq!(next.background.as_deref(), Some("green"));
}
