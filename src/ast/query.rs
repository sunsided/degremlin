//! Queries, traversals and steps.

use crate::ast::value::Value;
use crate::error::Span;

/// A parsed query list: one or more queries.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Query {
    /// The queries, in source order. Never empty.
    pub statements: Vec<Statement>,
    /// The span of the whole input.
    pub span: Span,
}

/// One query of a query list.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Statement {
    /// What the query does.
    pub kind: StatementKind,
    /// How often `.toString()` follows the query. Usually 0.
    pub to_string_calls: u32,
    /// The span of the query.
    pub span: Span,
}

/// What a query does.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum StatementKind {
    /// The empty query `""` or `''`.
    Empty,
    /// A traversal source without a traversal, such as `g.withSack(1)`.
    Source(TraversalSource),
    /// A transaction command, such as `g.tx().commit()`.
    Transaction {
        /// The traversal source.
        source: TraversalSource,
        /// The command.
        action: TxAction,
    },
    /// A traversal, such as `g.V().out()`.
    Traversal(RootTraversal),
}

/// A transaction command of `g.tx()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum TxAction {
    /// `begin()`.
    Begin,
    /// `commit()`.
    Commit,
    /// `rollback()`.
    Rollback,
}

impl TxAction {
    /// Returns the method name, such as `commit`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            TxAction::Begin => "begin",
            TxAction::Commit => "commit",
            TxAction::Rollback => "rollback",
        }
    }
}

/// The traversal source `g` and its configuration methods.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct TraversalSource {
    /// The source methods after `g`, such as `withSack(1)`, in order.
    pub methods: Vec<Step>,
    /// The span from `g` to the last source method.
    pub span: Span,
}

/// A traversal that starts from the traversal source: `g.V().out()`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct RootTraversal {
    /// The traversal source.
    pub source: TraversalSource,
    /// The spawn method that starts the traversal, such as `V()`.
    pub start: Step,
    /// The steps after the spawn method.
    pub steps: Vec<Step>,
    /// The terminal method, such as `toList()`, if any.
    pub terminal: Option<Step>,
    /// The span from `g` to the last method.
    pub span: Span,
}

/// An anonymous traversal: `__.out()` or `out()`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Traversal {
    /// True if the traversal starts with `__.`.
    pub anonymous_root: bool,
    /// The steps. Never empty.
    pub steps: Vec<Step>,
    /// The span of the traversal.
    pub span: Span,
}

/// A method call: a step, a source method, a spawn method or a terminal
/// method.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Step {
    /// The method name. It is always a name from the signature table.
    pub name: &'static str,
    /// The span of the method name.
    pub name_span: Span,
    /// The arguments, typed by the overload that matched.
    pub args: Vec<Value>,
    /// The index of the overload that matched, in grammar order.
    pub overload: usize,
    /// The span from the name to the closing parenthesis.
    pub span: Span,
}

impl Step {
    /// Returns true if the step is named `name`.
    #[must_use]
    pub fn is(&self, name: &str) -> bool {
        self.name == name
    }
}
