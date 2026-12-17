//! The typed abstract syntax tree of gremlin-lang.
//!
//! A [`Query`] holds [`Statement`]s. A statement is a traversal from `g`, a
//! source configuration, a transaction command or the empty query. A
//! traversal is a list of [`Step`]s, and every step argument is a typed
//! [`Value`]: a literal, an enum constant, a [`Predicate`], a nested
//! [`Traversal`] or a variable.
//!
//! Steps keep their name from the signature table ([`steps`]) and the index
//! of the overload that matched, so every step in an AST is a valid call of
//! a known Gremlin method.

pub(crate) mod build;
pub mod enums;
pub mod keywords;
pub mod predicate;
pub mod print;
pub mod query;
pub mod steps;
pub mod value;
pub mod visit;

pub use enums::{EnumKind, EnumValue};
pub use predicate::{Predicate, PredicateKind};
pub use print::ToGremlin;
pub use query::{
    Query, RootTraversal, Statement, StatementKind, Step, Traversal, TraversalSource, TxAction,
};
pub use steps::PredicateNamespace;
pub use value::{
    MapEntry, MapKey, Number, NumberKind, Strategy, StrategyOption, StringLiteral, Value, ValueKind,
};
pub use visit::{Visit, VisitMut};
