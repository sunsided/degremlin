//! Step labels and side-effect keys.
//!
//! Gremlin resolves a key such as the one of `select('a')` against step
//! labels (`as('a')`), side-effect keys (`aggregate('a')`, `group('a')`,
//! `withSideEffect('a', …)`) and the keys of a map traverser. The analysis
//! collects every label and key that a query defines, anywhere in it, and
//! warns about a key that none of them defines. It never reports an error,
//! because the scoping rules of Gremlin are dynamic.

use std::collections::BTreeSet;

use crate::ast::predicate::{Predicate, PredicateKind};
use crate::ast::query::{Statement, Step};
use crate::ast::value::{Value, ValueKind};
use crate::ast::visit::{self, Visit};

/// The steps whose string arguments define step labels or side-effect keys.
const DEFINING_STEPS: &[&str] = &[
    "as",
    "aggregate",
    "group",
    "groupCount",
    "tree",
    "subgraph",
    "profile",
    "withSideEffect",
];

/// Returns every label and side-effect key that `statement` defines.
#[must_use]
pub(crate) fn defined_keys(statement: &Statement) -> BTreeSet<String> {
    let mut collector = Collector::default();
    collector.visit_statement(statement);
    collector.keys
}

/// Collects defined keys over the AST.
#[derive(Default)]
struct Collector {
    /// The keys found so far.
    keys: BTreeSet<String>,
}

impl Visit for Collector {
    fn visit_step(&mut self, step: &Step) {
        if DEFINING_STEPS.contains(&step.name) {
            let names = step.args.iter().filter_map(Value::as_str);
            self.keys.extend(names.map(str::to_string));
        }

        visit::walk_step(self, step);
    }
}

/// Returns the keys that `step` reads, each with the value that names it.
///
/// These are the string arguments of `select`, `cap`, `dedup` and the
/// `from` and `to` modulators, the first argument of `where(String, P)`, and
/// the string arguments of the predicate of `where`.
#[must_use]
pub(crate) fn referenced_keys(step: &Step) -> Vec<&Value> {
    match step.name {
        "to" if crate::hir::rules::is_to_direction(step) => Vec::new(),
        "select" | "cap" | "dedup" | "from" | "to" => {
            step.args.iter().filter(|a| a.as_str().is_some()).collect()
        }
        "where" => {
            let mut keys: Vec<&Value> = step.args.iter().filter(|a| a.as_str().is_some()).collect();
            for arg in &step.args {
                if let ValueKind::Predicate(p) = &arg.kind {
                    predicate_keys(p, &mut keys);
                }
            }

            keys
        }
        _ => Vec::new(),
    }
}

/// Adds the string arguments of `predicate` to `keys`: inside `where`, they
/// name labels.
fn predicate_keys<'a>(predicate: &'a Predicate, keys: &mut Vec<&'a Value>) {
    match &predicate.kind {
        PredicateKind::Call { args, .. } => {
            keys.extend(args.iter().filter(|a| a.as_str().is_some()));
        }
        PredicateKind::And(left, right) | PredicateKind::Or(left, right) => {
            predicate_keys(left, keys);
            predicate_keys(right, keys);
        }
        PredicateKind::Negate(inner) => predicate_keys(inner, keys),
    }
}

/// Returns true if a missing key of `step` may still resolve against the
/// keys of a map traverser of the input type, so that no warning applies.
#[must_use]
pub(crate) fn may_read_map_keys(step: &Step) -> bool {
    matches!(step.name, "select" | "where")
}
