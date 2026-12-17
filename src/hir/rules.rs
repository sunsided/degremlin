//! The typing rules of the steps: what each step accepts and produces.
//!
//! The rules are deliberately conservative. A step whose output depends on
//! data that the analysis cannot see produces [`TraverserType::Unknown`],
//! and an unknown input never causes a diagnostic.

use crate::ast::query::Step;
use crate::ast::value::ValueKind;
use crate::hir::types::{Requirement, TraverserType};

/// How the output type of a step follows from its input and its nested
/// traversals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// A fixed type.
    Fixed(TraverserType),
    /// The input type: filters and side effects.
    Identity,
    /// The join of the outputs of the nested traversals, as for `union`.
    Children,
    /// The join of the input and the outputs of the nested traversals, as
    /// for `optional` and `repeat`.
    InputOrChildren,
    /// The type of the labeled step that `select` reads.
    Select,
}

/// The steps that modify the step before them instead of processing
/// traversers themselves.
const MODULATORS: &[&str] = &[
    "by", "from", "to", "with", "option", "emit", "until", "times", "as",
];

/// Returns true if `step` is a modulator such as `by`. `to(Direction, …)`
/// is the adjacency step, not the modulator `to(String)`.
#[must_use]
pub(crate) fn is_modulator(step: &Step) -> bool {
    MODULATORS.contains(&step.name) && !is_to_direction(step)
}

/// Returns true for the adjacency step `to(Direction, labels…)`.
#[must_use]
pub(crate) fn is_to_direction(step: &Step) -> bool {
    step.name == "to" && step.args.first().is_some_and(|a| a.as_enum().is_some())
}

/// Returns true for the modulators that may come before the `repeat` they
/// modify, as in `until(…).repeat(…)`.
#[must_use]
pub(crate) fn is_loop_modulator(name: &str) -> bool {
    matches!(name, "emit" | "until" | "times")
}

/// Returns the traverser types that `step` accepts.
#[must_use]
pub(crate) fn requirement(step: &Step) -> Requirement {
    if is_to_direction(step) {
        return Requirement::Vertex;
    }

    match step.name {
        "out" | "in" | "both" | "outE" | "inE" | "bothE" | "toE" => Requirement::Vertex,
        "inV" | "outV" | "bothV" | "otherV" | "toV" => Requirement::Edge,
        "properties" | "values" | "valueMap" | "elementMap" | "propertyMap" | "id" | "label" => {
            Requirement::ElementLike
        }
        _ => Requirement::Any,
    }
}

/// Returns how the output type of `step` follows from its input.
#[must_use]
pub(crate) fn output(step: &Step, input: TraverserType) -> Output {
    use TraverserType as T;
    let fixed = Output::Fixed;
    if is_to_direction(step) {
        return fixed(T::Vertex);
    }

    match step.name {
        "V" | "out" | "in" | "both" | "inV" | "outV" | "bothV" | "otherV" | "toV" | "addV"
        | "mergeV" => fixed(T::Vertex),
        "E" | "outE" | "inE" | "bothE" | "toE" | "addE" | "mergeE" => fixed(T::Edge),
        "properties" => fixed(properties_output(input)),
        "key" | "label" | "asString" | "toUpper" | "toLower" | "trim" | "lTrim" | "rTrim"
        | "replace" | "substring" | "format" | "concat" | "conjoin" => fixed(T::String),
        "valueMap" | "elementMap" | "propertyMap" | "project" => fixed(T::Map),
        "group" | "groupCount" if step.args.is_empty() => fixed(T::Map),
        "tree" if step.args.is_empty() => fixed(T::Tree),
        "count" => fixed(T::Long),
        "sum" | "mean" | "math" | "loops" | "length" | "asNumber" | "dateDiff" => fixed(T::Number),
        "fold" | "split" => fixed(T::List),
        "path" | "shortestPath" => fixed(T::Path),
        "asBool" => fixed(T::Boolean),
        "asDate" | "dateAdd" => fixed(T::Date),
        "constant" => fixed(step.args.first().map_or(T::Unknown, literal_type)),
        "map" | "flatMap" | "local" | "union" | "coalesce" | "choose" | "branch" => {
            Output::Children
        }
        "optional" | "repeat" => Output::InputOrChildren,
        "select" => Output::Select,
        _ if is_identity(step) => Output::Identity,
        _ => fixed(T::Unknown),
    }
}

/// Returns the output type of `properties()` for `input`.
fn properties_output(input: TraverserType) -> TraverserType {
    match input {
        TraverserType::Vertex => TraverserType::VertexProperty,
        TraverserType::Edge | TraverserType::VertexProperty => TraverserType::Property,
        _ => TraverserType::Unknown,
    }
}

/// Returns true for the steps that pass their traversers on unchanged:
/// filters, side effects and mutations of the current element.
fn is_identity(step: &Step) -> bool {
    matches!(
        step.name,
        "has"
            | "hasId"
            | "hasKey"
            | "hasLabel"
            | "hasNot"
            | "hasValue"
            | "is"
            | "where"
            | "filter"
            | "and"
            | "or"
            | "not"
            | "dedup"
            | "limit"
            | "tail"
            | "range"
            | "skip"
            | "sample"
            | "coin"
            | "simplePath"
            | "cyclicPath"
            | "timeLimit"
            | "identity"
            | "barrier"
            | "order"
            | "sideEffect"
            | "aggregate"
            | "property"
            | "drop"
            | "addLabel"
            | "dropLabel"
            | "dropLabels"
            | "fail"
            | "discard"
            | "none"
            | "all"
            | "any"
            | "subgraph"
            | "pageRank"
            | "peerPressure"
            | "connectedComponent"
            | "group"
            | "groupCount"
            | "tree"
    ) || (step.name == "sack" && !step.args.is_empty())
}

/// Returns the traverser type of a constant value.
#[must_use]
pub(crate) fn literal_type(value: &crate::ast::value::Value) -> TraverserType {
    match &value.kind {
        ValueKind::String(_) => TraverserType::String,
        ValueKind::Number(_) => TraverserType::Number,
        ValueKind::Bool(_) => TraverserType::Boolean,
        ValueKind::Date(_) => TraverserType::Date,
        ValueKind::List(_) => TraverserType::List,
        ValueKind::Map(_) => TraverserType::Map,
        _ => TraverserType::Unknown,
    }
}

/// Returns the step that converts traversers of `found` into the type that
/// `step` needs, for a help note, such as `inV` before `out`.
#[must_use]
pub(crate) fn conversion_hint(step: &Step, found: TraverserType) -> Option<&'static str> {
    match (requirement(step), found) {
        (Requirement::Vertex, TraverserType::Edge) => Some(match step.name {
            "in" | "inE" => "outV",
            "both" | "bothE" => "otherV",
            _ => "inV",
        }),
        (Requirement::Edge, TraverserType::Vertex) => Some(match step.name {
            "outV" => "inE",
            "bothV" | "otherV" => "bothE",
            _ => "outE",
        }),
        _ => None,
    }
}
