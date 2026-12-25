use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Form {
    pub node_id: Option<usize>,
    pub action: String,
    pub method: String,
    pub supported: bool,
    pub multipart: bool,
    pub fields: Vec<Field>,
    /// The page turned off the browser's own checks.
    pub novalidate: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    pub node_id: Option<usize>,
    pub name: String,
    pub label: String,
    pub kind: String,
    pub value: String,
    pub checked: bool,
    pub disabled: bool,
    pub required: bool,
    pub readonly: bool,
    pub options: Vec<(String, String)>,
    /// Where and how this button submits, when it differs from its form.
    pub form_action: Option<String>,
    pub form_method: Option<String>,
    /// The page shows its own list of choices when a reader enters the field.
    #[serde(default)]
    pub suggests: bool,
}
impl Field {
    pub fn standalone(&self) -> bool {
        self.node_id.is_some_and(|id| id != 0)
            && !self.disabled
            && !self.readonly
            && self.value.len() <= 8192
            && (matches!(
                self.kind.as_str(),
                "text"
                    | "search"
                    | "email"
                    | "tel"
                    | "url"
                    | "password"
                    | "number"
                    | "textarea"
                    | "checkbox"
                    | "radio"
            ) || self.kind == "select" && !self.options.is_empty())
    }
}
impl Form {
    pub fn upload_field(&self) -> Option<String> {
        self.multipart
            .then(|| {
                self.fields
                    .iter()
                    .find(|f| f.kind == "file" && !f.disabled && !f.name.is_empty())
                    .map(|f| f.name.clone())
            })
            .flatten()
    }
    /// What submitting with `button` sends. The other buttons of the form are left out.
    pub fn params(&self, button: Option<&Field>) -> Vec<(String, String)> {
        let mut params = Vec::new();
        for field in &self.fields {
            let chosen = button.is_some_and(|button| std::ptr::eq(button, field));
            let sent = match field.kind.as_str() {
                "checkbox" | "radio" => field.checked,
                "button" | "reset" | "file" => false,
                "submit" | "image" => chosen,
                _ => true,
            };
            if !sent || field.disabled {
                continue;
            }
            if field.kind == "image" {
                // The point that was clicked. A key press has none.
                let prefix = if field.name.is_empty() {
                    String::new()
                } else {
                    format!("{}.", field.name)
                };
                params.push((format!("{prefix}x"), "0".into()));
                params.push((format!("{prefix}y"), "0".into()));
            } else if !field.name.is_empty() {
                params.push((field.name.clone(), field.value.clone()));
            }
        }
        params
    }
    /// The buttons that submit this form, in page order.
    pub fn buttons(&self) -> impl Iterator<Item = &Field> {
        self.fields
            .iter()
            .filter(|f| !f.disabled && matches!(f.kind.as_str(), "submit" | "image"))
    }
    /// The button with this node, or the default one when none was chosen.
    pub fn button(&self, node: Option<usize>) -> Option<&Field> {
        match node {
            Some(node) => self.buttons().find(|f| f.node_id == Some(node)),
            None => self.buttons().next(),
        }
    }
    pub fn action_for<'a>(&'a self, button: Option<&'a Field>) -> &'a str {
        button
            .and_then(|button| button.form_action.as_deref())
            .unwrap_or(&self.action)
    }
    pub fn method_for<'a>(&'a self, button: Option<&'a Field>) -> &'a str {
        button
            .and_then(|button| button.form_method.as_deref())
            .unwrap_or(&self.method)
    }
    pub fn updates(&self) -> Vec<crate::protocol::FieldUpdate> {
        self.fields
            .iter()
            .filter_map(|f| {
                f.node_id.map(|target| crate::protocol::FieldUpdate {
                    target,
                    value: f.value.clone(),
                    checked: matches!(f.kind.as_str(), "checkbox" | "radio").then_some(f.checked),
                })
            })
            .collect()
    }
    /// The first field that a browser would not submit, and why.
    pub fn problem(&self) -> Option<(&Field, &'static str)> {
        if self.novalidate {
            return None;
        }
        if let Some(field) = self.missing_required() {
            return Some((field, "is required"));
        }
        self.fields
            .iter()
            .filter(|f| !f.disabled && !f.readonly && !f.value.is_empty())
            .find_map(|f| Some((f, malformed(&f.kind, &f.value)?)))
    }
    pub fn missing_required(&self) -> Option<&Field> {
        self.fields.iter().find(|f| {
            f.required
                && !f.disabled
                && !f.readonly
                && !(self.multipart && f.kind == "file")
                && f.kind != "hidden"
                && if f.kind == "radio" {
                    if f.name.is_empty() {
                        !f.checked
                    } else {
                        !self.fields.iter().any(|other| {
                            other.kind == "radio"
                                && other.name == f.name
                                && !other.disabled
                                && other.checked
                        })
                    }
                } else if f.kind == "checkbox" {
                    !f.checked
                } else {
                    f.value.is_empty()
                }
        })
    }
    pub fn visible(&self) -> Vec<usize> {
        self.fields
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                f.kind != "hidden"
                    && !f.disabled
                    && !matches!(
                        f.kind.as_str(),
                        "submit" | "image" | "button" | "reset" | "file"
                    )
            })
            .map(|(i, _)| i)
            .collect()
    }
}
/// Why a browser would refuse this value for this kind of field.
fn malformed(kind: &str, value: &str) -> Option<&'static str> {
    let bad = match kind {
        "email" => value.split_once('@').is_none_or(|(name, host)| {
            name.is_empty()
                || host.is_empty()
                || host.contains('@')
                || host.starts_with('.')
                || host.ends_with('.')
                || value.contains(char::is_whitespace)
        }),
        "url" => url::Url::parse(value.trim()).is_err(),
        "number" => !value.trim().parse::<f64>().is_ok_and(f64::is_finite),
        _ => false,
    };
    bad.then_some(match kind {
        "email" => "needs an email address",
        "url" => "needs a full address such as https://example.com",
        _ => "needs a number",
    })
}
fn disabled(control: ElementRef<'_>) -> bool {
    if control.value().attr("disabled").is_some() {
        return true;
    }
    control
        .ancestors()
        .filter_map(ElementRef::wrap)
        .any(|ancestor| {
            if ancestor.value().name() != "fieldset" || ancestor.value().attr("disabled").is_none()
            {
                return false;
            }
            let legend = ancestor
                .children()
                .filter_map(ElementRef::wrap)
                .find(|e| e.value().name() == "legend");
            !legend.is_some_and(|legend| control.ancestors().any(|a| a.id() == legend.id()))
        })
}
pub(crate) fn enabled_option(option: ElementRef<'_>) -> bool {
    option.attr("disabled").is_none()
        && !option
            .parent()
            .and_then(ElementRef::wrap)
            .is_some_and(|parent| {
                parent.value().name() == "optgroup" && parent.attr("disabled").is_some()
            })
}

