#![cfg_attr(docsrs, feature(doc_cfg))]
#![forbid(unsafe_code)]

//! A Rust library for parsing and analyzing Gremlin traversals.
//!
//! `degremlin` reads **gremlin-lang**, the language of the Apache `TinkerPop`
//! `Gremlin.g4` grammar (`TinkerPop` 4). It does not read Gremlin-Groovy
//! scripts or lambdas.
//!
//! # Overview
//!
//! The crate has three levels of representation:
//!
//! 1. **CST**: a lossless concrete syntax tree built on [rowan], from
//!    [`parse_cst`]. Typed wrappers are in [`syntax::ast`].
//! 2. **AST**: a typed abstract syntax tree, from [`parse`]. Every step is a
//!    known Gremlin method, and every argument is typed by the overload of
//!    the method that it matches. See [`ast`].
//! 3. **HIR**: a lowered representation with the traverser type after every
//!    step and resolved step labels, from `analyze` (feature `hir`, on by
//!    default). See the `hir` module.
//!
//! ```mermaid
//! flowchart LR
//!     src[query text] -- parse_cst --> cst[CST]
//!     cst -- parse --> ast[AST]
//!     ast -- analyze --> hir[HIR + diagnostics]
//! ```
//!
//! # Quick start
//!
//! ```
//! let query = degremlin::parse("g.V().hasLabel('Person').out('KNOWS').values('name')").unwrap();
//! assert_eq!(query.statements.len(), 1);
//! ```
//!
//! Errors carry a span, a code and notes:
//!
//! ```
//! let err = degremlin::parse("g.V().outt()").unwrap_err();
//! assert!(err.to_string().contains("did you mean `out`?"));
//! ```
//!
//! [rowan]: https://docs.rs/rowan

pub mod ast;
#[cfg(feature = "builder")]
#[cfg_attr(docsrs, doc(cfg(feature = "builder")))]
pub mod builder;
#[cfg(feature = "engine")]
#[cfg_attr(docsrs, doc(cfg(feature = "engine")))]
pub mod engine;
pub mod error;
#[cfg(feature = "hir")]
#[cfg_attr(docsrs, doc(cfg(feature = "hir")))]
pub mod hir;
mod parser;
pub mod syntax;

use std::sync::Arc;

pub use crate::ast::Query;
pub use crate::error::{
    Diagnostics, ErrorKind, Expected, GremlinError, MethodContext, Note, NoteLevel, Result,
    Severity, Span,
};
pub use crate::parser::Parse;

/// Parses `input` into a lossless CST.
///
/// This never fails: syntax errors are in [`Parse::errors`]. The CST does
/// not check method names and arguments; [`parse`] does.
///
/// # Example
///
/// ```
/// let cst = degremlin::parse_cst("g.V().out()");
/// assert!(cst.is_ok());
/// assert_eq!(cst.tree.to_string(), "g.V().out()");
/// ```
#[must_use]
pub fn parse_cst(input: &str) -> Parse {
    parser::parse(input)
}

/// Parses `input` into a typed [`Query`].
///
/// # Errors
///
/// Returns the first error: a syntax error, an unknown method, arguments
/// that match no overload, a reserved word used as a name, or
/// [`ErrorKind::EmptyInput`]. Use [`parse_all`] to get every error.
///
/// # Example
///
/// ```
/// let query = degremlin::parse("g.V().has('age', gt(30)).count()").unwrap();
/// assert_eq!(query.statements.len(), 1);
/// ```
pub fn parse(input: &str) -> Result<Query> {
    parse_with_label(input, "query")
}

/// Parses `input` like [`parse`], with `label` as the source name in
/// diagnostics.
///
/// # Errors
///
/// See [`parse`].
pub fn parse_with_label(input: &str, label: impl Into<Arc<str>>) -> Result<Query> {
    let (query, diagnostics) = parse_all_with_label(input, label);
    match query {
        Some(query) => Ok(query),
        None => Err(diagnostics.into_iter().next().unwrap_or_else(|| {
            GremlinError::new(
                ErrorKind::Internal {
                    message: "parsing failed without a diagnostic".into(),
                },
                Span::new(0, input.len()),
            )
        })),
    }
}

/// Parses `input` and returns every error instead of the first.
///
/// Returns the query if there are no errors. Syntax errors come first; when
/// there are any, the method and argument checks do not run.
///
/// # Example
///
/// ```
/// let (query, diagnostics) = degremlin::parse_all("g.V().outt(); g.E().inn()");
/// assert!(query.is_none());
/// assert_eq!(diagnostics.len(), 2);
/// ```
#[must_use]
pub fn parse_all(input: &str) -> (Option<Query>, Diagnostics) {
    parse_all_with_label(input, "query")
}

/// Parses `input` like [`parse_all`], with `label` as the source name in
/// diagnostics.
#[must_use]
pub fn parse_all_with_label(
    input: &str,
    label: impl Into<Arc<str>>,
) -> (Option<Query>, Diagnostics) {
    let label = label.into();
    let cst = parser::parse(input);
    let result = if cst.errors.is_empty() {
        ast::build::build(&cst)
    } else {
        Err(cst.errors.clone())
    };

    match result {
        Ok(query) => (Some(query), Diagnostics::default()),
        Err(mut errors) => {
            for err in &mut errors {
                err.attach_source(&cst.source, Some(&label));
            }

            (None, Diagnostics { errors })
        }
    }
}

impl TryFrom<&str> for Query {
    type Error = GremlinError;

    fn try_from(input: &str) -> Result<Self> {
        parse(input)
    }
}

/// Analyzes a parsed query: infers the traverser types, resolves step
/// labels and reports semantic problems.
///
/// # Errors
///
/// Returns the first diagnostic of severity [`Severity::Error`], such as a
/// step that receives traversers of the wrong type. Warnings do not fail
/// the analysis; they are in [`hir::HirQuery::diagnostics`].
///
/// # Example
///
/// ```
/// let query = degremlin::parse("g.V().outE('KNOWS').inV().values('name')").unwrap();
/// let hir = degremlin::analyze(&query).unwrap();
/// assert!(hir.diagnostics.is_empty());
///
/// let query = degremlin::parse("g.V().outE('KNOWS').out('LIKES')").unwrap();
/// let err = degremlin::analyze(&query).unwrap_err();
/// assert_eq!(err.kind().code(), "E0201");
/// ```
#[cfg(feature = "hir")]
#[cfg_attr(docsrs, doc(cfg(feature = "hir")))]
pub fn analyze(query: &Query) -> Result<hir::HirQuery<'_>> {
    let hir = hir::lower(query);
    match hir
        .diagnostics
        .iter()
        .find(|d| d.severity == Severity::Error)
    {
        Some(err) => Err(err.clone()),
        None => Ok(hir),
    }
}

/// Doctests for the code examples in README.md (not part of the API). The
/// examples call [`analyze`], the query builder and the engine, so they need the
/// `hir`, `builder` and `engine` features.
#[cfg(all(doctest, feature = "hir", feature = "builder", feature = "engine"))]
#[doc = include_str!("../README.md")]
mod readme_doctests {}
