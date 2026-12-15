use scraper::{ElementRef, Selector};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Form {
    pub node_id: Option<usize>,
    pub action: String,
    pub method: String,
    pub supported: bool,
    pub fields: Vec<Field>,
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
}
impl Form {
    pub fn params(&self) -> Vec<(String, String)> {
        let mut submitted = false;
        self.fields
            .iter()
            .filter(|f| !f.disabled && !f.name.is_empty())
            .filter(|f| {
                if matches!(f.kind.as_str(), "checkbox" | "radio") {
                    return f.checked;
                }
                if matches!(f.kind.as_str(), "button" | "reset" | "file") {
                    return false;
                }
                if f.kind == "submit" {
                    if submitted {
                        return false;
                    }
                    submitted = true;
                }
                true
            })
            .map(|f| (f.name.clone(), f.value.clone()))
            .collect()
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
    pub fn missing_required(&self) -> bool {
        self.fields.iter().any(|f| {
            f.required
                && !f.disabled
                && !f.readonly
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
                    && !matches!(f.kind.as_str(), "submit" | "button" | "reset" | "file")
            })
            .map(|(i, _)| i)
            .collect()
    }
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
pub fn parse(element: ElementRef<'_>) -> Form {
    let clean = |s: &str| crate::engine::safe_text(s);
    let mut fields = Vec::new();
    for child in element
        .select(&Selector::parse("input,textarea,select,button").expect("static selector"))
        .filter(|node| crate::html_tree::active(*node))
        .take(256)
    {
        let e = child.value();
        let tag = e.name();
        let kind = if tag == "input" {
            e.attr("type").unwrap_or("text").to_ascii_lowercase()
        } else if tag == "button" {
            e.attr("type").unwrap_or("submit").into()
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
            let mut selected = false;
            for option in child
                .select(&Selector::parse("option").expect("static selector"))
                .filter(|node| crate::html_tree::active(*node))
                .filter(|o| o.value().attr("disabled").is_none())
                .take(256)
            {
                let label = crate::html_tree::text(option);
                let val = option.value().attr("value").unwrap_or(&label).to_owned();
                if options.is_empty() || (!selected && option.value().attr("selected").is_some()) {
                    value = val.clone();
                }
                selected |= option.value().attr("selected").is_some();
                options.push((clean(&val), clean(&label)));
            }
        }
        fields.push(Field {
            node_id: e.attr("data-metis-node-id").and_then(|v| v.parse().ok()),
            name: clean(e.attr("name").unwrap_or("")),
            label: clean(
                e.attr("aria-label")
                    .or_else(|| e.attr("placeholder"))
                    .or_else(|| e.attr("name"))
                    .unwrap_or(&kind),
            ),
            kind: kind.clone(),
            value: clean(&value),
            checked: e.attr("checked").is_some(),
            disabled: disabled(child),
            required: e.attr("required").is_some(),
            readonly: e.attr("readonly").is_some()
                && matches!(tag, "input" | "textarea")
                && !matches!(kind.as_str(), "checkbox" | "radio" | "hidden" | "file"),
            options,
        });
    }
    let method = element
        .value()
        .attr("method")
        .unwrap_or("get")
        .to_ascii_uppercase();
    let supported = matches!(method.as_str(), "GET" | "POST")
        && element
            .value()
            .attr("enctype")
            .is_none_or(|v| v.eq_ignore_ascii_case("application/x-www-form-urlencoded"));
    Form {
        node_id: element
            .value()
            .attr("data-metis-node-id")
            .and_then(|v| v.parse().ok()),
        action: clean(element.value().attr("action").unwrap_or("")),
        method,
        supported,
        fields,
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
        assert!(!form.missing_required());
        assert!(form.fields[2].readonly);
        assert!(!form.params().iter().any(|(name, _)| name == "disabled"));
        assert!(form.params().iter().any(|(name, _)| name == "legend"));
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
            form.params(),
            vec![
                ("csrf".into(), "token".into()),
                ("user".into(), "alice".into()),
                ("yes".into(), "on".into()),
                ("choice".into(), "b".into())
            ]
        );
    }
}
