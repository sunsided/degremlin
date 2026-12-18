//! A query builder: write Gremlin traversals as Rust method calls.
//!
//! [`g`] returns the traversal source. Its spawn methods, such as
//! [`GraphTraversalSource::v`], start a [`GraphTraversal`]. The step methods come from
//! the [`Gremlin`] trait, and the functions in [`__`] start anonymous traversals.
//!
//! ```
//! use degremlin::ast::ToGremlin;
//! use degremlin::builder::{__, Gremlin, Order, P, g};
//!
//! let traversal = g()
//!     .v(())
//!     .has_label("person")
//!     .has(("age", P::gt(30)))
//!     .order(())
//!     .by(("age", Order::DESC))
//!     .project(("name", "friends"))
//!     .by("name")
//!     .by(__::out("knows").count(()))
//!     .to_list();
//!
//! assert_eq!(
//!     traversal.to_gremlin(),
//!     "g.V().hasLabel(\"person\").has(\"age\", P.gt(30)).order().by(\"age\", Order.desc)\
//!      .project(\"name\", \"friends\").by(\"name\").by(__.out(\"knows\").count()).toList()"
//! );
//! let query = traversal.build()?;
//! assert_eq!(query.statements.len(), 1);
//! # Ok::<(), degremlin::GremlinError>(())
//! ```
//!
//! # Arguments
//!
//! Every method that has parameters takes one [`IntoArgs`] value:
//!
//! - `()` for no argument: `.count(())`.
//! - One value: `.out("knows")`.
//! - A tuple for more values: `.has(("name", "marko"))`.
//! - [`args`] for a list of values that is only known at run time.
//!
//! A `Vec`, an array or a slice is one list value, not a list of arguments.
//! [`IntoValue`] lists the Rust types that convert to Gremlin values.
//!
//! # Validation
//!
//! The builder does not check the argument types. [`GraphTraversal::build`] prints the
//! traversal and parses the text. The parser selects the overload and reports wrong
//! arguments, as it does for a query that a person writes. The result is equal to the
//! result of [`crate::parse`] on [`ToGremlin::to_gremlin`].
//!
//! Variables, class names and strategy option keys print as they are. `build()` first
//! checks that each of them is one Gremlin token, so such a text cannot add steps to
//! the query. Text from [`ToGremlin::to_gremlin`] without `build()` is not checked.

mod check;
mod generated;
mod value;

use std::fmt;

pub use generated::anonymous as __;
pub use generated::{
    Barrier, Cardinality, Column, ConnectedComponent, DT, Direction, GType, Gremlin, IO, Merge,
    Model, Operator, Order, PageRank, PeerPressure, Pick, Pop, Scope, ShortestPath, T, WithOptions,
};
pub use value::{Args, Const, IntoArgs, IntoValue, Pred, StrategyBuilder, args, class, var};

use crate::ast::{Query, Step, ToGremlin, Traversal, Value, ValueKind};
use crate::error::Span;

/// The class `P` of the comparison and collection predicates, such as `P::gt(30)`.
pub struct P;

/// The class `TextP` of the string predicates, such as `TextP::containing("ar")`.
pub struct TextP;

/// The class `GeoP` of the geometry predicates, such as `GeoP::intersects(…)`.
pub struct GeoP;

/// The source label of the text that [`GraphTraversal::build`] parses. Diagnostics name
/// it.
const SOURCE_LABEL: &str = "builder";

/// Returns the traversal source `g`.
#[must_use]
pub fn g() -> GraphTraversalSource {
    GraphTraversalSource {
        methods: Vec::new(),
    }
}

/// Returns a step named `name` with `args`. The spans are empty, and the overload is 0
/// until the traversal is built.
pub(crate) fn new_step(name: &'static str, args: Vec<Value>) -> Step {
    Step {
        name,
        name_span: Span::default(),
        args,
        overload: 0,
        span: Span::default(),
    }
}

/// Appends `.name(args)` for each step of `steps` to `out`.
fn write_chain(out: &mut String, steps: &[Step]) {
    for step in steps {
        out.push('.');
        step.write_gremlin(out);
    }
}

/// Parses `text`, the printed form of a built traversal.
fn parse_built(text: &str) -> crate::Result<Query> {
    crate::parse_with_label(text, SOURCE_LABEL)
}