/// Longest field name shown to the reader, in characters.
const LABEL_CHARS: usize = 120;

/// The visible text of a `<label>`, without the text of a control nested in it.
fn label_text(element: ElementRef<'_>) -> String {
    let mut out = String::new();
    let mut skipped = None;
    for edge in element.traverse() {
        match edge {
            ego_tree::iter::Edge::Open(node) if skipped.is_none() => {
                if let Some(text) = node.value().as_text() {
                    out.push_str(text);
                } else if node
                    .value()
                    .as_element()
                    .is_some_and(|e| matches!(e.name(), "select" | "textarea" | "script" | "style"))
                {
                    skipped = Some(node.id());
                }
            }
            ego_tree::iter::Edge::Close(node) if skipped == Some(node.id()) => skipped = None,
            _ => {}
        }
    }
    tidy(&out)
}

fn tidy(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches([':', '*'])
        .trim_end()
        .chars()
        .take(LABEL_CHARS)
        .collect()
}

/// The `<label for>` texts of one document, read once however many fields ask.
pub(crate) struct Labels(std::collections::HashMap<String, String>);

impl Labels {
    pub(crate) fn new(element: ElementRef<'_>) -> Self {
        let root = element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .last()
            .unwrap_or(element);
        let mut map = std::collections::HashMap::new();
        for label in root
            .descendants()
            .filter_map(ElementRef::wrap)
            .filter(|e| e.value().name() == "label" && crate::html_tree::active(*e))
        {
            if let Some(id) = label.value().attr("for") {
                let text = label_text(label);
                if !text.is_empty() {
                    map.entry(id.to_owned()).or_insert(text);
                }
            }
        }
        Self(map)
    }

    /// The words the page itself puts next to a control, if it has any.
    fn of(&self, control: ElementRef<'_>) -> Option<String> {
        let by_id = || control.value().attr("id").and_then(|id| self.0.get(id));
        let wrapping = || {
            control
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find(|e| e.value().name() == "label")
                .map(label_text)
                .filter(|text| !text.is_empty())
        };
        by_id().cloned().or_else(wrapping)
    }
}

