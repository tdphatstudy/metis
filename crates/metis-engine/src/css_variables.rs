//! Bounded custom-property computation. Inherited values are already substituted.
use cssparser::{ParseError, Parser, ToCss, Token};
use std::{
    cell::{Cell, RefCell},
    collections::{hash_map::DefaultHasher, BTreeMap, BTreeSet, HashMap},
    hash::{Hash, Hasher},
    sync::Arc,
};
pub type Computed = BTreeMap<String, Option<String>>;
const MAX_PROPERTIES: usize = 1024;
const MAX_VALUE: usize = 4096;
const MAX_DEPTH: usize = 16;
type Error = ParseError<()>;
fn invalid() -> Error {
    ParseError::custom(())
}
fn name(input: &mut Parser<'_>) -> Result<String, Error> {
    let name = input.expect_ident_cloned()?;
    if !name.starts_with("--") || name.len() <= 2 || name.len() > 128 {
        return Err(invalid());
    }
    Ok(name.to_string())
}
fn source(input: &mut Parser<'_>) -> String {
    let start = input.position();
    while input.next_including_whitespace_and_comments().is_ok() {}
    input.slice_from(start).to_owned()
}
fn close(token: &Token<'_>) -> Option<char> {
    match token {
        Token::Function(_) | Token::ParenthesisBlock => Some(')'),
        Token::SquareBracketBlock => Some(']'),
        Token::CurlyBracketBlock => Some('}'),
        _ => None,
    }
}
fn references(
    input: &mut Parser<'_>,
    depth: usize,
    output: &mut BTreeSet<String>,
) -> Result<(), Error> {
    if depth >= MAX_DEPTH {
        return Err(invalid());
    }
    while let Ok(token) = input.next_including_whitespace_and_comments() {
        let token = token.clone();
        if matches!(token, Token::BadString(_) | Token::BadUrl(_)) {
            return Err(invalid());
        }
        if let Token::Function(function) = &token {
            if function.eq_ignore_ascii_case("var") {
                input.parse_nested_block(|p| {
                    output.insert(name(p)?);
                    if !p.is_exhausted() {
                        p.expect_comma()?;
                        references(p, depth + 1, output)?;
                    }
                    Ok(())
                })?;
                continue;
            }
        }
        if close(&token).is_some() {
            input.parse_nested_block(|p| references(p, depth + 1, output))?;
        }
    }
    Ok(())
}
fn dependencies(value: &str) -> Result<BTreeSet<String>, Error> {
    if value.len() > MAX_VALUE {
        return Err(invalid());
    }
    let mut result = BTreeSet::new();
    references(&mut Parser::new(value), 0, &mut result)?;
    Ok(result)
}
fn cyclic(key: &str, graph: &BTreeMap<String, BTreeSet<String>>) -> bool {
    let mut pending: Vec<_> = graph.get(key).into_iter().flatten().collect();
    let mut seen = BTreeSet::new();
    while let Some(node) = pending.pop() {
        if node == key {
            return true;
        }
        if seen.insert(node) {
            pending.extend(graph.get(node).into_iter().flatten());
        }
    }
    false
}
fn substitute(
    input: &mut Parser<'_>,
    depth: usize,
    lookup: &mut impl FnMut(&str) -> Option<String>,
) -> Result<String, Error> {
    if depth >= MAX_DEPTH {
        return Err(invalid());
    }
    let mut output = String::new();
    while let Ok(token) = input.next_including_whitespace_and_comments() {
        let token = token.clone();
        if let Token::Function(function) = &token {
            if function.eq_ignore_ascii_case("var") {
                let replacement = input.parse_nested_block(|p| {
                    let key = name(p)?;
                    let fallback = if p.is_exhausted() {
                        None
                    } else {
                        p.expect_comma()?;
                        Some(source(p))
                    };
                    if let Some(value) = lookup(&key) {
                        Ok(value)
                    } else if let Some(value) = fallback {
                        substitute(&mut Parser::new(&value), depth + 1, lookup)
                    } else {
                        Err(invalid())
                    }
                })?;
                // Substitution inserts tokens, never joins `20` and `px` into a dimension.
                output.push_str("/**/");
                output.push_str(&replacement);
                output.push_str("/**/");
                if output.len() > MAX_VALUE {
                    return Err(invalid());
                }
                continue;
            }
        }
        token.to_css(&mut output).map_err(|_| invalid())?;
        if let Some(close) = close(&token) {
            output.push_str(&input.parse_nested_block(|p| substitute(p, depth + 1, lookup))?);
            output.push(close);
        }
        if output.len() > MAX_VALUE {
            return Err(invalid());
        }
    }
    Ok(output)
}
struct Resolver<'a> {
    own: &'a BTreeMap<String, String>,
    inherited: &'a Computed,
    cache: Computed,
    invalid: BTreeSet<String>,
}
impl Resolver<'_> {
    fn get(&mut self, key: &str) -> Option<String> {
        if let Some(value) = self.cache.get(key) {
            return value.clone();
        }
        let Some(raw) = self.own.get(key) else {
            return self.inherited.get(key).cloned().flatten();
        };
        let raw = raw.clone();
        // Cache invalid before recursion as an additional guard against dependency mistakes.
        self.cache.insert(key.into(), None);
        let value = if self.invalid.contains(key) || raw.eq_ignore_ascii_case("initial") {
            None
        } else if ["inherit", "unset", "revert", "revert-layer"]
            .iter()
            .any(|s| raw.eq_ignore_ascii_case(s))
        {
            self.inherited.get(key).cloned().flatten()
        } else {
            substitute(&mut Parser::new(&raw), 0, &mut |name| self.get(name)).ok()
        };
        self.cache.insert(key.into(), value.clone());
        value
    }
}
pub fn compute(inherited: &Computed, own: &BTreeMap<String, String>) -> Computed {
    // Too many custom properties invalidate this element's custom-property environment.
    // This deterministic limit avoids depending on map iteration or ignoring a child override.
    if inherited.len()
        + own
            .keys()
            .filter(|key| !inherited.contains_key(*key))
            .count()
        > MAX_PROPERTIES
    {
        return Computed::new();
    }
    let mut graph = BTreeMap::new();
    let mut invalid = BTreeSet::new();
    for (key, value) in own {
        match dependencies(value) {
            Ok(edges) => {
                graph.insert(key.clone(), edges);
            }
            Err(_) => {
                invalid.insert(key.clone());
            }
        }
    }
    for key in graph.keys() {
        if cyclic(key, &graph) {
            invalid.insert(key.clone());
        }
    }
    let mut resolver = Resolver {
        own,
        inherited,
        cache: Computed::new(),
        invalid,
    };
    let mut result = inherited.clone();
    for key in own.keys() {
        result.insert(key.clone(), resolver.get(key));
    }
    result
}
/// Tables kept for reuse.
const MAX_MEMO: usize = 2048;

