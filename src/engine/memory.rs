//! An in-memory property graph: the reference store of the engine.

use super::graph::{Cardinality, Graph, GraphError, GraphMut};
use super::object::{Element, Object, Property, VertexProperty};

/// A vertex of a [`MemoryGraph`].
#[derive(Debug, Clone)]
struct VertexData {
    /// The vertex.
    element: Element,
    /// The properties: id, key and value, in insertion order.
    properties: Vec<(Object, String, Object)>,
}

/// An edge of a [`MemoryGraph`].
#[derive(Debug, Clone)]
struct EdgeData {
    /// The edge.
    element: Element,
    /// The out-vertex.
    out: Element,
    /// The in-vertex.
    into: Element,
    /// The properties: key and value, in insertion order.
    properties: Vec<(String, Object)>,
}

/// A property graph in memory. It implements [`Graph`] and [`GraphMut`].
///
/// Lookups by id scan the vertices or edges, so they take time in proportion to the
/// size of the graph. The store is for tests, examples and small graphs.
#[derive(Debug, Clone, Default)]
pub struct MemoryGraph {
    /// The vertices, in insertion order.
    vertices: Vec<VertexData>,
    /// The edges, in insertion order.
    edges: Vec<EdgeData>,
    /// The last id that the graph gave to an element or a vertex property without an
    /// id. `None` before the first one. The ids start at `0`, as in `TinkerGraph`.
    last_id: Option<i64>,
}

/// The kinds of objects that have ids. Each kind has its own id space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdKind {
    /// A vertex.
    Vertex,
    /// An edge.
    Edge,
    /// A vertex property.
    Property,
}

impl MemoryGraph {
    /// Returns an empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of vertices.
    #[must_use]
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    /// Returns the number of edges.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Returns a new `Long` id that no object of `kind` uses.
    fn fresh_id(&mut self, kind: IdKind) -> Object {
        loop {
            let next = self.last_id.map_or(0, |id| id.saturating_add(1));
            self.last_id = Some(next);
            let id = Object::Long(next);
            if !self.uses_id(kind, &id) {
                return id;
            }
        }
    }

    /// Returns true if an object of `kind` has the id `id`.
    fn uses_id(&self, kind: IdKind, id: &Object) -> bool {
        match kind {
            IdKind::Vertex => self
                .vertices
                .iter()
                .any(|v| v.element.id.compares_equal(id)),
            IdKind::Edge => self.edges.iter().any(|e| e.element.id.compares_equal(id)),
            IdKind::Property => self
                .vertices
                .iter()
                .any(|v| v.properties.iter().any(|(pid, _, _)| pid == id)),
        }
    }

    /// Returns the vertex data of `vertex`.
    fn vertex_data(&mut self, vertex: &Element) -> Result<&mut VertexData, GraphError> {
        self.vertices
            .iter_mut()
            .find(|v| v.element == *vertex)
            .ok_or_else(|| GraphError::new(format!("vertex {} does not exist", vertex.id)))
    }

    /// Returns the edge data of `edge`.
    fn edge_data(&mut self, edge: &Element) -> Result<&mut EdgeData, GraphError> {
        self.edges
            .iter_mut()
            .find(|e| e.element == *edge)
            .ok_or_else(|| GraphError::new(format!("edge {} does not exist", edge.id)))
    }
}

impl Graph for MemoryGraph {
    fn vertices(&self) -> Vec<Element> {
        self.vertices.iter().map(|v| v.element.clone()).collect()
    }

    fn edges(&self) -> Vec<Element> {
        self.edges.iter().map(|e| e.element.clone()).collect()
    }

    fn vertex(&self, id: &Object) -> Option<Element> {
        self.vertices
            .iter()
            .find(|v| *v.element.id == *id)
            .map(|v| v.element.clone())
    }

    fn edge(&self, id: &Object) -> Option<Element> {
        self.edges
            .iter()
            .find(|e| *e.element.id == *id)
            .map(|e| e.element.clone())
    }

    fn vertex_properties(&self, vertex: &Element) -> Vec<VertexProperty> {
        let Some(data) = self.vertices.iter().find(|v| v.element == *vertex) else {
            return Vec::new();
        };

        data.properties
            .iter()
            .map(|(id, key, value)| VertexProperty {
                id: id.clone(),
                key: key.clone(),
                value: value.clone(),
                vertex: data.element.clone(),
            })
            .collect()
    }