/// The traversal source `g` with its source methods, such as `withSack(1)`.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphTraversalSource {
    /// The source methods, in call order.
    methods: Vec<Step>,
}

impl GraphTraversalSource {
    /// Appends a source method.
    fn push_method(mut self, step: Step) -> Self {
        self.methods.push(step);
        self
    }

    /// Starts a traversal with the spawn method `step`.
    fn spawn(mut self, step: Step) -> GraphTraversal {
        self.methods.push(step);
        GraphTraversal {
            chain: self.methods,
        }
    }

    /// Prints the source and parses it as a query.
    ///
    /// # Errors
    ///
    /// Returns an error if a raw text is not one Gremlin token (see
    /// [`GraphTraversal::build`]), or the parse error if a source method has wrong
    /// arguments.
    pub fn build(&self) -> crate::Result<Query> {
        check::check_steps(&self.methods)?;
        parse_built(&self.to_gremlin())
    }
}

impl ToGremlin for GraphTraversalSource {
    fn write_gremlin(&self, out: &mut String) {
        out.push('g');
        write_chain(out, &self.methods);
    }
}

impl fmt::Display for GraphTraversalSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_gremlin())
    }
}

/// A traversal that starts from `g`: the source methods, the spawn method, the steps
/// and the terminal methods.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphTraversal {
    /// All methods after `g`, in call order.
    chain: Vec<Step>,
}

impl GraphTraversal {
    /// Appends a terminal method.
    fn terminate(mut self, step: Step) -> Self {
        self.chain.push(step);
        self
    }

    /// Prints the traversal and parses it as a query.
    ///
    /// The parser checks the arguments of each method and selects its overload, so
    /// the result is equal to `parse(&self.to_gremlin())`.
    ///
    /// Before it parses, it checks that each text that prints as it is (a variable, a
    /// class or strategy name, an option key, a method name or a number) is exactly
    /// one Gremlin token. So a variable such as `a).drop().V(b` cannot change the
    /// query. [`ToGremlin::to_gremlin`] alone does not do this check.
    ///
    /// # Errors
    ///
    /// Returns [`crate::ErrorKind::InvalidTraversal`] if a raw text is not one token.
    /// Returns the parse error if a method has wrong arguments, or if a step follows a
    /// terminal method. The spans of a parse error point into the text of
    /// [`ToGremlin::to_gremlin`].
    pub fn build(&self) -> crate::Result<Query> {
        check::check_steps(&self.chain)?;
        parse_built(&self.to_gremlin())
    }
}

impl Gremlin for GraphTraversal {
    fn push_step(mut self, step: Step) -> Self {
        self.chain.push(step);
        self
    }
}

impl ToGremlin for GraphTraversal {
    fn write_gremlin(&self, out: &mut String) {
        out.push('g');
        write_chain(out, &self.chain);
    }
}

impl fmt::Display for GraphTraversal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_gremlin())
    }
}

/// An anonymous traversal, as `__.out()` in Gremlin. The functions in [`__`] start one.
#[derive(Debug, Clone, PartialEq)]
pub struct AnonymousTraversal {
    /// The steps, in call order. Not empty after a function of [`__`].
    steps: Vec<Step>,
}

impl AnonymousTraversal {
    /// Returns an anonymous traversal without steps. The functions of [`__`] add the
    /// first step.
    pub(crate) fn empty() -> Self {
        Self { steps: Vec::new() }
    }

    /// Returns the traversal as an AST value: `__.` and the steps.
    fn into_ast(self) -> Traversal {
        Traversal {
            anonymous_root: true,
            steps: self.steps,
            span: Span::default(),
        }
    }
}

impl Gremlin for AnonymousTraversal {
    fn push_step(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }
}

impl ToGremlin for AnonymousTraversal {
    fn write_gremlin(&self, out: &mut String) {
        out.push_str("__");
        write_chain(out, &self.steps);
    }
}

impl fmt::Display for AnonymousTraversal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_gremlin())
    }
}

impl IntoValue for AnonymousTraversal {
    fn into_value(self) -> Value {
        value::spanless(ValueKind::Traversal(self.into_ast()))
    }
}
