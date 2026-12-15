//! Stylesheet discovery and expansion run only in the renderer. The broker
//! receives bounded URL references and returns separately admitted CSS bodies.
use crate::protocol::{self, RenderRequest, MAX_IMPORT_DEPTH, MAX_STYLE_IMPORTS};
use std::collections::BTreeMap;
use url::Url;

pub type Sheets = BTreeMap<String, String>;

/// Keep the original bytes for integrity checks and for script lookups.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub raw: &'a Sheets,
    pub expanded: &'a Sheets,
}

pub fn targets(css: &str) -> Vec<String> {
    find(css).into_iter().map(|rule| rule.target).collect()
}

/// Precompute once per document so reflow and computed style share the same CSS.
/// Repeated imports count toward both the expansion count and the output bound.
pub fn prepare(request: &RenderRequest) -> Sheets {
    let mut expanded = Sheets::new();
    let mut remaining = request.limits.resource_bytes;
    for (href, base) in &request.style_imports.roots {
        let (Some(css), Ok(base)) = (request.resources.get(href), Url::parse(base)) else {
            continue;
        };
        let mut output = Expansion {
            bodies: &request.style_imports.bodies,
            remaining,
            count: MAX_STYLE_IMPORTS,
            text: String::new(),
        };
        if output.append(css, &base, 0).is_some() {
            remaining = output.remaining;
            expanded.insert(href.clone(), output.text);
        }
    }
    expanded
}

