//! Visitors over the AST.
//!
//! [`Visit`] walks a shared AST and [`VisitMut`] a mutable one. Each method
//! has a default that walks the children through the matching `walk_…`
//! function; override a method to act on a node, and call the walk function
//! to continue into its children.
//!
//! # Example
//!
//! ```
//! use degremlin::ast::{Step, Visit, visit};
//!
//! /// Counts the steps of a query, nested traversals included.
//! struct StepCounter(usize);
//!
//! impl Visit for StepCounter {
//!     fn visit_step(&mut self, step: &Step) {
//!         self.0 += 1;
//!         visit::walk_step(self, step);
//!     }
//! }
//!
//! let query = degremlin::parse("g.V().where(out().count().is(gt(1)))").unwrap();
//! let mut counter = StepCounter(0);
//! counter.visit_query(&query);
//! assert_eq!(counter.0, 5);
//! ```

use crate::ast::predicate::{Predicate, PredicateKind};
use crate::ast::query::{Query, RootTraversal, Statement, StatementKind, Step, Traversal};
use crate::ast::value::{MapKey, Value, ValueKind};

/// A visitor over a shared AST.
pub trait Visit {
    /// Visits a query list.
    fn visit_query(&mut self, query: &Query) {
        walk_query(self, query);
    }

    /// Visits one query.
    fn visit_statement(&mut self, statement: &Statement) {
        walk_statement(self, statement);
    }

    /// Visits a traversal from `g`.
    fn visit_root_traversal(&mut self, traversal: &RootTraversal) {
        walk_root_traversal(self, traversal);
    }

    /// Visits an anonymous traversal.
    fn visit_traversal(&mut self, traversal: &Traversal) {
        walk_traversal(self, traversal);
    }

    /// Visits a method call: a step, a source, spawn or terminal method.
    fn visit_step(&mut self, step: &Step) {
        walk_step(self, step);
    }

    /// Visits an argument value.
    fn visit_value(&mut self, value: &Value) {
        walk_value(self, value);
    }

    /// Visits a predicate.
    fn visit_predicate(&mut self, predicate: &Predicate) {
        walk_predicate(self, predicate);
    }
}

/// Visits the statements of `query`.
pub fn walk_query<V: Visit + ?Sized>(v: &mut V, query: &Query) {
    for statement in &query.statements {
        v.visit_statement(statement);
    }
}

/// Visits the source methods and the traversal of `statement`.
pub fn walk_statement<V: Visit + ?Sized>(v: &mut V, statement: &Statement) {
    match &statement.kind {
        StatementKind::Empty => {}
        StatementKind::Source(source) | StatementKind::Transaction { source, .. } => {
            for method in &source.methods {
                v.visit_step(method);
            }
        }
        StatementKind::Traversal(traversal) => v.visit_root_traversal(traversal),
    }
}

/// Visits the source methods, the spawn method, the steps and the terminal
/// method of `traversal`.
pub fn walk_root_traversal<V: Visit + ?Sized>(v: &mut V, traversal: &RootTraversal) {
    let steps = traversal
        .source
        .methods
        .iter()
        .chain(std::iter::once(&traversal.start))
        .chain(&traversal.steps)
        .chain(&traversal.terminal);
    for step in steps {
        v.visit_step(step);
    }
}

/// Visits the steps of `traversal`.
pub fn walk_traversal<V: Visit + ?Sized>(v: &mut V, traversal: &Traversal) {
    for step in &traversal.steps {
        v.visit_step(step);
    }
}

/// Visits the arguments of `step`.
pub fn walk_step<V: Visit + ?Sized>(v: &mut V, step: &Step) {
    for arg in &step.args {
        v.visit_value(arg);
    }
}

/// Visits the values, predicates and traversals inside `value`.
pub fn walk_value<V: Visit + ?Sized>(v: &mut V, value: &Value) {
    match &value.kind {
        ValueKind::List(items) | ValueKind::Set(items) => {
            for item in items {
                v.visit_value(item);
            }
        }
        ValueKind::Map(entries) => {
            for entry in entries {
                if let MapKey::Value { value: key, .. } = &entry.key {
                    v.visit_value(key);
                }

                v.visit_value(&entry.value);
            }
        }
        ValueKind::Range { start, end } => {
            v.visit_value(start);
            v.visit_value(end);
        }
        ValueKind::CardinalityValue { value: inner, .. } | ValueKind::Pdt { value: inner, .. } => {
            v.visit_value(inner);
        }
        ValueKind::Geometry {
            model: Some(model), ..
        } => v.visit_value(model),
        ValueKind::Predicate(p) => v.visit_predicate(p),
        ValueKind::Traversal(t) => v.visit_traversal(t),
        ValueKind::TerminatedTraversal(t) => v.visit_root_traversal(t),
        ValueKind::Strategy(s) => {
            for option in s.config.iter().flatten() {
                v.visit_value(&option.value);
            }
        }
        _ => {}
    }
}

