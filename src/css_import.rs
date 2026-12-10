//! Resolves `@import` in stylesheets by inlining the imported sheets.
//!
//! The broker owns networking, so it downloads imported sheets and splices their text into the
//! importing sheet (wrapped in `@media`/`@supports`/`@layer` when the import had conditions).
//! The sandboxed worker only ever sees one self-contained stylesheet.
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub start: usize,
    pub end: usize,
    pub target: String,
    pub media: Option<String>,
    pub supports: Option<String>,
    /// `Some(None)` is an anonymous `layer`, `Some(Some(name))` a named one.
    pub layer: Option<Option<String>>,
}

/// Finds top-level `@import` rules, skipping comments and strings.
pub fn find(css: &str) -> Vec<Import> {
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
    while i < bytes.len() {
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
    if rest.len() >= 4 && rest[..4].eq_ignore_ascii_case("url(") {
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
    if target.is_empty() {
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

/// Replaces each import with its body from `bodies` (keyed by `Import::target`). Imports without a
/// body are removed, so a failed download never leaves a dangling `@import` rule.
pub fn inline(css: &str, imports: &[Import], bodies: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(css.len());
    let mut at = 0;
    for import in imports {
        out.push_str(&css[at..import.start]);
        at = import.end;
        let Some(body) = bodies.get(&import.target) else {
            continue;
        };
        let body = body.trim_start_matches('\u{feff}');
        let mut wrapped = body.to_string();
        if let Some(layer) = &import.layer {
            wrapped = match layer {
                Some(name) => format!("@layer {name}{{{wrapped}}}"),
                None => format!("@layer{{{wrapped}}}"),
            };
        }
        if let Some(supports) = &import.supports {
            wrapped = format!("@supports ({supports}){{{wrapped}}}");
        }
        if let Some(media) = &import.media {
            wrapped = format!("@media {media}{{{wrapped}}}");
        }
        out.push('\n');
        out.push_str(&wrapped);
        out.push('\n');
    }
    out.push_str(&css[at..]);
    out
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
        let bodies = HashMap::from([
            ("a.css".to_string(), "a{color:blue}".to_string()),
            ("b.css".to_string(), "b{color:green}".to_string()),
        ]);
        let out = inline(css, &imports, &bodies);
        assert!(out.contains("a{color:blue}"));
        assert!(out.contains("@media print{b{color:green}}"));
        assert!(!out.contains("@import"));
        assert!(out.ends_with("p{color:red}"));
        assert_eq!(inline("p{}", &[], &bodies), "p{}");
    }
}
