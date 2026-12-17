//! The method signature table, generated from `Gremlin.g4`.
//!
//! Each [`Method`] lists the overloads of one method in the order of the
//! grammar alternatives. `tests/grammar_coverage.rs` derives the same table
//! from the vendored grammar and fails on any difference.

use super::Kind::{
    Arg, Barrier, BiFunction, Bool, Cardinality, Class, Column, Date, Direction, Dt, Function,
    GType, GeoArg, Int, IntArg, Lit, Map, MapArg, MapNullArg, Merge, Num, Order, Pop, Pred, Scope,
    Str, StrArg, StrNull, StrNullArg, Strategy, T, Trav, WithKey, WithValue,
};
use super::Param::{Many, One};
use super::{Method, Predicate, PredicateNamespace};

/// The traversal source methods, such as `withSack`.
///
/// Generated from the `traversalSourceSelfMethod` rule of `Gremlin.g4`.
pub(crate) const SOURCE_METHODS: &[Method] = &[
    Method {
        name: "withBulk",
        overloads: &[&[One(Bool)]],
    },
    Method {
        name: "withPath",
        overloads: &[&[]],
    },
    Method {
        name: "withSack",
        overloads: &[&[One(Lit)], &[One(Lit), One(BiFunction)]],
    },
    Method {
        name: "withSideEffect",
        overloads: &[
            &[One(Str), One(Lit)],
            &[One(Str), One(Lit), One(BiFunction)],
        ],
    },
    Method {
        name: "withStrategies",
        overloads: &[&[One(Strategy), Many(Strategy)]],
    },
    Method {
        name: "withoutStrategies",
        overloads: &[&[One(Class), Many(Class)]],
    },
    Method {
        name: "with",
        overloads: &[&[One(Str)], &[One(Str), One(Lit)]],
    },
];

