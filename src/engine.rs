//! An interpreter that runs Gremlin traversals against a graph store.
//!
//! Implement [`Graph`] (and [`GraphMut`] for the mutation steps) for a store, then
//! run a parsed [`Query`] with [`run`] or [`run_mut`]. [`MemoryGraph`] is a
//! reference store in memory.
//!
//! ```
//! use degremlin::engine::{MemoryGraph, Object, run, run_mut};
//!
//! let mut graph = MemoryGraph::new();
//! let setup = degremlin::parse(
//!     "g.addV('person').property('name', 'marko').as('m').\
//!        addV('person').property('name', 'vadas').\
//!        addE('knows').from('m')",
//! )?;
//! run_mut(&mut graph, &setup)?;
//!
//! let query = degremlin::parse("g.V().has('name', 'marko').out('knows').values('name')")?;
//! let names = run(&graph, &query)?;
//! assert_eq!(names, [Object::String("vadas".into())]);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Semantics
//!
//! The interpreter evaluates one step at a time over all traversers, so every step
//! acts as a barrier. The results are the results of `TinkerPop`, but the order of
//! unordered results can differ. [`Limits`] bound the number of traversers and the
//! number of `repeat` loops. The nesting of the query is bounded by the parser.
//!
//! The engine does not run lambdas, `TextP.regex`, OLAP steps such as `pageRank`,
//! `io`, or provider steps such as `call`. They return
//! [`EngineErrorKind::Unsupported`].

mod eval;
mod graph;
mod memory;
mod object;

use std::fmt;

pub use graph::{Cardinality, Graph, GraphError, GraphMut};
pub use memory::MemoryGraph;
pub use object::{Element, Object, Path, Property, Token, VertexProperty};

use crate::ast::Query;

/// Bounds on the traversers and the loops of one query.
///
/// The limits stop a traversal that runs away, such as a `repeat` without an exit.
/// They do not bound the size of one value or the total work. A step such as
/// `concat` or `product` in a loop can still grow a value until memory runs out.
/// Do not run queries from untrusted sources without a bound on the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Limits {
    /// The largest number of traversers that one step may produce.
    pub max_traversers: usize,
    /// The largest number of iterations of one `repeat` step.
    pub max_loops: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_traversers: 1_000_000,
            max_loops: 1_000,
        }
    }
}

impl Limits {
    /// Sets the largest number of traversers that one step may produce.
    #[must_use]
    pub fn with_max_traversers(mut self, max_traversers: usize) -> Self {
        self.max_traversers = max_traversers;
        self
    }

    /// Sets the largest number of iterations of one `repeat` step.
    #[must_use]
    pub fn with_max_loops(mut self, max_loops: u32) -> Self {
        self.max_loops = max_loops;
        self
    }
}

/// The options of one run: the values of the query parameters and the limits.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Options {
    /// The values of the variables of the query, such as `xx1`, by name.
    pub params: Vec<(String, Object)>,
    /// The bounds on the work of the query.
    pub limits: Limits,
}

impl Options {
    /// Adds the value of the variable `name`.
    #[must_use]
    pub fn param(mut self, name: impl Into<String>, value: Object) -> Self {
        self.params.push((name.into(), value));
        self
    }

    /// Sets the bounds on the work of the query.
    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }
}

/// What went wrong in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EngineErrorKind {
    /// The query uses a step, an argument form or a value that the engine does not
    /// run.
    Unsupported,
    /// A mutation step runs against a read-only graph. Use [`run_mut`].
    ReadOnly,
    /// The query exceeds a bound of [`Limits`].
    LimitExceeded,
    /// A step receives an object that it cannot process, or a variable has no value.
    Invalid,
    /// An arithmetic step overflows.
    Arithmetic,
    /// The graph store reports an error.
    Graph,
    /// The query text does not parse. Only the builder integration returns it.
    Query,
}

/// An error of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineError {
    /// What went wrong.
    pub kind: EngineErrorKind,
    /// The details, in one sentence.
    pub message: String,
}

impl EngineError {
    /// Returns an error of `kind` with `message`.
    #[must_use]
    pub fn new(kind: EngineErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EngineError {}

impl From<GraphError> for EngineError {
    fn from(err: GraphError) -> Self {
        Self::new(EngineErrorKind::Graph, err.message)
    }
}

impl From<crate::GremlinError> for EngineError {
    fn from(err: crate::GremlinError) -> Self {
        Self::new(EngineErrorKind::Query, err.to_string())
    }
}

/// Runs `query` against `graph`, which the query must not change.
///
/// The query can hold more than one statement. The engine runs them in order and
/// returns the results of the last one. Each statement starts from a new source,
/// so the source methods of one statement, such as `withStrategies`, do not apply
/// to the next one. A traversal source is immutable in `TinkerPop` too.
///
/// # Errors
///
/// Returns [`EngineErrorKind::ReadOnly`] for a mutation step, and the errors of
/// [`EngineErrorKind`] for other failures.
pub fn run(graph: &dyn Graph, query: &Query) -> Result<Vec<Object>, EngineError> {
    run_with(graph, query, &Options::default())
}

/// Runs `query` against `graph` with `options`. See [`run`].
///
/// # Errors
///
/// See [`run`].
pub fn run_with(
    graph: &dyn Graph,
    query: &Query,
    options: &Options,
) -> Result<Vec<Object>, EngineError> {
    eval::Interp::new(eval::Store::Read(graph), options).run_query(query)
}

/// Runs `query` against `graph`, which the mutation steps can change. See [`run`].
///
/// # Errors
///
/// See [`run`]. A failed mutation can leave the changes of the steps before it.
pub fn run_mut(graph: &mut dyn GraphMut, query: &Query) -> Result<Vec<Object>, EngineError> {
    run_mut_with(graph, query, &Options::default())
}

/// Runs `query` against `graph` with `options`. See [`run_mut`].
///
/// # Errors
///
/// See [`run_mut`].
pub fn run_mut_with(
    graph: &mut dyn GraphMut,
    query: &Query,
    options: &Options,
) -> Result<Vec<Object>, EngineError> {
    eval::Interp::new(eval::Store::Write(graph), options).run_query(query)
}
