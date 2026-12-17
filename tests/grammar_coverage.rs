//! Checks that every method and predicate of the vendored `Gremlin.g4` is
//! known to the parser.
//!
//! The test reads the alternatives of the method rules from the grammar,
//! finds the keyword that each alternative calls, and parses a call of it.
//! The call may have the wrong arguments, but it must never give an
//! "unknown method" error. A new upstream grammar with a new step makes
//! this test fail until `scripts/gen_table.py` regenerates the step table.

use std::collections::{BTreeMap, BTreeSet};

use degremlin::ErrorKind;

/// Returns the vendored grammar text.
fn grammar() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/upstream/Gremlin.g4");
    std::fs::read_to_string(path).expect("the vendored grammar is readable")
}

/// Returns the rules of `grammar`: the rule name and its body text.
fn rules(grammar: &str) -> BTreeMap<String, String> {
    let mut rules = BTreeMap::new();
    let mut current: Option<(String, String)> = None;
    for line in grammar.lines() {
        let trimmed = line.trim();
        let starts_rule = !line.starts_with(char::is_whitespace)
            && trimmed.chars().next().is_some_and(char::is_alphabetic)
            && !trimmed.contains(' ');
        if starts_rule {
            current = Some((trimmed.to_string(), String::new()));
        } else if let Some((name, body)) = current.as_mut() {
            if trimmed == ";" {
                rules.insert(name.clone(), std::mem::take(body));
                current = None;
            } else {
                body.push_str(trimmed);
                body.push('\n');
            }
        }
    }

    rules
}

/// Returns the keyword literals of the lexer, such as `K_OUT` → `out`.
fn keywords(grammar: &str) -> BTreeMap<String, String> {
    grammar
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": '")?;
            let literal = rest.strip_suffix("';")?;
            name.starts_with("K_")
                .then(|| (name.to_string(), literal.to_string()))
        })
        .collect()
}

/// Returns the names of the rules that `rule` lists as alternatives.
fn alternatives(rules: &BTreeMap<String, String>, rule: &str) -> Vec<String> {
    rules[rule]
        .split(|c: char| c.is_whitespace() || c == '|' || c == ':')
        .filter(|word| rules.contains_key(*word))
        .map(str::to_string)
        .collect()
}

/// Returns the method names that a rule calls: each keyword that comes
/// directly before `LPAREN`.
fn called_names(body: &str, keywords: &BTreeMap<String, String>) -> BTreeSet<String> {
    let words: Vec<&str> = body.split_whitespace().collect();
    words
        .windows(2)
        .filter(|pair| pair[1] == "LPAREN")
        .filter_map(|pair| keywords.get(pair[0]).cloned())
        .collect()
}

/// Returns every method name that the alternatives of `rule` call.
fn names_of(rule: &str) -> BTreeSet<String> {
    let grammar = grammar();
    let rules = rules(&grammar);
    let keywords = keywords(&grammar);
    let names: BTreeSet<String> = alternatives(&rules, rule)
        .iter()
        .flat_map(|alt| called_names(&rules[alt], &keywords))
        .collect();
    assert!(!names.is_empty(), "the rule {rule} calls no method");
    names
}

/// Asserts that no name of `names` gives an "unknown method" error in the
/// query that `template` makes from it.
fn assert_known(names: &BTreeSet<String>, template: impl Fn(&str) -> String) {
    let unknown: Vec<String> = names
        .iter()
        .map(|name| template(name))
        .filter(|query| {
            degremlin::parse(query)
                .is_err_and(|e| matches!(e.kind(), ErrorKind::UnknownMethod { .. }))
        })
        .collect();
    assert!(unknown.is_empty(), "unknown methods: {unknown:#?}");
}

#[test]
fn every_step_is_known() {
    let names = names_of("traversalMethod");
    assert!(names.len() > 130, "{} steps", names.len());
    assert_known(&names, |name| format!("g.V().{name}()"));
}

#[test]
fn every_spawn_method_is_known() {
    assert_known(&names_of("traversalSourceSpawnMethod"), |name| {
        format!("g.{name}()")
    });
}

#[test]
fn every_source_method_is_known() {
    assert_known(&names_of("traversalSourceSelfMethod"), |name| {
        format!("g.{name}()")
    });
}

#[test]
fn every_terminal_method_is_known() {
    assert_known(&names_of("traversalTerminalMethod"), |name| {
        format!("g.V().{name}()")
    });
}

#[test]
fn every_predicate_is_known() {
    let names: BTreeSet<String> = names_of("traversalPredicate")
        .into_iter()
        .filter(|name| !matches!(name.as_str(), "and" | "or" | "negate"))
        .collect();
    assert_known(&names, |name| format!("g.V().has('x', {name}())"));
}