/// The methods that start a traversal from `g`, such as `V`.
///
/// Generated from the `traversalSourceSpawnMethod` rule of `Gremlin.g4`.
pub(crate) const SPAWN_METHODS: &[Method] = &[
    Method {
        name: "addE",
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Method {
        name: "addV",
        overloads: &[&[], &[One(StrArg), Many(StrArg)], &[One(Trav), Many(Trav)]],
    },
    Method {
        name: "E",
        overloads: &[&[Many(Arg)], &[One(Trav)]],
    },
    Method {
        name: "V",
        overloads: &[&[Many(Arg)], &[One(Trav)]],
    },
    Method {
        name: "mergeE",
        overloads: &[&[One(MapNullArg)], &[One(Trav)]],
    },
    Method {
        name: "mergeV",
        overloads: &[&[One(MapNullArg)], &[One(Trav)]],
    },
    Method {
        name: "inject",
        overloads: &[&[Many(Lit)]],
    },
    Method {
        name: "io",
        overloads: &[&[One(Str)]],
    },
    Method {
        name: "call",
        overloads: &[
            &[],
            &[One(Str)],
            &[One(Str), One(MapArg)],
            &[One(Str), One(Trav)],
            &[One(Str), One(MapArg), One(Trav)],
        ],
    },
    Method {
        name: "union",
        overloads: &[&[Many(Trav)]],
    },
    Method {
        name: "match",
        overloads: &[&[One(Str)], &[One(Str), One(Map)]],
    },
];

/// The steps of a traversal, such as `out`.
///
/// Generated from the `traversalMethod` rule of `Gremlin.g4`.
pub(crate) const STEPS: &[Method] = &[
    Method {
        name: "V",
        overloads: &[&[Many(Arg)], &[One(Trav)]],
    },
    Method {
        name: "E",
        overloads: &[&[Many(Arg)], &[One(Trav)]],
    },
    Method {
        name: "addE",
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Method {
        name: "addV",
        overloads: &[&[], &[One(StrArg), Many(StrArg)], &[One(Trav), Many(Trav)]],
    },
    Method {
        name: "mergeE",
        overloads: &[&[], &[One(MapNullArg)], &[One(Trav)]],
    },
    Method {
        name: "mergeV",
        overloads: &[&[], &[One(MapNullArg)], &[One(Trav)]],
    },
    Method {
        name: "aggregate",
        overloads: &[&[One(Str)]],
    },
    Method {
        name: "all",
        overloads: &[&[One(Pred)]],
    },
    Method {
        name: "and",
        overloads: &[&[Many(Trav)]],
    },
    Method {
        name: "any",
        overloads: &[&[One(Pred)]],
    },
    Method {
        name: "as",
        overloads: &[&[One(Str), Many(StrNull)]],
    },
    Method {
        name: "barrier",
        overloads: &[&[One(Barrier)], &[], &[One(Int)]],
    },
    Method {
        name: "both",
        overloads: &[&[Many(StrNullArg)]],
    },
    Method {
        name: "bothE",
        overloads: &[&[Many(StrNullArg)]],
    },
    Method {
        name: "bothV",
        overloads: &[&[]],
    },
    Method {
        name: "branch",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "by",
        overloads: &[
            &[One(Order)],
            &[],
            &[One(Function)],
            &[One(Function), One(Order)],
            &[One(Order)],
            &[One(Str)],
            &[One(Str), One(Order)],
            &[One(T)],
            &[One(Trav)],
            &[One(Trav), One(Order)],
        ],
    },
    Method {
        name: "cap",
        overloads: &[&[One(Str), Many(StrNull)]],
    },
    Method {
        name: "choose",
        overloads: &[
            &[One(Function)],
            &[One(Pred), One(Trav)],
            &[One(Pred), One(Trav), One(Trav)],
            &[One(Trav)],
            &[One(Trav), One(Trav)],
            &[One(Trav), One(Trav), One(Trav)],
        ],
    },
    Method {
        name: "coalesce",
        overloads: &[&[Many(Trav)]],
    },
    Method {
        name: "coin",
        overloads: &[&[One(Num)]],
    },
    Method {
        name: "conjoin",
        overloads: &[&[One(Str)]],
    },
    Method {
        name: "connectedComponent",
        overloads: &[&[]],
    },
    Method {
        name: "constant",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "count",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "cyclicPath",
        overloads: &[&[]],
    },
    Method {
        name: "dedup",
        overloads: &[&[One(Scope), Many(StrNull)], &[Many(StrNull)]],
    },
    Method {
        name: "difference",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "discard",
        overloads: &[&[]],
    },
    Method {
        name: "disjunct",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "drop",
        overloads: &[&[]],
    },
    Method {
        name: "elementMap",
        overloads: &[&[Many(StrNull)]],
    },
    Method {
        name: "emit",
        overloads: &[&[], &[One(Pred)], &[One(Trav)]],
    },
    Method {
        name: "filter",
        overloads: &[&[One(Pred)], &[One(Trav)]],
    },
    Method {
        name: "flatMap",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "fold",
        overloads: &[&[], &[One(Lit), One(BiFunction)]],
    },
    Method {
        name: "from",
        overloads: &[&[One(Str)], &[One(Trav)]],
    },
    Method {
        name: "group",
        overloads: &[&[], &[One(Str)]],
    },
    Method {
        name: "groupCount",
        overloads: &[&[], &[One(Str)]],
    },
    Method {
        name: "has",
        overloads: &[
            &[One(StrNull)],
            &[One(StrNull), One(Arg)],
            &[One(StrNull), One(Pred)],
            &[One(StrNull), One(Trav)],
            &[One(StrNullArg), One(StrNull), One(Arg)],
            &[One(StrNullArg), One(StrNull), One(Pred)],
            &[One(StrNullArg), One(StrNull), One(Trav)],
            &[One(T), One(Arg)],
            &[One(T), One(Pred)],
            &[One(T), One(Trav)],
        ],
    },
    Method {
        name: "hasId",
        overloads: &[&[One(Arg), Many(Arg)], &[One(Pred)]],
    },
    Method {
        name: "hasKey",
        overloads: &[&[One(Pred)], &[One(StrNull), Many(StrNull)], &[One(Trav)]],
    },
    Method {
        name: "hasLabel",
        overloads: &[
            &[One(Pred)],
            &[One(StrNullArg), Many(StrNullArg)],
            &[One(Trav)],
        ],
    },
    Method {
        name: "hasNot",
        overloads: &[&[One(StrNull)]],
    },
    Method {
        name: "hasValue",
        overloads: &[&[One(Arg), Many(Arg)], &[One(Pred)], &[One(Trav)]],
    },
    Method {
        name: "id",
        overloads: &[&[]],
    },
    Method {
        name: "identity",
        overloads: &[&[]],
    },
    Method {
        name: "in",
        overloads: &[&[Many(StrNullArg)]],
    },
    Method {
        name: "inE",
        overloads: &[&[Many(StrNullArg)]],
    },
    Method {
        name: "intersect",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "inV",
        overloads: &[&[]],
    },
    Method {
        name: "index",
        overloads: &[&[]],
    },
    Method {
        name: "inject",
        overloads: &[&[Many(Lit)]],
    },
    Method {
        name: "is",
        overloads: &[&[One(Arg)], &[One(Pred)]],
    },
    Method {
        name: "key",
        overloads: &[&[]],
    },
    Method {
        name: "label",
        overloads: &[&[]],
    },
    Method {
        name: "limit",
        overloads: &[&[One(Scope), One(IntArg)], &[One(IntArg)]],
    },
    Method {
        name: "local",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "loops",
        overloads: &[&[], &[One(Str)]],
    },
    Method {
        name: "map",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "match",
        overloads: &[&[Many(Trav)], &[One(Str)], &[One(Str), One(Map)]],
    },
    Method {
        name: "math",
        overloads: &[&[One(Str)]],
    },
    Method {
        name: "max",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "mean",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "min",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "none",
        overloads: &[&[One(Pred)]],
    },
    Method {
        name: "not",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "option",
        overloads: &[
            &[One(Pred), One(Trav)],
            &[One(Merge), One(MapNullArg)],
            &[One(Merge), One(MapNullArg), One(Cardinality)],
            &[One(Merge), One(Trav)],
            &[One(Arg), One(Trav)],
            &[One(Trav)],
        ],
    },
    Method {
        name: "optional",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "or",
        overloads: &[&[Many(Trav)]],
    },
    Method {
        name: "order",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "otherV",
        overloads: &[&[]],
    },
    Method {
        name: "out",
        overloads: &[&[Many(StrNullArg)]],
    },
    Method {
        name: "outE",
        overloads: &[&[Many(StrNullArg)]],
    },
    Method {
        name: "outV",
        overloads: &[&[]],
    },
    Method {
        name: "pageRank",
        overloads: &[&[], &[One(Num)]],
    },
    Method {
        name: "path",
        overloads: &[&[]],
    },
    Method {
        name: "peerPressure",
        overloads: &[&[]],
    },
    Method {
        name: "profile",
        overloads: &[&[], &[One(Str)]],
    },
    Method {
        name: "project",
        overloads: &[&[One(Str), Many(StrNull)]],
    },
    Method {
        name: "properties",
        overloads: &[&[Many(StrNull)]],
    },
    Method {
        name: "property",
        overloads: &[
            &[One(Cardinality), One(Lit), One(Arg), Many(Arg)],
            &[One(Cardinality), One(Lit), One(Trav)],
            &[One(Cardinality), One(MapNullArg)],
            &[One(Lit), One(Arg), Many(Arg)],
            &[One(Lit), One(Trav)],
            &[One(MapNullArg)],
            &[One(Trav)],
        ],
    },
    Method {
        name: "propertyMap",
        overloads: &[&[Many(StrNull)]],
    },
    Method {
        name: "range",
        overloads: &[
            &[One(Scope), One(IntArg), One(IntArg)],
            &[One(IntArg), One(IntArg)],
        ],
    },
    Method {
        name: "read",
        overloads: &[&[]],
    },
    Method {
        name: "repeat",
        overloads: &[&[One(Str), One(Trav)], &[One(Trav)]],
    },
    Method {
        name: "sack",
        overloads: &[&[One(BiFunction)], &[]],
    },
    Method {
        name: "sample",
        overloads: &[&[One(Scope), One(Int)], &[One(Int)]],
    },
    Method {
        name: "select",
        overloads: &[
            &[One(Column)],
            &[One(Pop), One(Str)],
            &[One(Pop), One(Str), One(Str), Many(StrNull)],
            &[One(Pop), One(Trav)],
            &[One(Str)],
            &[One(Str), One(Str), Many(StrNull)],
            &[One(Trav)],
        ],
    },
    Method {
        name: "combine",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "product",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "merge",
        overloads: &[&[One(Lit)]],
    },
    Method {
        name: "shortestPath",
        overloads: &[&[]],
    },
    Method {
        name: "sideEffect",
        overloads: &[&[One(Trav)]],
    },
    Method {
        name: "simplePath",
        overloads: &[&[]],
    },
    Method {
        name: "skip",
        overloads: &[&[One(Scope), One(IntArg)], &[One(IntArg)]],
    },
    Method {
        name: "subgraph",
        overloads: &[&[One(Str)]],
    },
    Method {
        name: "sum",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "tail",
        overloads: &[
            &[],
            &[One(Scope)],
            &[One(Scope), One(IntArg)],
            &[One(IntArg)],
        ],
    },
    Method {
        name: "fail",
        overloads: &[&[], &[One(Str)]],
    },
    Method {
        name: "timeLimit",
        overloads: &[&[One(Int)]],
    },
    Method {
        name: "times",
        overloads: &[&[One(Int)]],
    },
    Method {
        name: "to",
        overloads: &[
            &[One(Direction), Many(StrNullArg)],
            &[One(Str)],
            &[One(Trav)],
        ],
    },
    Method {
        name: "toE",
        overloads: &[&[One(Direction), Many(StrNullArg)]],
    },
    Method {
        name: "toV",
        overloads: &[&[One(Direction)]],
    },
    Method {
        name: "tree",
        overloads: &[&[], &[One(Str)]],
    },
    Method {
        name: "unfold",
        overloads: &[&[]],
    },
    Method {
        name: "union",
        overloads: &[&[Many(Trav)]],
    },
    Method {
        name: "until",
        overloads: &[&[One(Pred)], &[One(Trav)]],
    },
    Method {
        name: "value",
        overloads: &[&[]],
    },
    Method {
        name: "valueMap",
        overloads: &[&[Many(StrNull)], &[One(Bool), Many(StrNull)]],
    },
    Method {
        name: "values",
        overloads: &[&[Many(StrNull)]],
    },
    Method {
        name: "where",
        overloads: &[&[One(Pred)], &[One(Str), One(Pred)], &[One(Trav)]],
    },
    Method {
        name: "with",
        overloads: &[&[One(WithKey)], &[One(WithKey), One(WithValue)]],
    },
    Method {
        name: "write",
        overloads: &[&[]],
    },
    Method {
        name: "element",
        overloads: &[&[]],
    },
    Method {
        name: "call",
        overloads: &[
            &[One(Str)],
            &[One(Str), One(MapArg)],
            &[One(Str), One(Trav)],
            &[One(Str), One(MapArg), One(Trav)],
        ],
    },
    Method {
        name: "concat",
        overloads: &[&[One(Trav), Many(Trav)], &[Many(StrNull)]],
    },
    Method {
        name: "asString",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "format",
        overloads: &[&[One(Str)]],
    },
    Method {
        name: "toUpper",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "toLower",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "length",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "trim",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "lTrim",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "rTrim",
        overloads: &[&[], &[One(Scope)]],
    },
    Method {
        name: "reverse",
        overloads: &[&[]],
    },
    Method {
        name: "replace",
        overloads: &[
            &[One(StrNull), One(StrNull)],
            &[One(Scope), One(StrNull), One(StrNull)],
        ],
    },
    Method {
        name: "split",
        overloads: &[&[One(StrNull)], &[One(Scope), One(StrNull)]],
    },
    Method {
        name: "substring",
        overloads: &[
            &[One(Int)],
            &[One(Scope), One(Int)],
            &[One(Int), One(Int)],
            &[One(Scope), One(Int), One(Int)],
        ],
    },
    Method {
        name: "asBool",
        overloads: &[&[]],
    },
    Method {
        name: "asDate",
        overloads: &[&[]],
    },
    Method {
        name: "dateAdd",
        overloads: &[&[One(Dt), One(Int)]],
    },
    Method {
        name: "dateDiff",
        overloads: &[&[One(Trav)], &[One(Date)]],
    },
    Method {
        name: "asNumber",
        overloads: &[&[], &[One(GType)]],
    },
    Method {
        name: "labels",
        overloads: &[&[]],
    },
    Method {
        name: "addLabel",
        overloads: &[&[One(Str), Many(Str)], &[One(Trav), Many(Trav)]],
    },
    Method {
        name: "dropLabels",
        overloads: &[&[]],
    },
    Method {
        name: "dropLabel",
        overloads: &[&[One(Str), Many(Str)], &[One(Trav), Many(Trav)]],
    },
];

/// The methods that end a traversal, such as `toList`.
///
/// Generated from the `traversalTerminalMethod` rule of `Gremlin.g4`.
pub(crate) const TERMINAL_METHODS: &[Method] = &[
    Method {
        name: "explain",
        overloads: &[&[]],
    },
    Method {
        name: "iterate",
        overloads: &[&[]],
    },
    Method {
        name: "hasNext",
        overloads: &[&[]],
    },
    Method {
        name: "tryNext",
        overloads: &[&[]],
    },
    Method {
        name: "next",
        overloads: &[&[], &[One(Int)]],
    },
    Method {
        name: "toList",
        overloads: &[&[]],
    },
    Method {
        name: "toSet",
        overloads: &[&[]],
    },
    Method {
        name: "toBulkSet",
        overloads: &[&[]],
    },
];

/// The predicates of `P`, `TextP` and `GeoP`.
///
/// Generated from the `traversalPredicate` rule of `Gremlin.g4`.
pub(crate) const PREDICATES: &[Predicate] = &[
    Predicate {
        name: "eq",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "neq",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "lt",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "lte",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "gt",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "gte",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "inside",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg), One(Arg)], &[One(Trav), One(Trav)]],
    },
    Predicate {
        name: "outside",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg), One(Arg)], &[One(Trav), One(Trav)]],
    },
    Predicate {
        name: "between",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Arg), One(Arg)], &[One(Trav), One(Trav)]],
    },
    Predicate {
        name: "typeOf",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(GType)], &[One(Str)]],
    },
    Predicate {
        name: "within",
        namespace: PredicateNamespace::P,
        overloads: &[&[], &[Many(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "without",
        namespace: PredicateNamespace::P,
        overloads: &[&[], &[Many(Arg)], &[One(Trav)]],
    },
    Predicate {
        name: "not",
        namespace: PredicateNamespace::P,
        overloads: &[&[One(Pred)]],
    },
    Predicate {
        name: "startingWith",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Predicate {
        name: "notStartingWith",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Predicate {
        name: "endingWith",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Predicate {
        name: "notEndingWith",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Predicate {
        name: "containing",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Predicate {
        name: "notContaining",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)], &[One(Trav)]],
    },
    Predicate {
        name: "regex",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)]],
    },
    Predicate {
        name: "notRegex",
        namespace: PredicateNamespace::TextP,
        overloads: &[&[One(StrArg)]],
    },
    Predicate {
        name: "geoWithin",
        namespace: PredicateNamespace::GeoP,
        overloads: &[&[One(GeoArg)], &[One(Trav)]],
    },
    Predicate {
        name: "geoContains",
        namespace: PredicateNamespace::GeoP,
        overloads: &[&[One(GeoArg)], &[One(Trav)]],
    },
];
