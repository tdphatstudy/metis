//! `<svg>` written in the page itself, turned into a file that the picture decoder can draw.
use crate::css::{Length, Style};
use ego_tree::NodeRef;
use scraper::{ElementRef, Node};
use std::collections::HashMap;

/// What the address of such a drawing starts with. It names no file and loads nothing.
pub const DRAWING: &str = "data:image/svg+xml;drawing,";
/// What a drawing without a name is listed as.
pub const UNNAMED: &str = "Drawing";
/// Most bytes of one drawing, and of all drawings of a page.
const LARGEST: usize = 48 * 1024;
pub(super) const ALL: usize = 256 * 1024;
const MOST_NODES: usize = 2000;
const DEEPEST: usize = 32;

/// Whether an `<svg>` is large enough to be recognised in cells: a logo or an illustration, and
/// not one of the icons beside the words of a page. Its size has to be known.
pub(super) fn worth_drawing(css: &Style) -> bool {
    let cells = |side: Option<Option<Length>>| match side.flatten() {
        Some(Length::Cells(n)) => Some(n as f32),
        _ => None,
    };
    let (wide, high) = (cells(css.picture.width), cells(css.picture.height));
    let (wide, high) = match (wide, high, css.picture.ratio) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some(ratio)) => (w, w / ratio),
        (None, Some(h), Some(ratio)) => (h * ratio, h),
        _ => return false,
    };
    // Tenths of pixels: 60 by 24, or 40 on both sides.
    wide >= 6.0 && high >= 2.4 || wide >= 4.0 && high >= 4.0
}

/// Parts of drawings that others refer to, by their id.
pub(super) type Parts = HashMap<String, ego_tree::NodeId>;
pub(super) fn parts(element: ElementRef<'_>) -> Parts {
    let mut parts = Parts::new();
    for svg in element
        .tree()
        .root()
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter(|element| element.value().name() == "svg")
    {
        for part in svg.descendants().filter_map(ElementRef::wrap) {
            if let Some(id) = part.value().id().filter(|_| parts.len() < 4096) {
                parts.entry(id.to_owned()).or_insert(part.id());
            }
        }
    }
    parts
}

struct Writer<'a, S> {
    out: String,
    nodes: usize,
    style: S,
    parts: &'a Parts,
    /// Parts from elsewhere in the page that were copied, and those still to copy.
    copied: Vec<String>,
    own: std::collections::HashSet<String>,
}

