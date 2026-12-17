//! Builds the typed AST from the CST.
//!
//! The CST is generic: it knows names, calls and literals, but not what they
//! mean. The builder gives them a meaning. It reads each query from `g` on,
//! looks every method up in the signature table ([`crate::ast::steps`]), and
//! matches the arguments against the overloads in grammar order. The first
//! overload whose parameters all accept their arguments wins.
//!
//! ```mermaid
//! flowchart LR
//!     Q[QUERY] --> S[source methods]
//!     S --> T[tx command]
//!     S --> V[spawn method]
//!     V --> St[steps] --> Te[terminal method]
//!     St -- arguments --> O[overload matching] --> K[kind conversion]
//!     K -- nested traversal --> St
//! ```

mod call;
mod literal;
mod memo;
mod suggest;
mod traversal;
mod value;

#[cfg(feature = "hir")]
pub(crate) use suggest::closest as suggest_name;

use crate::ast::query::Query;
use crate::error::{ErrorKind, GremlinError, Span};
use crate::parser::Parse;
use crate::syntax::ast::AstNode;

/// Why a CST value does not convert to a parameter kind.
#[derive(Debug, Clone)]
pub(super) enum Miss {
    /// The value has another shape. Another overload may accept it.
    NoMatch,
    /// The value has the right shape but is invalid, for example a nested
    /// traversal with an unknown step. The error explains why.
    Error(Box<GremlinError>),
}

impl From<GremlinError> for Miss {
    fn from(err: GremlinError) -> Self {
        Miss::Error(Box::new(err))
    }
}

/// The result of a conversion of a CST value.
pub(super) type Conv<T> = std::result::Result<T, Miss>;

/// Builds the AST of a CST without syntax errors.
///
/// Returns the query, or every error of every statement. The caller reports
/// the syntax errors of the CST first; this function assumes there are none.
pub(crate) fn build(parse: &Parse) -> std::result::Result<Query, Vec<GremlinError>> {
    let _session = memo::Session::start();
    let root = parse.source_file();
    let mut statements = Vec::new();
    let mut errors = Vec::new();
    for query in root.queries() {
        match traversal::statement(&query) {
            Ok(statement) => statements.push(statement),
            Err(err) => errors.push(err),
        }
    }

    if statements.is_empty() && errors.is_empty() {
        errors.push(GremlinError::new(ErrorKind::EmptyInput, root.span()));
    }

    if errors.is_empty() {
        Ok(Query {
            statements,
            span: root.span(),
        })
    } else {
        Err(errors)
    }
}

/// Creates an [`ErrorKind::InvalidTraversal`] error.
fn invalid(message: impl Into<std::borrow::Cow<'static, str>>, span: Span) -> GremlinError {
    GremlinError::new(
        ErrorKind::InvalidTraversal {
            message: message.into(),
        },
        span,
    )
}
