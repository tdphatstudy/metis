//! Bounded stylesheet data for synchronous style reads in the script realm.
use crate::{csp::Policy, css, css_rules, html_tree};
use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize, Serialize)]
pub(super) struct StyleRule {
    selector: String,
    specificity: u32,
    media: Vec<String>,
    key: String,
    pseudo: String,
    declarations: String,
}

pub(super) struct Styles<'a> {
    pub policy: &'a Policy,
    pub base: &'a url::Url,
    pub expanded: &'a BTreeMap<String, String>,
    pub resources: &'a BTreeMap<String, String>,
    pub unrestricted_inline: bool,
    pub remaining_rules: usize,
    pub remaining_bytes: usize,
}

impl Styles<'_> {
    pub(super) fn rules(&mut self, element: ElementRef<'_>) -> Vec<StyleRule> {
        if self.remaining_rules == 0 || !html_tree::active(element) {
            return Vec::new();
        }
        let attrs = element.value();
        let nonce = attrs.attr("nonce");
        let source = match attrs.name() {
            "style" => {
                let content = element.text().collect::<String>();
                if !self.policy.inline(&content, false, false, nonce) {
                    return Vec::new();
                }
                std::borrow::Cow::Owned(content)
            }
            "link"
                if attrs.attr("rel").is_some_and(|value| {
                    value
                        .split_ascii_whitespace()
                        .any(|rel| rel.eq_ignore_ascii_case("stylesheet"))
                }) =>
            {
                let Some(href) = attrs.attr("href") else {
                    return Vec::new();
                };
                let Some(content) = self.resources.get(href) else {
                    return Vec::new();
                };
                if !self
                    .base
                    .join(href)
                    .is_ok_and(|target| self.policy.resource(&target, false, nonce))
                    || attrs
                        .attr("integrity")
                        .is_some_and(|integrity| !crate::csp::integrity_matches(integrity, content))
                {
                    return Vec::new();
                }
                std::borrow::Cow::Borrowed(self.expanded.get(href).unwrap_or(content).as_str())
            }
            _ => return Vec::new(),
        };
        let mut media = Vec::new();
        let mut rules = Vec::new();
        collect(
            &source,
            &mut media,
            &mut rules,
            &mut self.remaining_rules,
            &mut self.remaining_bytes,
        );
        rules
    }
}

/// What a page's rules may take in all.
pub(super) const RULES: usize = 3072;
pub(super) const BYTES: usize = 393_216;
/// Properties outside the ones that decide sizes and visibility are taken only while more
/// than this is left, so that they never push those out.
const EXTRA_RULES: usize = 2048;
const EXTRA_BYTES: usize = 262_144;

/// Custom properties, and what scripts usually read before they place or show something.
fn worth_reading(name: &str) -> bool {
    name.starts_with("--")
        || [
            "margin", "padding", "border", "overflow", "flex", "align-", "justify-", "gap",
            "text-", "font-", "grid-", "inset",
        ]
        .iter()
        .any(|start| name.starts_with(start))
        || matches!(
            name,
            "top"
                | "right"
                | "bottom"
                | "left"
                | "z-index"
                | "float"
                | "transform"
                | "cursor"
                | "pointer-events"
                | "letter-spacing"
                | "vertical-align"
                | "row-gap"
                | "column-gap"
                | "object-fit"
                | "aspect-ratio"
        )
}