/// A parent table, the declarations applied to it, and what came out.
#[derive(Clone)]
struct Entry {
    inherited: Arc<Computed>,
    own: Vec<(String, String)>,
    result: Arc<Computed>,
}

/// Utility stylesheets declare the same few dozen variables on every element, so most
/// elements compute a table that another one already has.
#[derive(Clone, Default)]
pub(crate) struct Memo(RefCell<HashMap<u64, Vec<Entry>>>, Cell<usize>);

impl Memo {
    /// What `compute` gives for `own` over `inherited`. `own` is sorted by name.
    pub(crate) fn compute(&self, inherited: &Arc<Computed>, own: &[(&str, &str)]) -> Arc<Computed> {
        let mut hasher = DefaultHasher::new();
        (Arc::as_ptr(inherited) as usize, own).hash(&mut hasher);
        let key = hasher.finish();
        // The entry holds its parent table, so an address cannot be reused while it is here.
        let found = self.0.borrow().get(&key).and_then(|entries| {
            entries
                .iter()
                .find(|entry| {
                    Arc::ptr_eq(&entry.inherited, inherited)
                        && entry
                            .own
                            .iter()
                            .map(|(name, value)| (name.as_str(), value.as_str()))
                            .eq(own.iter().copied())
                })
                .map(|entry| entry.result.clone())
        });
        if let Some(result) = found {
            return result;
        }
        let own: Vec<(String, String)> = own
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let computed = compute(inherited, &own.iter().cloned().collect());
        let result = if computed == **inherited {
            inherited.clone()
        } else {
            Arc::new(computed)
        };
        if self.1.get() < MAX_MEMO {
            self.1.set(self.1.get() + 1);
            self.0.borrow_mut().entry(key).or_default().push(Entry {
                inherited: inherited.clone(),
                own,
                result: result.clone(),
            });
        }
        result
    }
    #[cfg(test)]
    fn len(&self) -> usize {
        self.1.get()
    }
}