    fn edge_properties(&self, edge: &Element) -> Vec<Property> {
        let Some(data) = self.edges.iter().find(|e| e.element == *edge) else {
            return Vec::new();
        };

        data.properties
            .iter()
            .map(|(key, value)| Property {
                key: key.clone(),
                value: value.clone(),
                edge: data.element.clone(),
            })
            .collect()
    }

    fn out_edges(&self, vertex: &Element) -> Vec<Element> {
        self.edges
            .iter()
            .filter(|e| e.out == *vertex)
            .map(|e| e.element.clone())
            .collect()
    }

    fn in_edges(&self, vertex: &Element) -> Vec<Element> {
        self.edges
            .iter()
            .filter(|e| e.into == *vertex)
            .map(|e| e.element.clone())
            .collect()
    }

    fn edge_vertices(&self, edge: &Element) -> Option<(Element, Element)> {
        self.edges
            .iter()
            .find(|e| e.element == *edge)
            .map(|e| (e.out.clone(), e.into.clone()))
    }
}

impl GraphMut for MemoryGraph {
    fn add_vertex(&mut self, id: Option<Object>, label: &str) -> Result<Element, GraphError> {
        let id = match id {
            Some(id) if self.uses_id(IdKind::Vertex, &id) => {
                return Err(GraphError::new(format!(
                    "vertex with id {id} already exists"
                )));
            }
            Some(id) => id,
            None => self.fresh_id(IdKind::Vertex),
        };
        let element = Element::new(id, label);
        self.vertices.push(VertexData {
            element: element.clone(),
            properties: Vec::new(),
        });

        Ok(element)
    }

    fn add_edge(
        &mut self,
        id: Option<Object>,
        label: &str,
        out: &Element,
        into: &Element,
    ) -> Result<Element, GraphError> {
        for vertex in [out, into] {
            if self.vertex(&vertex.id).is_none() {
                return Err(GraphError::new(format!(
                    "vertex {} does not exist",
                    vertex.id
                )));
            }
        }

        let id = match id {
            Some(id) if self.uses_id(IdKind::Edge, &id) => {
                return Err(GraphError::new(format!("edge with id {id} already exists")));
            }
            Some(id) => id,
            None => self.fresh_id(IdKind::Edge),
        };
        let element = Element::new(id, label);
        self.edges.push(EdgeData {
            element: element.clone(),
            out: out.clone(),
            into: into.clone(),
            properties: Vec::new(),
        });

        Ok(element)
    }

    fn add_vertex_property(
        &mut self,
        vertex: &Element,
        cardinality: Cardinality,
        key: &str,
        value: Object,
    ) -> Result<(), GraphError> {
        let id = self.fresh_id(IdKind::Property);
        let data = self.vertex_data(vertex)?;
        match cardinality {
            Cardinality::Single => data.properties.retain(|(_, k, _)| k != key),
            Cardinality::Set => {
                if data
                    .properties
                    .iter()
                    .any(|(_, k, v)| k == key && *v == value)
                {
                    return Ok(());
                }
            }
            Cardinality::List => {}
        }

        data.properties.push((id, key.to_string(), value));
        Ok(())
    }

    fn set_edge_property(
        &mut self,
        edge: &Element,
        key: &str,
        value: Object,
    ) -> Result<(), GraphError> {
        let data = self.edge_data(edge)?;
        match data.properties.iter_mut().find(|(k, _)| k == key) {
            Some(entry) => entry.1 = value,
            None => data.properties.push((key.to_string(), value)),
        }

        Ok(())
    }

    fn remove_vertex(&mut self, vertex: &Element) -> Result<(), GraphError> {
        self.vertices.retain(|v| v.element != *vertex);
        self.edges.retain(|e| e.out != *vertex && e.into != *vertex);
        Ok(())
    }

    fn remove_edge(&mut self, edge: &Element) -> Result<(), GraphError> {
        self.edges.retain(|e| e.element != *edge);
        Ok(())
    }

    fn remove_vertex_property(&mut self, property: &VertexProperty) -> Result<(), GraphError> {
        let data = self.vertex_data(&property.vertex)?;
        data.properties.retain(|(id, _, _)| *id != property.id);
        Ok(())
    }

    fn remove_edge_property(&mut self, edge: &Element, key: &str) -> Result<(), GraphError> {
        let data = self.edge_data(edge)?;
        data.properties.retain(|(k, _)| k != key);
        Ok(())
    }
}