fn collect(
    source: &str,
    media: &mut Vec<String>,
    out: &mut Vec<StyleRule>,
    remaining: &mut usize,
    bytes: &mut usize,
) {
    if source.len() > 200_000 || media.len() >= 16 {
        return;
    }
    for rule in css_rules::rules(source) {
        if *remaining == 0 {
            break;
        }
        if rule.media {
            if rule.prelude.len() <= 4096 {
                media.push(rule.prelude);
                collect(&rule.body, media, out, remaining, bytes);
                media.pop();
            }
            continue;
        }
        let mut declarations = String::new();
        let extra = *remaining > EXTRA_RULES && *bytes > EXTRA_BYTES;
        let mut count = 0;
        for (name, value, important) in css_rules::declarations(&rule.body) {
            let name = name.to_ascii_lowercase();
            if !matches!(
                name.as_str(),
                "font-size"
                    | "font-weight"
                    | "line-height"
                    | "display"
                    | "visibility"
                    | "direction"
                    | "color"
                    | "background-color"
                    | "white-space"
                    | "opacity"
                    | "position"
                    | "box-sizing"
                    | "width"
                    | "height"
                    | "min-width"
                    | "min-height"
                    | "max-width"
                    | "max-height"
                    | "content"
            ) && !(extra && worth_reading(&name))
                || value.len() > 128
                || value.is_empty()
                || value.contains([';', '{', '}'])
                || (name == "content" && !(value.starts_with('"') && value.ends_with('"')))
            {
                continue;
            }
            declarations.push_str(&name);
            declarations.push(':');
            declarations.push_str(&value);
            if important {
                declarations.push_str("!important");
            }
            declarations.push(';');
            count += 1;
            if declarations.len() > if name.starts_with("--") { 32_768 } else { 2048 }
                || count == 500
            {
                break;
            }
        }
        if declarations.is_empty() {
            continue;
        }
        for selector in css_rules::selectors(&rule.prelude) {
            if *remaining == 0 {
                return;
            }
            let selector = selector.trim();
            if selector.len() > 4096 {
                continue;
            }
            let (selector, pseudo) = pseudo_element(selector);
            if Selector::parse(selector).is_err()
                && Selector::parse(&without_states(selector)).is_err()
            {
                continue;
            }
            // Only index mandatory, unambiguous keys. Rules without one, and attribute
            // selectors, are still evaluated by the normal matcher.
            let key = css::rule_key(selector)
                .filter(|(kind, value)| *kind != '[' && value.is_ascii())
                .map(|(kind, value)| format!("{kind}{value}"))
                .unwrap_or_default();
            let cost = selector.len()
                + key.len()
                + declarations.len()
                + media.iter().map(String::len).sum::<usize>()
                + 128;
            if cost > *bytes {
                continue;
            }
            out.push(StyleRule {
                specificity: css::specificity(selector),
                selector: selector.to_owned(),
                key,
                pseudo: pseudo.to_owned(),
                media: media.clone(),
                declarations: declarations.clone(),
            });
            *remaining -= 1;
            *bytes -= cost;
        }
    }
}

/// The selector with each state that only the script realm can test (see `selectors.js`)
/// replaced by one the parser knows, to judge the rest of it.
fn without_states(selector: &str) -> String {
    let mut out = String::with_capacity(selector.len());
    let mut rest = selector;
    while let Some(at) = rest.find(':') {
        let name_at = at + 1;
        let end = rest[name_at..]
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .map_or(rest.len(), |length| name_at + length);
        let escaped = rest[..at].ends_with('\\');
        let state = matches!(
            rest[name_at..end].to_ascii_lowercase().as_str(),
            "checked"
                | "disabled"
                | "enabled"
                | "required"
                | "optional"
                | "indeterminate"
                | "placeholder-shown"
                | "focus"
                | "focus-visible"
                | "focus-within"
                | "target"
                | "defined"
                | "any-link"
                | "link"
                | "modal"
                | "popover-open"
        );
        out.push_str(&rest[..at]);
        out.push_str(if state && !escaped {
            ":root"
        } else {
            &rest[at..end]
        });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn pseudo_element(selector: &str) -> (&str, &str) {
    let lower = selector.to_ascii_lowercase();
    for pseudo in [
        "before",
        "after",
        "marker",
        "placeholder",
        "first-line",
        "first-letter",
    ] {
        let Some(start) = lower.strip_suffix(pseudo) else {
            continue;
        };
        let prefix = if let Some(prefix) = start.strip_suffix("::") {
            prefix
        } else if let Some(prefix) = start.strip_suffix(':') {
            if matches!(pseudo, "marker" | "placeholder") {
                continue;
            }
            prefix
        } else {
            continue;
        };
        if prefix.ends_with(char::is_whitespace) || prefix.ends_with('\\') {
            continue;
        }
        return (
            if prefix.is_empty() {
                "*"
            } else {
                &selector[..prefix.len()]
            },
            pseudo,
        );
    }
    (selector, "")
}
