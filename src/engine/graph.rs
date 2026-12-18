//! The interface between the engine and a graph store.

use std::fmt;

use super::object::{Element, Object, Property, VertexProperty};

/// Read access to a property graph.
///
/// The engine addresses vertices and edges by their [`Element`], whose id is a
/// Gremlin value such as `1L` or `"marko"`. A store that uses other handles
/// internally, such as petgraph node indices, maps the ids to its handles.
///
/// The methods return owned lists. The order of [`Graph::vertices`] and
/// [`Graph::edges`] is the order in which `g.V()` and `g.E()` return the elements.
pub trait Graph {
    /// Returns all vertices.
    fn vertices(&self) -> Vec<Element>;

    /// Returns all edges.
    fn edges(&self) -> Vec<Element>;

    /// Returns the vertex with the id `id`, if there is one.
    fn vertex(&self, id: &Object) -> Option<Element>;

    /// Returns the edge with the id `id`, if there is one.
    fn edge(&self, id: &Object) -> Option<Element>;

    /// Returns the properties of `vertex`. A key can occur more than once, for a
    /// property with the cardinality `list` or `set`.
    fn vertex_properties(&self, vertex: &Element) -> Vec<VertexProperty>;

    /// Returns the properties of `edge`. Each key occurs once.
    fn edge_properties(&self, edge: &Element) -> Vec<Property>;

    /// Returns the edges that go out of `vertex`.
    fn out_edges(&self, vertex: &Element) -> Vec<Element>;

    /// Returns the edges that go into `vertex`.
    fn in_edges(&self, vertex: &Element) -> Vec<Element>;

    /// Returns the out-vertex and the in-vertex of `edge`, if the edge exists.
    fn edge_vertices(&self, edge: &Element) -> Option<(Element, Element)>;
}

/// The cardinality of a vertex property, as in `property(list, "name", "x")`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cardinality {
    /// One value per key. A new value replaces the old values.
    Single,
    /// Any number of values per key, duplicates included.
    List,
    /// Any number of distinct values per key.
    Set,
}

/// Write access to a property graph. The mutation steps, such as `addV`, `property`
/// and `drop`, need it.
pub trait GraphMut: Graph {
    /// Adds a vertex with `label`, and with `id` if it is given. Otherwise the graph
    /// chooses the id.
    ///
    /// # Errors
    ///
    /// Returns an error if a vertex with the id exists, or if the store rejects the id.
    fn add_vertex(&mut self, id: Option<Object>, label: &str) -> Result<Element, GraphError>;

    /// Adds an edge with `label` from `out` to `into`, and with `id` if it is given.
    ///
    /// # Errors
    ///
    /// Returns an error if an edge with the id exists, or if a vertex does not exist.
    fn add_edge(
        &mut self,
        id: Option<Object>,
        label: &str,
        out: &Element,
        into: &Element,
    ) -> Result<Element, GraphError>;

    /// Adds the property `key` with `value` to `vertex`, with `cardinality`.
    ///
    /// # Errors
    ///
    /// Returns an error if the vertex does not exist.
    fn add_vertex_property(
        &mut self,
        vertex: &Element,
        cardinality: Cardinality,
        key: &str,
        value: Object,
    ) -> Result<(), GraphError>;

    /// Sets the property `key` of `edge` to `value`.
    ///
    /// # Errors
    ///
    /// Returns an error if the edge does not exist.
    fn set_edge_property(
        &mut self,
        edge: &Element,
        key: &str,
        value: Object,
    ) -> Result<(), GraphError>;

    /// Removes `vertex` and its edges.
    ///
    /// # Errors
    ///
    /// Returns an error if the store cannot remove the vertex.
    fn remove_vertex(&mut self, vertex: &Element) -> Result<(), GraphError>;

    /// Removes `edge`.
    ///
    /// # Errors
    ///
    /// Returns an error if the store cannot remove the edge.
    fn remove_edge(&mut self, edge: &Element) -> Result<(), GraphError>;

    /// Removes the vertex property `property`.
    ///
    /// # Errors
    ///
    /// Returns an error if the store cannot remove the property.
    fn remove_vertex_property(&mut self, property: &VertexProperty) -> Result<(), GraphError>;

    /// Removes the property `key` of `edge`.
    ///
    /// # Errors
    ///
    /// Returns an error if the store cannot remove the property.
    fn remove_edge_property(&mut self, edge: &Element, key: &str) -> Result<(), GraphError>;
}

/// An error of a graph store, such as a duplicate id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphError {
    /// What went wrong.
    pub message: String,
}

impl GraphError {
    /// Returns an error with `message`.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GraphError {}
