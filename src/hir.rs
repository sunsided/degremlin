//! The high-level intermediate representation (HIR) of Gremlin queries.
//!
//! The HIR is the AST after semantic analysis:
//!
//! - **Modulators are folded.** `by`, `from`, `to`, `with`, `option`,
//!   `emit`, `until`, `times` and `as` become part of the step they modify,
//!   so `order().by('age', desc)` is one [`HirStep`] with one
//!   [`HirModulator`].
//! - **Traverser types are inferred.** Every step knows the type of the
//!   traversers it receives and emits ([`TraverserType`]). Nested traversals
//!   start from the type of the step that holds them.
//! - **Labels are resolved.** Step labels and side-effect keys are interned
//!   ([`arena::Interner`]), and `select` knows the type of the labeled step.
//!
//! Lowering never fails. It reports problems as diagnostics:
//!
//! | Code | Severity | Problem |
//! |---|---|---|
//! | `E0201` | error | a step receives traversers of a type it cannot process, such as `outE().out()` |
//! | `E0202` | warning | a key of `select`, `where`, `cap`, `dedup`, `from` or `to` that no step defines |
//!
//! ```mermaid
//! flowchart LR
//!     ast[AST statement] --> keys[collect defined labels]
//!     keys --> group[group steps with their modulators]
//!     group --> type[type each step in order]
//!     type -- nested traversal --> group
//!     type --> diag[diagnostics]
//! ```

pub mod arena;
mod labels;
mod lower;
mod rules;

#[cfg(feature = "engine")]
pub(crate) use lower::{Unit, group};
pub mod types;

pub use arena::{Interner, LabelId};
pub use types::TraverserType;

use crate::ast::value::Value;
use crate::error::{GremlinError, Span};

/// Lowers a parsed query into the HIR.
///
/// This never fails. Problems are in [`HirQuery::diagnostics`]; see the
/// module documentation for the list.
#[must_use]
pub fn lower(query: &crate::ast::Query) -> HirQuery<'_> {
    lower::lower(query)
}

/// A lowered query list.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct HirQuery<'a> {
    /// The lowered queries, in source order.
    pub statements: Vec<HirStatement<'a>>,
    /// The interned step labels and side-effect keys of all queries.
    pub labels: Interner,
    /// The errors and warnings of the analysis, in source order.
    pub diagnostics: Vec<GremlinError>,
}

/// One lowered query.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct HirStatement<'a> {
    /// The traversal of the query, if it has one. Source configurations,
    /// transaction commands and the empty query have none.
    pub traversal: Option<HirTraversal<'a>>,
    /// The terminal method, such as `toList`, if any.
    pub terminal: Option<&'static str>,
    /// The span of the query.
    pub span: Span,
}

/// A lowered traversal: a root traversal or a nested one.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct HirTraversal<'a> {
    /// The steps, with their modulators folded in.
    pub steps: Vec<HirStep<'a>>,
    /// The type of the traversers that enter the traversal.
    pub input: TraverserType,
    /// The type of the traversers that leave the traversal.
    pub output: TraverserType,
    /// The span of the traversal.
    pub span: Span,
}

/// A lowered step.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct HirStep<'a> {
    /// The step name.
    pub name: &'static str,
    /// The arguments of the step, borrowed from the AST.
    pub args: &'a [Value],
    /// The type of the traversers that enter the step.
    pub input: TraverserType,
    /// The type of the traversers that leave the step.
    pub output: TraverserType,
    /// The labels that `as(…)` modulators give the step.
    pub labels: Vec<LabelId>,
    /// The modulators of the step, other than `as`, in source order.
    pub modulators: Vec<HirModulator<'a>>,
    /// The nested traversals in the arguments of the step.
    pub children: Vec<HirTraversal<'a>>,
    /// The span of the step name.
    pub name_span: Span,
    /// The span of the step call.
    pub span: Span,
}

/// A modulator folded into its step, such as `by('age')`.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct HirModulator<'a> {
    /// The modulator name, such as `by`.
    pub name: &'static str,
    /// The arguments, borrowed from the AST.
    pub args: &'a [Value],
    /// The nested traversals in the arguments.
    pub children: Vec<HirTraversal<'a>>,
    /// The span of the modulator call.
    pub span: Span,
}

impl HirTraversal<'_> {
    /// Returns the output type after each step, in order.
    #[must_use]
    pub fn step_types(&self) -> Vec<TraverserType> {
        self.steps.iter().map(|s| s.output).collect()
    }
}