/// The `<legend>` naming the group a checkbox or radio button belongs to.
fn group_name(control: ElementRef<'_>) -> Option<String> {
    control
        .ancestors()
        .filter_map(ElementRef::wrap)
        .find(|e| e.value().name() == "fieldset")?
        .children()
        .filter_map(ElementRef::wrap)
        .find(|e| e.value().name() == "legend")
        .map(label_text)
        .filter(|text| !text.is_empty())
}

fn field_label(control: ElementRef<'_>, kind: &str, labels: &Labels) -> String {
    let e = control.value();
    let attr = |name: &str| e.attr(name).map(tidy).filter(|text| !text.is_empty());
    let named = attr("aria-label")
        .or_else(|| labels.of(control))
        .or_else(|| attr("placeholder"))
        .or_else(|| attr("title"));
    if matches!(kind, "submit" | "image") {
        return attr("aria-label")
            .or_else(|| Some(tidy(&crate::html_tree::text(control))).filter(|t| !t.is_empty()))
            .or_else(|| attr(if kind == "image" { "alt" } else { "value" }))
            .or_else(|| attr("title"))
            .unwrap_or_else(|| "Submit".into());
    }
    if !matches!(kind, "checkbox" | "radio") {
        return named
            .or_else(|| attr("name"))
            .unwrap_or_else(|| kind.to_owned());
    }
    // Buttons of one group share a name, so only the value tells them apart.
    let named = named.unwrap_or_else(|| match (attr("name"), attr("value")) {
        (Some(name), Some(value)) => format!("{name}: {value}"),
        (name, value) => name.or(value).unwrap_or_else(|| kind.to_owned()),
    });
    match group_name(control) {
        Some(group) if group != named => format!("{group} › {named}"),
        _ => named,
    }
}

const MAX_ADDRESS: usize = 8192;

fn shorten(mut label: String) -> String {
    if let Some((end, _)) = label.char_indices().nth(1024) {
        label.truncate(end);
    }
    label
}

impl Field {
    /// Whether the broker accepts the field from the renderer.
    pub(crate) fn admissible(&self) -> bool {
        let fits = |text: &str, limit: usize| {
            text.len() <= limit
                && !text
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        };
        [&self.name, &self.label, &self.kind, &self.value]
            .into_iter()
            .all(|text| fits(text, 65_536))
            && self
                .form_action
                .as_ref()
                .is_none_or(|text| fits(text, MAX_ADDRESS))
            && self.options.len() <= 256
            && self
                .options
                .iter()
                .all(|(value, label)| fits(value, 8192) && fits(label, 8192))
    }
}

