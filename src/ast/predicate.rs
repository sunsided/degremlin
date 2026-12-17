//! Predicates: `P`, `TextP` and `GeoP`.

use crate::ast::steps::PredicateNamespace;
use crate::ast::value::Value;
use crate::error::Span;

/// A predicate, such as `gt(3)` or `P.within('a', 'b').negate()`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Predicate {
    /// What the predicate is.
    pub kind: PredicateKind,
    /// The span of the predicate.
    pub span: Span,
}

/// What a [`Predicate`] is.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum PredicateKind {
    /// A predicate call, such as `gt(3)` or `TextP.containing('x')`.
    Call {
        /// The predicate name, from the signature table.
        name: &'static str,
        /// The class that the predicate belongs to.
        namespace: PredicateNamespace,
        /// True if the call is written with its class, as in `P.gt(3)`.
        qualified: bool,
        /// The arguments. For `not`, the one argument is a predicate value.
        args: Vec<Value>,
    },
    /// `left.and(right)`.
    And(Box<Predicate>, Box<Predicate>),
    /// `left.or(right)`.
    Or(Box<Predicate>, Box<Predicate>),
    /// `inner.negate()`.
    Negate(Box<Predicate>),
}