struct Expansion<'a> {
    bodies: &'a Sheets,
    remaining: usize,
    count: usize,
    text: String,
}
impl Expansion<'_> {
    fn push(&mut self, text: &str) -> Option<()> {
        self.remaining = self.remaining.checked_sub(text.len())?;
        self.text.push_str(text);
        Some(())
    }

    fn append(&mut self, css: &str, base: &Url, depth: usize) -> Option<()> {
        let mut at = 0;
        for rule in find(css) {
            self.push(&css[at..rule.start])?;
            at = rule.end;
            if depth >= MAX_IMPORT_DEPTH || self.count == 0 {
                continue;
            }
            let Ok(url) = base.join(&rule.target) else {
                continue;
            };
            let Some(body) = self.bodies.get(url.as_str()) else {
                continue;
            };
            self.count -= 1;
            self.push("\n")?;
            if let Some(media) = &rule.media {
                self.push("@media ")?;
                self.push(media)?;
                self.push("{")?;
            }
            if let Some(test) = &rule.supports {
                self.push("@supports (")?;
                self.push(test)?;
                self.push("){")?;
            }
            if let Some(layer) = &rule.layer {
                self.push("@layer")?;
                if let Some(name) = layer {
                    self.push(" ")?;
                    self.push(name)?;
                }
                self.push("{")?;
            }
            let body = body.trim_start_matches('\u{feff}');
            if body.contains('@') {
                self.append(body, &url, depth + 1)?;
            } else {
                self.push(body)?;
            }
            for wrapped in [
                rule.layer.is_some(),
                rule.supports.is_some(),
                rule.media.is_some(),
            ] {
                if wrapped {
                    self.push("}")?;
                }
            }
            self.push("\n")?;
        }
        self.push(&css[at..])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Import {
    pub start: usize,
    pub end: usize,
    pub target: String,
    pub media: Option<String>,
    pub supports: Option<String>,
    /// `Some(None)` is an anonymous `layer`, `Some(Some(name))` a named one.
    pub layer: Option<Option<String>>,
}

/// Finds top-level `@import` rules, skipping comments and strings.
fn find(css: &str) -> Vec<Import> {
    let bytes = css.as_bytes();
    let mut found = Vec::new();
    let (mut i, mut depth) = (0, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i = css[i + 2..]
                    .find("*/")
                    .map_or(bytes.len(), |n| i + 2 + n + 2);
                continue;
            }
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < bytes.len() && bytes[i] != q {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'@' if depth == 0
                && css
                    .get(i..i + 7)
                    .is_some_and(|s| s.eq_ignore_ascii_case("@import")) =>
            {
                if let Some(import) = parse(css, i) {
                    i = import.end;
                    found.push(import);
                    if found.len() == MAX_STYLE_IMPORTS {
                        break;
                    }
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    found
}

fn parse(css: &str, start: usize) -> Option<Import> {
    let bytes = css.as_bytes();
    let mut i = start + 7;
    let mut end = None;
    let (mut paren, mut quote) = (0usize, None);
    let prelude_start = i;
    while i < bytes.len() && i - prelude_start <= 16_384 {
        let c = bytes[i];
        match quote {
            Some(q) => {
                if c == b'\\' {
                    i += 1;
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                b'"' | b'\'' => quote = Some(c),
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b';' if paren == 0 => {
                    end = Some(i + 1);
                    break;
                }
                b'{' | b'}' => return None,
                _ => {}
            },
        }
        i += 1;
    }
    let end = end?;
    let mut rest = css[prelude_start..end - 1].trim();
    let target;
    if rest
        .get(..4)
        .is_some_and(|s| s.eq_ignore_ascii_case("url("))
    {
        let close = matching_paren(rest, 3)?;
        target = unquote(&rest[4..close]);
        rest = rest[close + 1..].trim();
    } else if rest.starts_with(['"', '\'']) {
        let q = rest.chars().next()?;
        let close = rest[1..].find(q)? + 1;
        target = rest[1..close].to_string();
        rest = rest[close + 1..].trim();
    } else {
        return None;
    }
    if !protocol::valid_import_target(&target) {
        return None;
    }
    let (mut layer, mut supports) = (None, None);
    loop {
        let lower = rest.to_ascii_lowercase();
        if lower.starts_with("layer(") {
            let close = matching_paren(rest, 5)?;
            layer = Some(Some(rest[6..close].trim().to_string()));
            rest = rest[close + 1..].trim_start();
        } else if lower == "layer" || lower.starts_with("layer ") {
            layer = Some(None);
            rest = rest[5..].trim_start();
        } else if lower.starts_with("supports(") {
            let close = matching_paren(rest, 8)?;
            supports = Some(rest[9..close].trim().to_string());
            rest = rest[close + 1..].trim_start();
        } else {
            break;
        }
    }
    let media = (!rest.is_empty()).then(|| rest.to_string());
    Some(Import {
        start,
        end,
        target,
        media,
        supports,
        layer,
    })
}

fn matching_paren(text: &str, open: usize) -> Option<usize> {
    let (mut depth, mut quote) = (0usize, None);
    for (i, c) in text.char_indices().skip_while(|(i, _)| *i < open) {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            },
        }
    }
    None
}

fn unquote(text: &str) -> String {
    let text = text.trim();
    for q in ['"', '\''] {
        if let Some(inner) = text.strip_prefix(q).and_then(|t| t.strip_suffix(q)) {
            return inner.to_string();
        }
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_import_form_and_ignores_comments_strings_and_nested_rules() {
        let css = r#"@charset "utf-8";
/* @import url(commented.css); */
@import url("a.css");
@IMPORT 'b.css' screen and (min-width: 600px);
@import url(c.css) layer(base) supports(display: grid) (prefers-color-scheme: dark);
@import url( d.css ) layer;
.x::after { content: "@import url(string.css);" }
@media print { @import url(nested.css); }
"#;
        let found = find(css);
        let targets: Vec<_> = found.iter().map(|i| i.target.as_str()).collect();
        assert_eq!(targets, ["a.css", "b.css", "c.css", "d.css"]);
        assert_eq!(
            found[1].media.as_deref(),
            Some("screen and (min-width: 600px)")
        );
        assert_eq!(found[2].layer, Some(Some("base".to_string())));
        assert_eq!(found[2].supports.as_deref(), Some("display: grid"));
        assert_eq!(
            found[2].media.as_deref(),
            Some("(prefers-color-scheme: dark)")
        );
        assert_eq!(found[3].layer, Some(None));
        assert!(find("@import url(;").is_empty());
        assert!(find("@import ;").is_empty());
    }

    #[test]
    fn inlining_wraps_conditions_and_drops_failed_imports() {
        let css = "@import url(a.css);@import url(b.css) print;@import url(gone.css);p{color:red}";
        let imports = find(css);
        assert_eq!(imports.len(), 3);
        let bodies = Sheets::from([
            ("https://example.org/a.css".into(), "a{color:blue}".into()),
            ("https://example.org/b.css".into(), "b{color:green}".into()),
        ]);
        let mut expansion = Expansion {
            bodies: &bodies,
            remaining: 1024,
            count: MAX_STYLE_IMPORTS,
            text: String::new(),
        };
        expansion
            .append(css, &Url::parse("https://example.org/").unwrap(), 0)
            .unwrap();
        let out = expansion.text;
        assert!(out.contains("a{color:blue}"));
        assert!(out.contains("@media print{b{color:green}}"));
        assert!(!out.contains("@import"));
        assert!(out.ends_with("p{color:red}"));
    }

    #[test]
    fn discovery_handles_unicode_and_bounds_the_number_of_references() {
        assert_eq!(
            targets("@import '中é.css';@import 'bad\nurl';"),
            ["中é.css"]
        );
        assert_eq!(
            targets(&"@import 'a.css';".repeat(200)).len(),
            MAX_STYLE_IMPORTS
        );
    }

    #[test]
    fn repeated_imports_cannot_amplify_past_the_byte_limit() {
        let bodies = Sheets::from([("https://example.org/a.css".into(), "x".repeat(60))]);
        let mut expansion = Expansion {
            bodies: &bodies,
            remaining: 100,
            count: MAX_STYLE_IMPORTS,
            text: String::new(),
        };
        assert!(expansion
            .append(
                "@import 'a.css';@import 'a.css';",
                &Url::parse("https://example.org/").unwrap(),
                0
            )
            .is_none());
        assert!(expansion.text.len() <= 100);
    }
}
