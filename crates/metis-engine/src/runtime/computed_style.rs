//! Bounded stylesheet data for synchronous style reads in the script realm.
use crate::{csp::Policy, css, css_rules, html_tree};
use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize, Serialize)]
pub(super) struct FontRule {
    selector: String,
    specificity: u32,
    media: Vec<String>,
    value: String,
    important: bool,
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
    pub(super) fn rules(&mut self, element: ElementRef<'_>) -> Vec<FontRule> {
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

fn collect(
    source: &str,
    media: &mut Vec<String>,
    out: &mut Vec<FontRule>,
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
        let sizes = css_rules::declarations(&rule.body)
            .into_iter()
            .filter(|(name, value, _)| name.eq_ignore_ascii_case("font-size") && value.len() <= 128)
            .collect::<Vec<_>>();
        if sizes.is_empty() {
            continue;
        }
        for selector in css_rules::selectors(&rule.prelude) {
            if selector.len() > 4096 || Selector::parse(&selector).is_err() {
                continue;
            }
            let selector_cost = selector.len() + media.iter().map(String::len).sum::<usize>() + 128;
            for (_, value, important) in &sizes {
                if *remaining == 0 {
                    return;
                }
                let cost = value.len() + selector_cost;
                if cost <= *bytes {
                    out.push(FontRule {
                        specificity: css::specificity(&selector),
                        selector: selector.clone(),
                        media: media.clone(),
                        value: value.clone(),
                        important: *important,
                    });
                    *remaining -= 1;
                    *bytes -= cost;
                }
            }
        }
    }
}
