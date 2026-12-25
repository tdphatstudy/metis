//! Bounded custom-property computation. Inherited values are already substituted.
use cssparser::{ParseError, Parser, ToCss, Token};
use std::{
    cell::{Cell, RefCell},
    collections::{hash_map::DefaultHasher, BTreeMap, BTreeSet, HashMap},
    hash::{Hash, Hasher},
    sync::Arc,
};
/// The variables an element sees: those it sets itself over those it inherits. Design systems
/// state thousands on the root, so a table refers to its parent's instead of copying it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Computed {
    own: BTreeMap<String, Option<String>>,
    inherited: Option<Arc<Computed>>,
    /// Distinct names in all layers, and how many layers there are below this one.
    len: usize,
    depth: usize,
}
impl Computed {
    pub fn get(&self, name: &str) -> Option<&Option<String>> {
        let mut table = self;
        loop {
            if let Some(value) = table.own.get(name) {
                return Some(value);
            }
            table = table.inherited.as_deref()?;
        }
    }
    /// Roughly the bytes this table adds to those it refers to.
    pub fn cost(&self) -> usize {
        self.own
            .iter()
            .map(|(name, value)| 80 + name.len() + value.as_ref().map_or(0, String::len))
            .sum()
    }
    #[cfg(test)]
    pub fn insert(&mut self, name: String, value: Option<String>) {
        self.len += usize::from(self.get(&name).is_none());
        self.own.insert(name, value);
    }
    /// `own` over `inherited`, folded into one table when lookups would have far to go.
    fn over(inherited: &Arc<Computed>, own: BTreeMap<String, Option<String>>, len: usize) -> Self {
        if inherited.depth < MAX_LAYERS {
            return Self {
                own,
                inherited: Some(inherited.clone()),
                len,
                depth: inherited.depth + 1,
            };
        }
        let mut all = own;
        let mut below = Some(inherited);
        while let Some(table) = below {
            for (name, value) in &table.own {
                if !all.contains_key(name) {
                    all.insert(name.clone(), value.clone());
                }
            }
            below = table.inherited.as_ref();
        }
        Self {
            own: all,
            inherited: None,
            len,
            depth: 0,
        }
    }
}
const MAX_PROPERTIES: usize = 4096;
const MAX_VALUE: usize = 4096;
/// Bytes of the values one element may compute for its own variables.
const MAX_TABLE: usize = 1024 * 1024;
const MAX_LAYERS: usize = 16;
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
/// The variables with those they refer to first, and the ones that refer to themselves,
/// directly or through others (Tarjan's strongly connected components, without recursion).
fn sorted(graph: &BTreeMap<String, BTreeSet<String>>) -> (Vec<&String>, BTreeSet<String>) {
    let names: Vec<&String> = graph.keys().collect();
    let numbers: HashMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(number, name)| (name.as_str(), number))
        .collect();
    let edges: Vec<Vec<usize>> = graph
        .values()
        .map(|uses| {
            uses.iter()
                .filter_map(|name| numbers.get(name.as_str()).copied())
                .collect()
        })
        .collect();
    const NEW: usize = usize::MAX;
    let (mut index, mut low) = (vec![NEW; names.len()], vec![0; names.len()]);
    let (mut open, mut on) = (Vec::new(), vec![false; names.len()]);
    let (mut order, mut cyclic) = (Vec::with_capacity(names.len()), BTreeSet::new());
    let mut next = 0;
    for start in 0..names.len() {
        if index[start] != NEW {
            continue;
        }
        let mut path = vec![(start, 0)];
        while let Some((node, edge)) = path.last_mut() {
            let node = *node;
            if *edge == 0 {
                (index[node], low[node]) = (next, next);
                next += 1;
                open.push(node);
                on[node] = true;
            }
            if let Some(&target) = edges[node].get(*edge) {
                *edge += 1;
                if index[target] == NEW {
                    path.push((target, 0));
                } else if on[target] {
                    low[node] = low[node].min(index[target]);
                }
                continue;
            }
            path.pop();
            if let Some((parent, _)) = path.last() {
                low[*parent] = low[*parent].min(low[node]);
            }
            if low[node] == index[node] {
                let from = open.iter().rposition(|&n| n == node).unwrap_or(0);
                let group = open.split_off(from);
                let looped = group.len() > 1 || edges[node].contains(&node);
                for member in group {
                    on[member] = false;
                    order.push(names[member]);
                    if looped {
                        cyclic.insert(names[member].clone());
                    }
                }
            }
        }
    }
    (order, cyclic)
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
    cache: BTreeMap<String, Option<String>>,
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
pub fn compute(inherited: &Arc<Computed>, own: &BTreeMap<String, String>) -> Computed {
    // Too many custom properties invalidate this element's custom-property environment.
    // This deterministic limit avoids depending on map iteration or ignoring a child override.
    let len = inherited.len
        + own
            .keys()
            .filter(|key| inherited.get(key).is_none())
            .count();
    if len > MAX_PROPERTIES {
        return Computed::default();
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
    let (order, cyclic) = sorted(&graph);
    invalid.extend(cyclic);
    let mut resolver = Resolver {
        own,
        inherited,
        cache: BTreeMap::new(),
        invalid,
    };
    // What a variable refers to comes before it, so none waits for a long chain of others.
    let mut size = 0;
    for key in order {
        size += resolver.get(key).map_or(0, |value| value.len());
        if size > MAX_TABLE {
            resolver.cache.insert(key.clone(), None);
        }
    }
    let result = own
        .keys()
        .map(|key| (key.clone(), resolver.get(key)))
        .collect();
    Computed::over(inherited, result, len)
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
        let same = own.iter().all(|(name, _)| {
            computed.get(name).is_some() && computed.get(name) == inherited.get(name)
        });
        let result = if same {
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
        let parent = Arc::new(compute(
            &Default::default(),
            &values(&[("--a", "red"), ("--b", "var(--a)")]),
        ));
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
            &Default::default(),
            &values(&[
                ("--a", "var(--b) var(--c)"),
                ("--b", "var(--a)"),
                ("--c", "var(--b,blue)"),
            ]),
        );
        assert!(vars.own.values().all(Option::is_none) && vars.own.len() == 3);
    }
    #[test]
    fn case_empty_values_nested_fallbacks_and_token_boundaries() {
        let vars = compute(
            &Default::default(),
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
        let vars = compute(&Default::default(), &own);
        assert_eq!(vars.get("--a19"), Some(&None));
        for i in 0..=MAX_PROPERTIES {
            own.insert(format!("--p{i}"), "red".into());
        }
        assert_eq!(compute(&Default::default(), &own), Computed::default());
    }
    #[test]
    fn a_design_system_with_thousands_of_variables_is_kept_once() {
        let own: BTreeMap<String, String> = (0..3000)
            .map(|i| (format!("--v{i}"), format!("{i}px")))
            .collect();
        let memo = Memo::default();
        let pairs: Vec<(&str, &str)> = own.iter().map(|(k, v)| (&**k, &**v)).collect();
        let root = memo.compute(&Default::default(), &pairs);
        assert_eq!(root.get("--v2999"), Some(&Some("2999px".into())));
        let mut table = root.clone();
        for depth in 0..100 {
            let value = format!("var(--v{depth})");
            table = memo.compute(&table, &[("--own", value.as_str())]);
            assert!(table.depth <= MAX_LAYERS);
            let seen = table.get("--own").unwrap().as_ref().unwrap();
            assert!(seen.contains(&format!("{depth}px")), "{seen}");
            assert_eq!(table.get("--v2999"), root.get("--v2999"));
            assert_eq!(table.len, root.len + 1);
        }
        assert!(memo.compute(&root, &[("--own", "1px")]).cost() < 200);
    }
    #[test]
    fn a_chain_of_references_longer_than_a_stack_is_followed() {
        let mut own: BTreeMap<String, String> = (1..MAX_PROPERTIES)
            .map(|i| (format!("--c{i}"), format!("var(--c{})", i - 1)))
            .collect();
        own.insert("--c0".into(), "red".into());
        let vars = compute(&Default::default(), &own);
        assert!(resolve("var(--c9)", &vars).unwrap().contains("red"));
        // The comments between tokens grow with each step until the value is too long.
        assert_eq!(vars.get("--c4095"), Some(&None));
        // Closed into a ring, none of them has a value.
        own.insert("--c0".into(), "var(--c4095)".into());
        let vars = compute(&Default::default(), &own);
        assert!(vars.own.values().all(Option::is_none));
    }
    #[test]
    fn values_too_large_together_are_dropped_not_kept() {
        let own: BTreeMap<String, String> = (0..1000)
            .map(|i| (format!("--v{i:04}"), "x".repeat(4000)))
            .collect();
        let vars = compute(&Default::default(), &own);
        assert!(vars.cost() <= MAX_TABLE + 1000 * 100);
        assert!(vars.get("--v0000").unwrap().is_some() && vars.get("--v0999") == Some(&None));
    }
}
