use super::*;

/// Carousel clones and `aria-hidden` copies of the sibling just before them: elements that exist
/// only so a slider can loop or a heading can be overlaid, and would print the same words twice.
pub(super) fn is_decorative_copy(element: ElementRef<'_>) -> bool {
    let cloned = element.value().attr("class").is_some_and(|class| {
        class.split_whitespace().any(|token| {
            matches!(
                token,
                "cloned" | "slick-cloned" | "swiper-slide-duplicate" | "carousel-clone"
            )
        })
    });
    if cloned {
        return true;
    }
    if element.value().attr("aria-hidden") != Some("true") {
        return false;
    }
    // Words and image descriptions, in order: what the element would show.
    let signature = |e: ElementRef<'_>| {
        let mut parts = vec![crate::html_tree::text(e)];
        for node in e.descendants().take(400) {
            if let Some(alt) = ElementRef::wrap(node).and_then(|d| d.value().attr("alt")) {
                parts.push(alt.to_string());
            }
        }
        parts
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let own = signature(element);
    if own.chars().count() < 12 {
        return false;
    }
    element
        .prev_siblings()
        .find_map(ElementRef::wrap)
        .is_some_and(|previous| signature(previous) == own)
}

/// A row of labels further down a card that is one big link (location, job type and salary
/// under the job title). The link's number is already beside the title, so the row can keep
/// its layout; as inline content its block children would each take a line.
pub(super) fn is_row_in_card(element: ElementRef<'_>) -> bool {
    let labels = element
        .children()
        .filter_map(ElementRef::wrap)
        .filter(|child| !crate::html_tree::text(*child).trim().is_empty())
        .take(2)
        .filter(|child| crate::engine::is_block_tag(child.value().name()))
        .count();
    labels == 2
        && element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|link| matches!(link.value().name(), "a" | "button"))
            .is_some_and(|link| {
                link.descendants()
                    .take_while(|node| node.id() != element.id())
                    .any(|node| {
                        node.value()
                            .as_text()
                            .is_some_and(|text| !text.trim().is_empty())
                    })
            })
}

/// An `aria-hidden` thumbnail link next to a normal link with the same `href` (a video card's
/// picture link beside its title link). The twin is the one a keyboard or screen reader reaches.
pub(super) fn has_visible_twin(element: ElementRef<'_>) -> bool {
    let Some(href) = element.value().attr("href") else {
        return false;
    };
    element
        .next_siblings()
        .chain(element.prev_siblings())
        .filter_map(ElementRef::wrap)
        .any(|sibling| {
            sibling.value().name() == "a"
                && sibling.value().attr("href") == Some(href)
                && sibling.value().attr("aria-hidden") != Some("true")
        })
}

/// A control with at most a short line of visible text (a chat launcher, "back to top"), as opposed
/// to a banner or panel. Subtrees marked `hidden` and non-rendered elements do not count.
pub(crate) fn is_launcher(element: ElementRef<'_>) -> bool {
    let mut letters = 0usize;
    let mut stack: Vec<ego_tree::NodeRef<'_, scraper::Node>> = element.children().collect();
    while let Some(node) = stack.pop() {
        match node.value() {
            scraper::Node::Text(text) => {
                letters += text.trim().chars().count();
                if letters > 80 {
                    return false;
                }
            }
            scraper::Node::Element(el)
                if el.attr("hidden").is_none()
                    && !matches!(el.name(), "script" | "style" | "template" | "noscript") =>
            {
                stack.extend(node.children());
            }
            _ => {}
        }
    }
    true
}

