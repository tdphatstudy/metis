//! Tokenized rule boundaries and the supported width-based screen media queries.
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, Delimiter, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, ToCss, Token,
};
pub struct Rule {
    pub prelude: String,
    pub body: String,
    /// A grouping at-rule (`@media`, `@container`, `@supports`, `@layer`) whose
    /// body holds more rules and applies when `prelude` is true.
    pub media: bool,
    /// `@layer`: the body loses to unlayered rules regardless of specificity.
    pub layer: bool,
}
/// Properties a page can feature-test that a terminal renderer honours or can
/// sensibly claim: anything else (including unknown names) is unsupported.
const SUPPORTED_PROPERTIES: &[&str] = &[
    "display",
    "position",
    "color",
    "background",
    "background-color",
    "width",
    "height",
    "min-width",
    "max-width",
    "margin",
    "padding",
    "gap",
    "row-gap",
    "column-gap",
    "flex",
    "flex-direction",
    "flex-wrap",
    "flex-grow",
    "flex-shrink",
    "flex-basis",
    "align-items",
    "justify-content",
    "align-self",
    "order",
    "grid-template-columns",
    "grid-template-areas",
    "grid-template",
    "grid-area",
    "grid-column",
    "font-weight",
    "font-family",
    "box-sizing",
    "visibility",
    "white-space",
    "list-style",
    "overflow",
    "opacity",
    "text-align",
    "float",
    "border",
    "border-radius",
    "aspect-ratio",
    "inset",
    "top",
    "bottom",
    "left",
    "right",
    "z-index",
    "text-decoration",
    "transform",
    "content",
    "-webkit-mask-image",
    "mask-image",
    "-webkit-box-orient",
    "line-clamp",
];
/// Evaluates an `@supports` condition: `not`, `and`, `or`, parentheses,
/// `(property: value)` tests against the list above, and `selector(...)`.
fn supports(condition: &str) -> bool {
    fn split<'a>(text: &'a str, word: &str) -> Option<Vec<&'a str>> {
        let (mut depth, mut start, mut parts) = (0usize, 0usize, Vec::new());
        let bytes = text.as_bytes();
        let pattern = format!(" {word} ");
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                _ if depth == 0 && text[i..].starts_with(&pattern) => {
                    parts.push(&text[start..i]);
                    start = i + pattern.len();
                    i = start;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        parts.push(&text[start..]);
        (parts.len() > 1).then_some(parts)
    }
    fn eval(text: &str, depth: usize) -> bool {
        let text = text.trim();
        if depth > 8 || text.is_empty() {
            return false;
        }
        if let Some(rest) = text
            .strip_prefix("not ")
            .or_else(|| text.strip_prefix("not("))
        {
            let rest = if text.starts_with("not(") {
                &text[3..]
            } else {
                rest
            };
            return !eval(rest, depth + 1);
        }
        if let Some(parts) = split(text, "or") {
            return parts.iter().any(|p| eval(p, depth + 1));
        }
        if let Some(parts) = split(text, "and") {
            return parts.iter().all(|p| eval(p, depth + 1));
        }
        if text.starts_with("selector(") {
            return true;
        }
        let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) else {
            return false;
        };
        match inner.split_once(':') {
            Some((name, _)) if !inner.trim_start().starts_with('(') => {
                SUPPORTED_PROPERTIES.contains(&name.trim().to_ascii_lowercase().as_str())
            }
            _ => eval(inner, depth + 1),
        }
    }
    eval(condition, 0)
}
fn source(input: &mut Parser<'_>) -> String {
    let start = input.position();
    while input.next_including_whitespace_and_comments().is_ok() {}
    input.slice_from(start).to_owned()
}
struct Rules;
impl<'i> AtRuleParser<'i> for Rules {
    type Prelude = (String, bool);
    type AtRule = Rule;
    type Error = ();
    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
    ) -> Result<(String, bool), ParseError<()>> {
        if name.eq_ignore_ascii_case("supports") {
            let text = source(input);
            return if supports(&text) {
                Ok((String::new(), false))
            } else {
                Err(ParseError::custom(()))
            };
        }
        if name.eq_ignore_ascii_case("layer") {
            // `@layer a, b;` only orders layers and has no block to parse.
            let _ = source(input);
            return Ok((String::new(), true));
        }
        if name.eq_ignore_ascii_case("container") {
            // A size container is approximated by the viewport, which is what
            // the page-wide wrapper that sites query is in practice. The
            // optional container name only selects which box to measure.
            let text = source(input);
            let text = text.trim();
            let condition = text.find('(').map_or("", |at| &text[at..]);
            let raw_name = &text[..text.len() - condition.len()];
            let name = raw_name.trim();
            // `style(...)` and `scroll-state(...)` are functions, not names.
            let function = !raw_name.is_empty() && !raw_name.ends_with(char::is_whitespace);
            if condition.is_empty()
                || function
                || name.eq_ignore_ascii_case("not")
                || name.contains(' ')
            {
                return Err(ParseError::custom(()));
            }
            return Ok((condition.to_owned(), false));
        }
        if !name.eq_ignore_ascii_case("media") {
            return Err(ParseError::custom(()));
        }
        Ok((source(input), false))
    }
    fn parse_block(
        &mut self,
        (prelude, layer): (String, bool),
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<Rule, ParseError<()>> {
        Ok(Rule {
            prelude,
            body: source(input),
            media: true,
            layer,
        })
    }
}
impl<'i> QualifiedRuleParser<'i> for Rules {
    type Prelude = String;
    type QualifiedRule = Rule;
    type Error = ();
    fn parse_prelude(&mut self, input: &mut Parser<'i>) -> Result<String, ParseError<()>> {
        Ok(source(input))
    }
    fn parse_block(
        &mut self,
        prelude: String,
        _: &ParserState,
        input: &mut Parser<'i>,
    ) -> Result<Rule, ParseError<()>> {
        Ok(Rule {
            prelude,
            body: source(input),
            media: false,
            layer: false,
        })
    }
}
pub fn rules(text: &str) -> Vec<Rule> {
    let mut input = Parser::new(text);
    StyleSheetParser::new(&mut input, &mut Rules)
        .take(100_000)
        .filter_map(Result::ok)
        .collect()
}
pub fn selectors(text: &str) -> Vec<String> {
    Parser::new(text)
        .parse_comma_separated(|p| Ok::<_, ParseError<()>>(source(p)))
        .unwrap_or_default()
}
fn tokens(input: &mut Parser<'_>, depth: usize) -> Result<String, ParseError<()>> {
    if depth >= 16 {
        return Err(ParseError::custom(()));
    }
    let mut output = String::new();
    while let Ok(token) = input.next_including_whitespace_and_comments() {
        let token = token.clone();
        if matches!(token, Token::BadString(_) | Token::BadUrl(_)) {
            return Err(ParseError::custom(()));
        }
        let close = match &token {
            Token::Function(_) | Token::ParenthesisBlock => Some(')'),
            Token::SquareBracketBlock => Some(']'),
            Token::CurlyBracketBlock => Some('}'),
            _ => None,
        };
        if matches!(token, Token::Comment(_)) {
            output.push(' ');
        } else {
            token
                .to_css(&mut output)
                .map_err(|_| ParseError::custom(()))?;
        }
        if let Some(close) = close {
            output.push_str(&input.parse_nested_block(|p| tokens(p, depth + 1))?);
            output.push(close);
        }
        if output.len() > 4096 {
            return Err(ParseError::custom(()));
        }
    }
    Ok(output)
}
pub fn value(text: &str) -> Option<String> {
    tokens(&mut Parser::new(text), 0)
        .ok()
        .map(|value| value.trim().to_owned())
}
type Declaration = (String, String, bool);
struct Declarations;
impl<'i> DeclarationParser<'i> for Declarations {
    type Declaration = Declaration;
    type Error = ();
    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        input: &mut Parser<'i>,
        _: &ParserState,
    ) -> Result<Declaration, ParseError<()>> {
        if name.len() > 128 {
            return Err(ParseError::custom(()));
        }
        let value = input.parse_until_before(Delimiter::Bang, |p| tokens(p, 0))?;
        let important = input.try_parse(cssparser::parse_important).is_ok();
        Ok((name.to_string(), value.trim().to_owned(), important))
    }
}
impl<'i> AtRuleParser<'i> for Declarations {
    type Prelude = ();
    type AtRule = Declaration;
    type Error = ();
}
impl<'i> QualifiedRuleParser<'i> for Declarations {
    type Prelude = ();
    type QualifiedRule = Declaration;
    type Error = ();
}
impl<'i> RuleBodyItemParser<'i, Declaration, ()> for Declarations {
    fn parse_declarations(&self) -> bool {
        true
    }
    fn parse_qualified(&self) -> bool {
        false
    }
}
pub fn declarations(text: &str) -> Vec<Declaration> {
    RuleBodyParser::new(&mut Parser::new(text), &mut Declarations)
        .take(512)
        .filter_map(Result::ok)
        .collect()
}
/// CSS pixels a terminal column stands for when evaluating media queries and
/// `innerWidth`. 10 makes a 90-column terminal a 900 px desktop viewport, so
/// sites do not drop their navigation as soon as a window is not very wide.
/// `runtime/media_queries.js` uses the same number.
pub const VIEWPORT_PX_PER_COLUMN: f32 = 10.0;
pub fn media(text: &str, columns: usize) -> bool {
    if text.trim().is_empty() {
        return true;
    }
    let mut input = Parser::new(text);
    input
        .parse_comma_separated_ignoring_errors(|input| query(input, columns))
        .into_iter()
        .any(|m| m)
}
fn query<'i>(input: &mut Parser<'i>, columns: usize) -> Result<bool, ParseError<()>> {
    let mut negate = false;
    let mut matched = true;
    if let Ok(kind) = input.try_parse(|p| p.expect_ident_cloned()) {
        let kind = if kind.eq_ignore_ascii_case("not") || kind.eq_ignore_ascii_case("only") {
            negate = kind.eq_ignore_ascii_case("not");
            input.expect_ident_cloned()?
        } else {
            kind
        };
        if kind.eq_ignore_ascii_case("print") {
            matched = false;
        } else if !kind.eq_ignore_ascii_case("screen") && !kind.eq_ignore_ascii_case("all") {
            return Err(ParseError::custom(()));
        }
        if input.is_exhausted() {
            return Ok(matched != negate);
        }
        input.expect_ident_matching("and")?;
    }
    loop {
        input.expect_parenthesis_block()?;
        let condition = input.parse_nested_block(|p| {
            let name = p.expect_ident_cloned()?;
            p.expect_colon()?;
            if name.eq_ignore_ascii_case("forced-colors") {
                let value = p.expect_ident_cloned()?;
                p.expect_exhausted()?;
                return if value.eq_ignore_ascii_case("none") {
                    Ok(true)
                } else if value.eq_ignore_ascii_case("active") {
                    Ok(false)
                } else {
                    Err(ParseError::custom(()))
                };
            }
            let pixels = match p.next()?.clone() {
                Token::Dimension { value, unit, .. } if unit.eq_ignore_ascii_case("px") => value,
                // A media-query em is the browser's initial 16px; a `ch` is one terminal column.
                Token::Dimension { value, unit, .. }
                    if ["em", "rem"].iter().any(|u| unit.eq_ignore_ascii_case(u)) =>
                {
                    value * 16.
                }
                Token::Dimension { value, unit, .. } if unit.eq_ignore_ascii_case("ch") => {
                    value * VIEWPORT_PX_PER_COLUMN
                }
                Token::Number { value: 0., .. } => 0.,
                _ => return Err(ParseError::custom(())),
            };
            if !pixels.is_finite() || pixels < 0. {
                return Err(ParseError::custom(()));
            }
            let width = columns.clamp(10, 240) as f32 * VIEWPORT_PX_PER_COLUMN;
            if name.eq_ignore_ascii_case("min-width") {
                Ok(width >= pixels)
            } else if name.eq_ignore_ascii_case("max-width") {
                Ok(width <= pixels)
            } else if name.eq_ignore_ascii_case("width") {
                Ok((width - pixels).abs() < 0.01)
            } else {
                Err(ParseError::custom(()))
            }
        })?;
        matched &= condition;
        if input.is_exhausted() {
            return Ok(matched != negate);
        }
        input.expect_ident_matching("and")?;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen_width_queries_and_unknown_features() {
        for text in [
            "screen",
            "all",
            "not print",
            "screen and (min-width: 640px)",
            "(width:64ch)",
            "print, (max-width:800px)",
            "(unknown: 1px), screen",
        ] {
            assert!(media(text, 64), "{text}");
        }
        for text in [
            "print",
            "not screen",
            "(min-width:641px)",
            "(max-width:63ch)",
            "not screen and (unknown:1px)",
            "(min-width:0px) or (max-width:900px)",
        ] {
            assert!(!media(text, 64), "{text}");
        }
    }
    #[test]
    fn tokenized_declarations_preserve_strings_and_ignore_comments() {
        let values=declarations("/*lead*/color:/*tone*/red!important; --Accent:'A;B}'; background:rgb(1, 2, 3); bogus:{a;b}; font-weight:bold");
        assert_eq!(values[0], ("color".into(), "red".into(), true));
        assert_eq!(values[1].0, "--Accent");
        assert!(values[1].1.contains("A;B}"));
        assert_eq!(values.last().unwrap().0, "font-weight");
        assert_eq!(selectors(":is(.a,.b), p").len(), 2);
    }
    #[test]
    fn braces_in_strings_and_unknown_at_rules_do_not_leak_rules() {
        let items=rules("@scope(.a){p{color:red}} @media screen{p{color:blue}} a[data-text='}']{color:green} @font-face{font-family:'{';src:url(x)} b{font-weight:bold}");
        assert_eq!(items.len(), 3);
        assert!(items[0].media);
        assert_eq!(items[1].prelude.trim(), "a[data-text='}']");
        assert_eq!(items[2].prelude.trim(), "b");
    }
}

#[cfg(test)]
mod viewport_scale_tests {
    #[test]
    fn container_queries_apply_by_viewport_width_and_ignore_unsupported_forms() {
        let css = "@container app-header (min-width: 1200px){.nav{display:flex}}\n\
                   @container (max-width: 500px){.narrow{color:red}}\n\
                   @container style(--x: 1){.s{color:blue}}\n\
                   @container not (min-width: 1px){.n{color:blue}}";
        let rules = super::rules(css);
        assert_eq!(rules.len(), 2);
        assert!(rules.iter().all(|r| r.media));
        assert!(super::media(&rules[0].prelude, 120));
        assert!(!super::media(&rules[0].prelude, 119));
        assert!(super::media(&rules[1].prelude, 50));
        assert!(!super::media(&rules[1].prelude, 51));
    }
    #[test]
    fn script_and_stylesheet_media_queries_share_one_pixel_scale() {
        let script = include_str!("runtime/media_queries.js");
        let scale = super::VIEWPORT_PX_PER_COLUMN as usize;
        assert_eq!(script.matches(&format!("columns*{scale}")).count(), 3);
        assert!(!script.contains("columns*8"));
        assert!(super::media("(min-width: 900px)", 90));
        assert!(!super::media("(min-width: 900px)", 89));
    }
}