pub fn valid(value: &str) -> bool {
    dependencies(value).is_ok()
}
pub fn resolve(value: &str, variables: &Computed) -> Option<String> {
    dependencies(value).ok()?;
    substitute(&mut Parser::new(value), 0, &mut |key| {
        variables.get(key).cloned().flatten()
    })
    .ok()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn values(items: &[(&str, &str)]) -> BTreeMap<String, String> {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }
    #[test]
    fn cycles_include_unused_fallbacks_but_not_inherited_dependencies() {
        let parent = compute(
            &Computed::new(),
            &values(&[("--a", "red"), ("--b", "var(--a)")]),
        );
        let child = compute(
            &parent,
            &values(&[
                ("--a", "blue"),
                ("--x", "var(--b,var(--y))"),
                ("--y", "var(--x)"),
            ]),
        );
        assert!(resolve("var(--b)", &child).unwrap().contains("red"));
        assert_eq!(child.get("--x"), Some(&None));
        assert_eq!(child.get("--y"), Some(&None));
        assert!(resolve("var(--x,green)", &child).unwrap().contains("green"));
    }
    #[test]
    fn every_node_in_a_shared_dependency_cycle_is_invalid() {
        let vars = compute(
            &Computed::new(),
            &values(&[
                ("--a", "var(--b) var(--c)"),
                ("--b", "var(--a)"),
                ("--c", "var(--b,blue)"),
            ]),
        );
        assert!(vars.values().all(Option::is_none));
    }
    #[test]
    fn case_empty_values_nested_fallbacks_and_token_boundaries() {
        let vars = compute(
            &Computed::new(),
            &values(&[("--Accent", "RED"), ("--empty", ""), ("--n", "20")]),
        );
        assert!(resolve("var(--accent,var(--Accent))", &vars)
            .unwrap()
            .contains("RED"));
        assert!(!resolve("var(--empty,blue)", &vars)
            .unwrap()
            .contains("blue"));
        assert_eq!(resolve("var(--missing,)", &vars), Some("/**//**/".into()));
        assert_eq!(resolve("var(malformed)", &vars), None);
        assert_eq!(resolve("var(--Accent,var())", &vars), None);
        assert!(resolve("var(--n)px", &vars).unwrap().contains("/**/px"));
        assert_eq!(
            resolve("'var(--missing)'", &vars).unwrap(),
            "\"var(--missing)\""
        );
    }
    #[test]
    fn elements_that_compute_the_same_share_one_table() {
        let memo = Memo::default();
        let root = memo.compute(
            &Default::default(),
            &[("--gap", "2px"), ("--ink", "red"), ("--line", "var(--ink)")],
        );
        let reset: &[(&str, &str)] = &[("--x", "0"), ("--y", " ")];
        let child = memo.compute(&root, reset);
        assert!(!Arc::ptr_eq(&root, &child));
        assert_eq!(
            *child,
            compute(&root, &values(&[("--x", "0"), ("--y", " ")]))
        );
        // A sibling gets the same table, and a child that repeats it keeps its parent's.
        assert!(Arc::ptr_eq(&child, &memo.compute(&root, reset)));
        assert!(Arc::ptr_eq(&child, &memo.compute(&child, reset)));
        // The same declarations under another parent are another table.
        let other = memo.compute(&Default::default(), &[("--ink", "blue")]);
        let under_other = memo.compute(&other, reset);
        assert!(resolve("var(--ink)", &under_other)
            .unwrap()
            .contains("blue"));
        assert!(resolve("var(--line)", &child).unwrap().contains("red"));
        // Past its bound the memo still computes, without keeping anything.
        for step in 0..MAX_MEMO + 8 {
            let value = step.to_string();
            let table = memo.compute(&root, &[("--n", value.as_str())]);
            assert!(resolve("var(--n)", &table).unwrap().contains(&value));
        }
        assert_eq!(memo.len(), MAX_MEMO);
    }
    #[test]
    fn expansion_bombs_and_property_counts_are_bounded() {
        let mut own = values(&[("--a0", "abcd")]);
        for i in 1..20 {
            own.insert(
                format!("--a{i}"),
                format!("var(--a{}) var(--a{})", i - 1, i - 1),
            );
        }
        let vars = compute(&Computed::new(), &own);
        assert_eq!(vars.get("--a19"), Some(&None));
        for i in 0..1025 {
            own.insert(format!("--p{i}"), "red".into());
        }
        assert!(compute(&Computed::new(), &own).is_empty());
    }
}