/// A positioned box parked outside the screen: an off-canvas drawer (`transform: translateX(100%)`)
/// or a skip-link style hide (`left: -9999px`). Scripts slide these in; a terminal has no screen
/// edge to slide them over, so printing them would put a hidden menu in the middle of the page.
pub(super) fn is_offscreen(values: &HashMap<String, String>) -> bool {
    let positioned = values
        .get("position")
        .is_some_and(|p| p == "fixed" || p == "absolute");
    if !positioned {
        return false;
    }
    let far = |value: &str| {
        let value = value.trim();
        if let Some(percent) = value.strip_suffix('%') {
            return percent.trim().parse::<f32>().is_ok_and(|n| n <= -100.0);
        }
        super::lengths::fixed_pixels(value).is_some_and(|n| n <= -1000.0)
    };
    if ["left", "top"]
        .iter()
        .any(|side| values.get(*side).is_some_and(|v| far(v)))
    {
        return true;
    }
    // A closed drawer waits beside the window by its own width.
    let pixels = |name: &str| {
        values
            .get(name)
            .and_then(|v| super::lengths::fixed_pixels(v))
    };
    let drawn_in = |side: &str, size: &str| {
        pixels(side)
            .zip(pixels(size))
            .is_some_and(|(offset, size)| size > 0.0 && offset <= -size)
    };
    if values.get("position").is_some_and(|p| p == "fixed")
        && [
            ("left", "width"),
            ("right", "width"),
            ("top", "height"),
            ("bottom", "height"),
        ]
        .into_iter()
        .any(|(side, size)| drawn_in(side, size))
    {
        return true;
    }
    // translateX(100%) / translate(-100%, 0) / translate3d(100%, 0, 0): a full-size shove either way.
    values.get("transform").is_some_and(|value| {
        let lower = value.to_ascii_lowercase();
        let Some(open) = lower.find("translate") else {
            return false;
        };
        let Some(args) = lower[open..]
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
        else {
            return false;
        };
        args.0.split(',').take(2).any(|first| {
            let first = first.trim();
            first
                .strip_suffix('%')
                .and_then(|n| n.trim().parse::<f32>().ok())
                .is_some_and(|n| n.abs() >= 100.0)
                || first
                    .strip_suffix("px")
                    .and_then(|n| n.trim().parse::<f32>().ok())
                    .is_some_and(|n| n.abs() >= 1000.0)
        })
    })
}

/// Where a script put a menu or a hint: its `style` attribute names a corner in pixels, with
/// `left` and `top`, a translation or both. Menu libraries work these out from the place of the
/// button that opens the menu.
pub(super) fn script_spot(
    values: &HashMap<String, String>,
    inline: Option<&str>,
) -> Option<(f32, f32)> {
    let position = values.get("position")?;
    if position != "fixed" && position != "absolute" {
        return None;
    }
    let inline = inline?.to_ascii_lowercase();
    if !["left", "top", "inset", "transform", "translate"]
        .iter()
        .any(|name| inline.contains(name))
    {
        return None;
    }
    let side = |name: &str| super::lengths::fixed_pixels(values.get(name)?);
    let (mut x, mut y) = (side("left")?, side("top")?);
    if let Some(moved) = values.get("transform").filter(|value| *value != "none") {
        let moved = moved.to_ascii_lowercase();
        let (function, rest) = moved.trim().split_once('(')?;
        let mut amounts = rest.split_once(')')?.0.split(',');
        let mut next = || super::lengths::fixed_pixels(amounts.next()?);
        match function.trim() {
            "translate" | "translate3d" => {
                x += next()?;
                y += next().unwrap_or(0.0);
            }
            "translatex" => x += next()?,
            "translatey" => y += next()?,
            _ => return None,
        }
    }
    // Beside the widest screen is where a page parks what it hides.
    let shown = (0.0..2400.0).contains(&x) && (0.0..1_000_000.0).contains(&y);
    (shown && (x > 0.0 || y > 0.0)).then_some((x, y))
}

/// Whether the first family of a `font-family` list is an icon font.
pub(super) fn icon_font(value: &str) -> bool {
    let first = value
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(['"', '\''])
        .to_ascii_lowercase();
    first.ends_with("icons")
        || first.ends_with("icon")
        || first.contains("material symbols")
        || first.contains("font awesome")
        || first.contains("fontawesome")
        || first.contains("glyphicon")
        || first.contains("symbols outlined")
}