/// Visits the arguments and the combined predicates of `predicate`.
pub fn walk_predicate<V: Visit + ?Sized>(v: &mut V, predicate: &Predicate) {
    match &predicate.kind {
        PredicateKind::Call { args, .. } => {
            for arg in args {
                v.visit_value(arg);
            }
        }
        PredicateKind::And(left, right) | PredicateKind::Or(left, right) => {
            v.visit_predicate(left);
            v.visit_predicate(right);
        }
        PredicateKind::Negate(inner) => v.visit_predicate(inner),
    }
}

/// A visitor over a mutable AST.
pub trait VisitMut {
    /// Visits a query list.
    fn visit_query_mut(&mut self, query: &mut Query) {
        walk_query_mut(self, query);
    }

    /// Visits a traversal from `g`.
    fn visit_root_traversal_mut(&mut self, traversal: &mut RootTraversal) {
        walk_root_traversal_mut(self, traversal);
    }

    /// Visits an anonymous traversal.
    fn visit_traversal_mut(&mut self, traversal: &mut Traversal) {
        walk_traversal_mut(self, traversal);
    }

    /// Visits a method call.
    fn visit_step_mut(&mut self, step: &mut Step) {
        walk_step_mut(self, step);
    }

    /// Visits an argument value.
    fn visit_value_mut(&mut self, value: &mut Value) {
        walk_value_mut(self, value);
    }

    /// Visits a predicate.
    fn visit_predicate_mut(&mut self, predicate: &mut Predicate) {
        walk_predicate_mut(self, predicate);
    }
}

/// Visits the statements of `query`.
pub fn walk_query_mut<V: VisitMut + ?Sized>(v: &mut V, query: &mut Query) {
    for statement in &mut query.statements {
        match &mut statement.kind {
            StatementKind::Empty => {}
            StatementKind::Source(source) | StatementKind::Transaction { source, .. } => {
                for method in &mut source.methods {
                    v.visit_step_mut(method);
                }
            }
            StatementKind::Traversal(traversal) => v.visit_root_traversal_mut(traversal),
        }
    }
}

/// Visits the methods of `traversal`.
pub fn walk_root_traversal_mut<V: VisitMut + ?Sized>(v: &mut V, traversal: &mut RootTraversal) {
    let steps = traversal
        .source
        .methods
        .iter_mut()
        .chain(std::iter::once(&mut traversal.start))
        .chain(&mut traversal.steps)
        .chain(&mut traversal.terminal);
    for step in steps {
        v.visit_step_mut(step);
    }
}

/// Visits the steps of `traversal`.
pub fn walk_traversal_mut<V: VisitMut + ?Sized>(v: &mut V, traversal: &mut Traversal) {
    for step in &mut traversal.steps {
        v.visit_step_mut(step);
    }
}

/// Visits the arguments of `step`.
pub fn walk_step_mut<V: VisitMut + ?Sized>(v: &mut V, step: &mut Step) {
    for arg in &mut step.args {
        v.visit_value_mut(arg);
    }
}

/// Visits the values, predicates and traversals inside `value`.
pub fn walk_value_mut<V: VisitMut + ?Sized>(v: &mut V, value: &mut Value) {
    match &mut value.kind {
        ValueKind::List(items) | ValueKind::Set(items) => {
            for item in items {
                v.visit_value_mut(item);
            }
        }
        ValueKind::Map(entries) => {
            for entry in entries {
                if let MapKey::Value { value: key, .. } = &mut entry.key {
                    v.visit_value_mut(key);
                }

                v.visit_value_mut(&mut entry.value);
            }
        }
        ValueKind::Range { start, end } => {
            v.visit_value_mut(start);
            v.visit_value_mut(end);
        }
        ValueKind::CardinalityValue { value: inner, .. } | ValueKind::Pdt { value: inner, .. } => {
            v.visit_value_mut(inner);
        }
        ValueKind::Geometry {
            model: Some(model), ..
        } => v.visit_value_mut(model),
        ValueKind::Predicate(p) => v.visit_predicate_mut(p),
        ValueKind::Traversal(t) => v.visit_traversal_mut(t),
        ValueKind::TerminatedTraversal(t) => v.visit_root_traversal_mut(t),
        ValueKind::Strategy(s) => {
            for option in s.config.iter_mut().flatten() {
                v.visit_value_mut(&mut option.value);
            }
        }
        _ => {}
    }
}

/// Visits the arguments and the combined predicates of `predicate`.
pub fn walk_predicate_mut<V: VisitMut + ?Sized>(v: &mut V, predicate: &mut Predicate) {
    match &mut predicate.kind {
        PredicateKind::Call { args, .. } => {
            for arg in args {
                v.visit_value_mut(arg);
            }
        }
        PredicateKind::And(left, right) | PredicateKind::Or(left, right) => {
            v.visit_predicate_mut(left);
            v.visit_predicate_mut(right);
        }
        PredicateKind::Negate(inner) => v.visit_predicate_mut(inner),
    }
}
