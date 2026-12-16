//! Matching exceptions to ordinary tree scoping. The caller supplies only
//! the host or slot at the immediate boundary, never an arbitrary ancestor.
use scraper::{ElementRef, Selector};

#[derive(Clone)]
pub(super) enum Boundary {
    Host,
    Inside(Selector, bool),
    Slotted(Selector),
    Part(String),
}

#[derive(Clone, Copy)]
pub(crate) enum Context<'a> {
    Host,
    Inside(ElementRef<'a>, bool),
    Slotted(ElementRef<'a>),
    Part(ElementRef<'a>),
}

fn selector(text: &str) -> Option<Selector> {
    Selector::parse(if text.is_empty() { "*" } else { text }).ok()
}

// Keep component arguments to one compound. In particular a descendant
// combinator in ::slotted() cannot match arbitrary light descendants.
fn compound(text: &str) -> Option<Selector> {
    let text = text.trim();
    if text.is_empty()
        || text.contains([',', '>', '+', '~', '(', ')'])
        || text.contains(char::is_whitespace)
    {
        return None;
    }
    selector(text)
}

impl Boundary {
    pub(super) fn parse(text: &str) -> Option<(Selector, Self)> {
        if let Some(rest) = text.strip_prefix(":host") {
            let (host, tail) = if let Some(args) = rest.strip_prefix('(') {
                let (argument, tail) = args.split_once(')')?;
                (compound(argument)?, tail)
            } else {
                (selector("*")?, rest)
            };
            if tail.is_empty() {
                return Some((host, Self::Host));
            }
            if !tail.starts_with(char::is_whitespace) && !tail.starts_with('>') {
                return None;
            }
            let tail = tail.trim();
            if let Some(child) = tail.strip_prefix('>') {
                return Some((compound(child)?, Self::Inside(host, true)));
            }
            return Some((selector(tail)?, Self::Inside(host, false)));
        }
        if let Some((left, arg)) = text.split_once("::slotted(") {
            if left.ends_with(char::is_whitespace) {
                return None;
            }
            return Some((
                compound(arg.strip_suffix(')')?)?,
                Self::Slotted(selector(left)?),
            ));
        }
        let (left, arg) = text.split_once("::part(")?;
        let name = arg.strip_suffix(')')?.trim();
        if left.ends_with(char::is_whitespace)
            || name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        {
            return None;
        }
        Some((selector(left)?, Self::Part(name.to_owned())))
    }

    // Normal outer declarations win over inner declarations. Important
    // declarations reverse encapsulation precedence, before layer ordering.
    pub(super) fn rank(
        &self,
        target: &Selector,
        element: ElementRef<'_>,
        context: Context<'_>,
    ) -> Option<u8> {
        match (self, context) {
            (Self::Host, Context::Host) if target.matches(&element) => Some(0),
            (Self::Inside(host, child), Context::Inside(owner, direct))
                if (!child || direct) && host.matches(&owner) && target.matches(&element) =>
            {
                Some(1)
            }
            (Self::Slotted(slot), Context::Slotted(owner))
                if slot.matches(&owner) && target.matches(&element) =>
            {
                Some(0)
            }
            (Self::Part(name), Context::Part(host))
                if element
                    .value()
                    .attr("part")
                    .is_some_and(|v| v.split_ascii_whitespace().any(|n| n == name))
                    && target.matches(&host) =>
            {
                Some(2)
            }
            _ => None,
        }
    }
}