pub(crate) fn parse_field(child: ElementRef<'_>, labels: &Labels) -> Field {
    let clean = crate::engine::safe_text;
    let e = child.value();
    let tag = e.name();
    let kind = if tag == "input" {
        // A type no browser knows is a text field.
        e.attr("type")
            .filter(|kind| {
                kind.len() <= 32 && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .unwrap_or("text")
            .to_ascii_lowercase()
    } else if tag == "button" {
        // Anything but these two words submits.
        match e.attr("type").map(str::to_ascii_lowercase).as_deref() {
            Some("button") => "button".into(),
            Some("reset") => "reset".into(),
            _ => "submit".into(),
        }
    } else {
        tag.into()
    };
    let mut options = Vec::new();
    let mut value = if tag == "textarea" {
        child.text().collect()
    } else {
        e.attr("value")
            .unwrap_or(if matches!(kind.as_str(), "checkbox" | "radio") {
                "on"
            } else {
                ""
            })
            .into()
    };
    if tag == "select" {
        let allow_default = e.attr("multiple").is_none()
            && e.attr("data-metis-no-selection").is_none()
            && e.attr("size")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(1)
                <= 1;
        for option in child
            .select(&Selector::parse("option").expect("static selector"))
            .filter(|node| crate::html_tree::active(*node))
            .filter(|o| enabled_option(*o))
            .take(256)
        {
            let label = crate::html_tree::text(option);
            let text = label.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
            let val = option.value().attr("value").unwrap_or(&text).to_owned();
            let label = option.value().attr("label").unwrap_or(&text);
            if (allow_default && options.is_empty()) || option.value().attr("selected").is_some() {
                value = val.clone();
            }
            let label = clean(label).replace(['\n', '\t'], " ");
            options.push((clean(&val), shorten(label)));
        }
    }
    Field {
        node_id: e.attr("data-metis-node-id").and_then(|v| v.parse().ok()),
        name: clean(e.attr("name").unwrap_or("")),
        label: shorten(clean(&field_label(child, &kind, labels))),
        kind: kind.clone(),
        value: clean(&value),
        checked: e.attr("checked").is_some(),
        disabled: disabled(child),
        required: e.attr("required").is_some(),
        readonly: e.attr("readonly").is_some()
            && matches!(tag, "input" | "textarea")
            && !matches!(kind.as_str(), "checkbox" | "radio" | "hidden" | "file"),
        options,
        form_action: e.attr("formaction").map(clean),
        form_method: e
            .attr("formmethod")
            .map(str::to_ascii_uppercase)
            .filter(|method| matches!(method.as_str(), "GET" | "POST" | "DIALOG")),
        suggests: matches!(tag, "input" | "textarea")
            && (e.attr("role") == Some("combobox")
                || e.attr("aria-haspopup") == Some("listbox")
                || matches!(e.attr("aria-autocomplete"), Some("list" | "both"))),
    }
}
pub fn parse(element: ElementRef<'_>) -> Form {
    parse_with(element, &Labels::new(element))
}
pub(crate) fn parse_with(element: ElementRef<'_>, labels: &Labels) -> Form {
    let clean = |s: &str| crate::engine::safe_text(s);
    let mut complete = true;
    let fields: Vec<Field> = element
        .select(&Selector::parse("input,textarea,select,button").expect("static selector"))
        .filter(|node| crate::html_tree::active(*node))
        .take(256)
        .map(|field| parse_field(field, labels))
        .map(|mut field| {
            // Hidden state can exceed what the broker takes. Show the page without
            // it, and never send a shortened value.
            if !field.admissible() {
                complete = false;
                field.name.clear();
                field.value.clear();
                field.options.clear();
                field.form_action = None;
            }
            field
        })
        .collect();
    let action = clean(element.value().attr("action").unwrap_or("")).replace(['\n', '\t'], "");
    complete &= action.len() <= MAX_ADDRESS;
    let method = match element.value().attr("method") {
        Some(method) if method.eq_ignore_ascii_case("post") => "POST",
        Some(method) if method.eq_ignore_ascii_case("dialog") => "DIALOG",
        // As in every browser, an unknown method means GET.
        _ => "GET",
    }
    .to_owned();
    let multipart = element
        .value()
        .attr("enctype")
        .is_some_and(|v| v.eq_ignore_ascii_case("multipart/form-data"));
    let supported = if multipart {
        method == "POST"
            && fields
                .iter()
                .filter(|f| f.kind == "file" && !f.disabled && !f.name.is_empty())
                .count()
                == 1
    } else {
        matches!(method.as_str(), "GET" | "POST" | "DIALOG")
            && element
                .value()
                .attr("enctype")
                .is_none_or(|v| v.eq_ignore_ascii_case("application/x-www-form-urlencoded"))
    };
    Form {
        node_id: element
            .value()
            .attr("data-metis-node-id")
            .and_then(|v| v.parse().ok()),
        action: if action.len() <= MAX_ADDRESS {
            action
        } else {
            String::new()
        },
        method,
        supported: supported && complete,
        multipart,
        fields,
        novalidate: element.value().attr("novalidate").is_some(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fieldset_readonly_and_required_radio_group() {
        let html=scraper::Html::parse_document("<form><fieldset disabled><legend><input name=legend value=keep></legend><input name=disabled value=omit></fieldset><input readonly name=readonly value=keep><input type=radio name=choice required><input type=radio name=choice checked></form>");
        let form = parse(
            html.select(&Selector::parse("form").unwrap())
                .next()
                .unwrap(),
        );
        assert!(form.missing_required().is_none());
        assert!(form.fields[2].readonly);
        assert!(!form.params(None).iter().any(|(name, _)| name == "disabled"));
        assert!(form.params(None).iter().any(|(name, _)| name == "legend"));
    }
    fn labels_of(html: &str) -> Vec<String> {
        let html = scraper::Html::parse_document(html);
        let form = parse(
            html.select(&Selector::parse("form").unwrap())
                .next()
                .unwrap(),
        );
        form.fields.into_iter().map(|f| f.label).collect()
    }
    #[test]
    fn fields_are_named_by_the_words_the_page_puts_next_to_them() {
        assert_eq!(
            labels_of("<label for=n>Customer name:</label><form><input id=n name=custname><fieldset><legend>Pizza Size</legend><label><input type=radio name=size value=s> Small </label><label><input type=radio name=size value=l> Large </label></fieldset><label>Color <select name=c><option>Red</select></label></form>"),
            ["Customer name", "Pizza Size › Small", "Pizza Size › Large", "Color"]
        );
        // Without a label the value still separates the buttons of a group.
        assert_eq!(
            labels_of("<form><input type=radio name=size value=s><input type=radio name=size value=l><input name=q placeholder=Search><input type=email></form>"),
            ["size: s", "size: l", "Search", "email"]
        );
        assert_eq!(
            labels_of(
                "<form><label for=x>Shown</label><input id=x aria-label=Spoken name=n></form>"
            ),
            ["Spoken"]
        );
    }
    #[test]
    fn successful_controls_preserve_csrf_and_skip_disabled() {
        let html=scraper::Html::parse_document("<form method=post><input type=hidden name=csrf value=token><input name=user value=alice><input disabled name=bad value=bad><input type=checkbox name=yes checked><input type=checkbox name=no><select name=choice><option value=a>A<option selected value=b>B</select></form>");
        let form = parse(
            html.select(&Selector::parse("form").unwrap())
                .next()
                .unwrap(),
        );
        assert_eq!(form.method, "POST");
        assert_eq!(
            form.params(None),
            vec![
                ("csrf".into(), "token".into()),
                ("user".into(), "alice".into()),
                ("yes".into(), "on".into()),
                ("choice".into(), "b".into())
            ]
        );
    }
    #[test]
    fn only_the_chosen_button_is_sent_and_it_may_redirect_the_form() {
        let html=scraper::Html::parse_document("<form action=/save><input name=q value=1><button name=do value=save data-metis-node-id=5>Save it</button><input type=submit name=do value=Delete formaction=/drop formmethod=post data-metis-node-id=6><input type=image name=pin alt=Map data-metis-node-id=7><button disabled name=do value=no>No</button><button type=button>Menu</button></form>");
        let form = parse(
            html.select(&Selector::parse("form").unwrap())
                .next()
                .unwrap(),
        );
        let labels: Vec<_> = form.buttons().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["Save it", "Delete", "Map"]);
        assert_eq!(form.visible().len(), 1);
        let sent = |node| {
            let button = form.button(node);
            let fields: Vec<String> = form
                .params(button)
                .into_iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            (
                fields.join("&"),
                form.method_for(button).to_owned(),
                form.action_for(button).to_owned(),
            )
        };
        let expect = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
        assert_eq!(sent(None), expect("q=1&do=save", "GET", "/save"));
        assert_eq!(sent(Some(6)), expect("q=1&do=Delete", "POST", "/drop"));
        assert_eq!(sent(Some(7)), expect("q=1&pin.x=0&pin.y=0", "GET", "/save"));
        assert!(form.button(Some(99)).is_none());
    }
    #[test]
    fn values_of_the_wrong_kind_are_named_unless_the_page_opts_out() {
        let check = |attributes: &str, field: &str| {
            let html = scraper::Html::parse_document(&format!("<form {attributes}>{field}</form>"));
            parse(
                html.select(&Selector::parse("form").unwrap())
                    .next()
                    .unwrap(),
            )
            .problem()
            .map(|(field, reason)| format!("{} {reason}", field.label))
        };
        for (field, problem) in [
            ("<input type=email name=m value='a@b.example'>", None),
            ("<input type=email name=m value=''>", None),
            (
                "<input type=email name=m value='a b@c'>",
                Some("m needs an email address"),
            ),
            (
                "<input type=email name=m value='nobody'>",
                Some("m needs an email address"),
            ),
            ("<input type=number name=n value='1.5'>", None),
            (
                "<input type=number name=n value='one'>",
                Some("n needs a number"),
            ),
            ("<input type=url name=u value='https://a.example'>", None),
            (
                "<input type=url name=u value='a.example'>",
                Some("u needs a full address such as https://example.com"),
            ),
            ("<input name=r required>", Some("r is required")),
            ("<input type=email name=m value=bad disabled>", None),
        ] {
            assert_eq!(check("", field).as_deref(), problem, "{field}");
            assert_eq!(check("novalidate", field), None, "{field}");
        }
    }
}