/// The drawing as an address, or `None` when it has words or pictures in it (the page's text
/// says more than shapes without them), when it is too large, or when it shows nothing.
pub(super) fn address(
    svg: ElementRef<'_>,
    css: &Style,
    parts: &Parts,
    style: impl Fn(ElementRef<'_>, &Style) -> Box<Style>,
) -> Option<String> {
    let mut writer = Writer {
        out: String::from("<svg xmlns=\"http://www.w3.org/2000/svg\""),
        nodes: 0,
        style,
        parts,
        copied: Vec::new(),
        own: svg
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter_map(|element| element.value().id().map(str::to_owned))
            .take(4096)
            .collect(),
    };
    let color = css
        .color
        .as_deref()
        .and_then(crate::colors::rgb)
        .unwrap_or((0, 0, 0));
    writer.out += &format!(" color=\"#{:02x}{:02x}{:02x}\"", color.0, color.1, color.2);
    writer.attributes(svg, css, true)?;
    writer.out.push('>');
    for child in svg.children() {
        writer.node(child, css, 0)?;
    }
    // Copied parts can refer to more of them, so the list may grow on the way.
    let mut next = 0;
    while let Some(id) = writer.copied.get(next).cloned() {
        next += 1;
        let part = svg
            .tree()
            .get(*writer.parts.get(&id)?)
            .and_then(ElementRef::wrap)?;
        writer.out += "<defs>";
        writer.node(*part, css, 0)?;
        writer.out += "</defs>";
    }
    writer.out += "</svg>";
    let mut address = String::with_capacity(DRAWING.len() + writer.out.len());
    address += DRAWING;
    for c in writer.out.chars() {
        match c {
            '%' => address += "%25",
            '#' => address += "%23",
            c if c.is_control() => address.push(' '),
            c => address.push(c),
        }
    }
    (address.len() <= LARGEST).then_some(address)
}

impl<S: Fn(ElementRef<'_>, &Style) -> Box<Style>> Writer<'_, S> {
    fn node(&mut self, node: NodeRef<'_, Node>, parent: &Style, depth: usize) -> Option<()> {
        let Some(element) = ElementRef::wrap(node) else {
            return Some(());
        };
        self.nodes += 1;
        if self.nodes > MOST_NODES || depth > DEEPEST || self.out.len() > LARGEST {
            return None;
        }
        let name = match element.value().name() {
            name @ ("g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline"
            | "polygon" | "defs" | "use" | "symbol" | "clipPath" | "mask"
            | "linearGradient" | "radialGradient" | "stop" | "svg") => name,
            // A link inside a drawing is a group to the eye.
            "a" => "g",
            "text" | "image" | "foreignObject" | "foreignobject" => return None,
            _ => return Some(()),
        };
        let css = (self.style)(element, parent);
        let kept = matches!(
            name,
            "defs" | "symbol" | "clipPath" | "mask" | "linearGradient" | "radialGradient" | "stop"
        );
        if (css.hidden || css.invisible) && !kept {
            return Some(());
        }
        self.out.push('<');
        self.out += name;
        self.attributes(element, &css, false)?;
        self.out.push('>');
        for child in element.children() {
            self.node(child, &css, depth + 1)?;
        }
        self.out += "</";
        self.out += name;
        self.out.push('>');
        Some(())
    }

    fn attributes(&mut self, element: ElementRef<'_>, css: &Style, root: bool) -> Option<()> {
        let paints = css.paints.as_deref();
        let painted = |name: &str| match name {
            "fill" => paints.and_then(|paints| paints[0].as_deref()),
            "stroke" => paints.and_then(|paints| paints[1].as_deref()),
            _ => None,
        };
        for name in ["fill", "stroke"] {
            if let Some(value) = painted(name) {
                self.attribute(name, value);
            }
        }
        for (name, value) in element.value().attrs() {
            let known = matches!(
                name,
                "d" | "x"
                    | "y"
                    | "x1"
                    | "y1"
                    | "x2"
                    | "y2"
                    | "cx"
                    | "cy"
                    | "r"
                    | "rx"
                    | "ry"
                    | "fx"
                    | "fy"
                    | "width"
                    | "height"
                    | "points"
                    | "viewBox"
                    | "transform"
                    | "id"
                    | "offset"
                    | "opacity"
                    | "preserveAspectRatio"
                    | "gradientUnits"
                    | "gradientTransform"
                    | "spreadMethod"
                    | "clipPathUnits"
                    | "maskUnits"
                    | "maskContentUnits"
                    | "clip-path"
                    | "clip-rule"
                    | "mask"
                    | "fill"
                    | "stroke"
                    | "fill-rule"
                    | "fill-opacity"
                    | "stroke-width"
                    | "stroke-opacity"
                    | "stroke-linecap"
                    | "stroke-linejoin"
                    | "stroke-miterlimit"
                    | "stroke-dasharray"
                    | "stroke-dashoffset"
                    | "stop-color"
                    | "stop-opacity"
                    | "style"
            );
            // The box on the page is measured elsewhere; `100%` or `1em` means nothing here.
            let sized = root && matches!(name, "width" | "height" | "x" | "y" | "id");
            if known && !sized && painted(name).is_none() {
                self.attribute(name, value);
            }
        }
        if root && element.value().attr("viewBox").is_none() {
            // Without a view box the declared size is the coordinate system.
            let side = |name: &str| {
                let text = element.value().attr(name)?.trim().trim_end_matches("px");
                text.parse::<f32>()
                    .ok()
                    .filter(|n| (1.0..=16384.0).contains(n))
            };
            let (width, height) = side("width").zip(side("height"))?;
            self.attribute("viewBox", &format!("0 0 {width} {height}"));
        }
        if element.value().name() == "use" {
            // `xlink:href` has a namespace, which looking it up by name would miss.
            let id = element
                .value()
                .attrs()
                .find_map(|(name, value)| (name == "href").then_some(value))?
                .trim()
                .strip_prefix('#')?;
            if !self.own.contains(id) && !self.copied.iter().any(|copied| copied == id) {
                if self.copied.len() == 32 || !self.parts.contains_key(id) {
                    return None;
                }
                self.copied.push(id.to_owned());
            }
            self.attribute("href", &format!("#{id}"));
        }
        Some(())
    }

    fn attribute(&mut self, name: &str, value: &str) {
        self.out.push(' ');
        self.out += name;
        self.out += "=\"";
        for c in value.chars() {
            match c {
                '&' => self.out += "&amp;",
                '<' => self.out += "&lt;",
                '"' => self.out += "&quot;",
                c => self.out.push(c),
            }
        }
        self.out.push('"');
    }
}
