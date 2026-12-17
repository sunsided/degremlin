//! Traverser types and their lattice.
//!
//! [`TraverserType::Unknown`] is the top of the lattice: it stands for any
//! type. The analysis only reports a problem when a type is known for sure,
//! so `Unknown` never causes a diagnostic.

use std::fmt;

/// The type of the objects that traversers carry after a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum TraverserType {
    /// Any type: the analysis cannot tell.
    Unknown,
    /// A vertex.
    Vertex,
    /// An edge.
    Edge,
    /// A vertex property.
    VertexProperty,
    /// An edge property, or a meta-property of a vertex property.
    Property,
    /// A path, from `path()`.
    Path,
    /// A tree, from `tree()`.
    Tree,
    /// A map, such as from `valueMap()` or `project(…)`.
    Map,
    /// A list, such as from `fold()`.
    List,
    /// A string.
    String,
    /// A long integer, such as from `count()`.
    Long,
    /// A number of any numeric type.
    Number,
    /// A boolean.
    Boolean,
    /// A date.
    Date,
}

impl TraverserType {
    /// Returns the least upper bound of `self` and `other`: the type itself
    /// if both are equal, `Number` for two numeric types, and `Unknown`
    /// otherwise.
    #[must_use]
    pub fn join(self, other: TraverserType) -> TraverserType {
        use TraverserType::{Long, Number, Unknown};
        match (self, other) {
            (a, b) if a == b => a,
            (Long | Number, Long | Number) => Number,
            _ => Unknown,
        }
    }

    /// Joins all types of `types`. The join of no types is `Unknown`.
    #[must_use]
    pub fn join_all(types: impl IntoIterator<Item = TraverserType>) -> TraverserType {
        types
            .into_iter()
            .reduce(TraverserType::join)
            .unwrap_or(TraverserType::Unknown)
    }

    /// Returns true for graph elements and properties: the types whose
    /// properties, id and label a traversal can read.
    #[must_use]
    pub fn is_element_like(self) -> bool {
        matches!(
            self,
            TraverserType::Vertex
                | TraverserType::Edge
                | TraverserType::VertexProperty
                | TraverserType::Property
        )
    }
}

impl TraverserType {
    /// Returns the name of the type, such as `Vertex`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            TraverserType::Unknown => "Unknown",
            TraverserType::Vertex => "Vertex",
            TraverserType::Edge => "Edge",
            TraverserType::VertexProperty => "VertexProperty",
            TraverserType::Property => "Property",
            TraverserType::Path => "Path",
            TraverserType::Tree => "Tree",
            TraverserType::Map => "Map",
            TraverserType::List => "List",
            TraverserType::String => "String",
            TraverserType::Long => "Long",
            TraverserType::Number => "Number",
            TraverserType::Boolean => "Boolean",
            TraverserType::Date => "Date",
        }
    }
}

impl fmt::Display for TraverserType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The traverser types a step accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Requirement {
    /// Any type.
    Any,
    /// Vertices only, as for `out()`.
    Vertex,
    /// Edges only, as for `inV()`.
    Edge,
    /// Elements and properties, as for `values()`.
    ElementLike,
}

impl Requirement {
    /// Returns true if traversers of type `found` may enter the step. An
    /// unknown type always may.
    #[must_use]
    pub(crate) fn accepts(self, found: TraverserType) -> bool {
        match self {
            Requirement::Any => true,
            _ if found == TraverserType::Unknown => true,
            Requirement::Vertex => found == TraverserType::Vertex,
            Requirement::Edge => found == TraverserType::Edge,
            Requirement::ElementLike => found.is_element_like(),
        }
    }

    /// Returns the name of the required type for diagnostics.
    #[must_use]
    pub(crate) fn describe(self) -> &'static str {
        match self {
            Requirement::Any => "any",
            Requirement::Vertex => "Vertex",
            Requirement::Edge => "Edge",
            Requirement::ElementLike => "element or property",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TraverserType::{Edge, Long, Number, Unknown, Vertex};
    use super::*;

    #[test]
    fn join() {
        assert_eq!(Vertex.join(Vertex), Vertex);
        assert_eq!(Vertex.join(Edge), Unknown);
        assert_eq!(Long.join(Number), Number);
        assert_eq!(TraverserType::join_all([]), Unknown);
    }

    #[test]
    fn requirements() {
        assert!(Requirement::Vertex.accepts(Unknown));
        assert!(!Requirement::Vertex.accepts(Edge));
        assert!(Requirement::ElementLike.accepts(Edge));
    }
}
