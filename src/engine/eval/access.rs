//! Reading elements: properties, ids, labels and adjacent elements.

use super::{Interp, invalid};
use crate::engine::EngineError;
use crate::engine::object::{Element, Object, Token};

/// The direction of an adjacency step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Along the out-edges: `out`, `outE`.
    Out,
    /// Along the in-edges: `in`, `inE`.
    In,
    /// Along both: `both`, `bothE`.
    Both,
}

impl Interp<'_> {
    /// Returns the properties of `object` whose key is in `keys`, or all if `keys` is
    /// empty: vertex properties for a vertex and properties for an edge.
    pub(crate) fn properties(
        &self,
        object: &Object,
        keys: &[String],
    ) -> Result<Vec<Object>, EngineError> {
        let wanted = |key: &str| keys.is_empty() || keys.iter().any(|k| k == key);
        match object {
            Object::Vertex(v) => Ok(self
                .graph()
                .vertex_properties(v)
                .into_iter()
                .filter(|p| wanted(&p.key))
                .map(|p| Object::VertexProperty(Box::new(p)))
                .collect()),
            Object::Edge(e) => Ok(self
                .graph()
                .edge_properties(e)
                .into_iter()
                .filter(|p| wanted(&p.key))
                .map(|p| Object::Property(Box::new(p)))
                .collect()),
            Object::VertexProperty(_) => Ok(Vec::new()),
            other => Err(invalid(format!("{other} has no properties"))),
        }
    }

    /// Returns the property values of `object` whose key is in `keys`, or all values
    /// if `keys` is empty.
    pub(crate) fn property_values(
        &self,
        object: &Object,
        keys: &[String],
    ) -> Result<Vec<Object>, EngineError> {
        Ok(self
            .properties(object, keys)?
            .into_iter()
            .filter_map(|p| property_value(&p))
            .collect())
    }

    /// Returns the first value of the property `key` of `object`, if it has one. A map
    /// gives the value of the key `key`.
    pub(crate) fn property_value(&self, object: &Object, key: &str) -> Option<Object> {
        match object {
            Object::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v.clone()),
            Object::Vertex(_) | Object::Edge(_) => self
                .property_values(object, &[key.to_string()])
                .ok()
                .and_then(|values| values.into_iter().next()),
            _ => None,
        }
    }

    /// Returns the edges of `vertex` in `direction` whose label is in `labels`, or all
    /// edges if `labels` is empty.
    pub(crate) fn adjacent_edges(
        &self,
        vertex: &Element,
        direction: Direction,
        labels: &[String],
    ) -> Vec<Element> {
        let graph = self.graph();
        let mut edges = match direction {
            Direction::Out => graph.out_edges(vertex),
            Direction::In => graph.in_edges(vertex),
            Direction::Both => {
                let mut edges = graph.out_edges(vertex);
                edges.extend(graph.in_edges(vertex));
                edges
            }
        };
        if !labels.is_empty() {
            edges.retain(|e| labels.contains(&e.label));
        }

        edges
    }

    /// Returns the vertices adjacent to `vertex` in `direction` over the edges whose
    /// label is in `labels`. A vertex appears once per edge.
    pub(crate) fn adjacent_vertices(
        &self,
        vertex: &Element,
        direction: Direction,
        labels: &[String],
    ) -> Vec<Element> {
        let graph = self.graph();
        let mut vertices = Vec::new();
        for (dir, edges) in [
            (Direction::Out, Direction::Out),
            (Direction::In, Direction::In),
        ]
        .into_iter()
        .filter(|(d, _)| direction == Direction::Both || *d == direction)
        .map(|(d, e)| (d, self.adjacent_edges(vertex, e, labels)))
        {
            for edge in edges {
                if let Some((out, into)) = graph.edge_vertices(&edge) {
                    vertices.push(if dir == Direction::Out { into } else { out });
                }
            }
        }

        vertices
    }

    /// Returns the vertices of `edge` in `direction`: the out-vertex for `Out`, the
    /// in-vertex for `In`, both for `Both`.
    pub(crate) fn edge_ends(&self, edge: &Element, direction: Direction) -> Vec<Element> {
        match (self.graph().edge_vertices(edge), direction) {
            (Some((out, _)), Direction::Out) => vec![out],
            (Some((_, into)), Direction::In) => vec![into],
            (Some((out, into)), Direction::Both) => vec![out, into],
            (None, _) => Vec::new(),
        }
    }
}

/// Returns the value of a vertex property or a property object.
pub(crate) fn property_value(object: &Object) -> Option<Object> {
    match object {
        Object::VertexProperty(p) => Some(p.value.clone()),
        Object::Property(p) => Some(p.value.clone()),
        _ => None,
    }
}

/// Returns the key of a vertex property or a property object.
pub(crate) fn property_key(object: &Object) -> Option<&str> {
    match object {
        Object::VertexProperty(p) => Some(&p.key),
        Object::Property(p) => Some(&p.key),
        _ => None,
    }
}

/// Returns the value of the token `token` for `object`, as for `by(T.id)`.
pub(crate) fn token_value(object: &Object, token: Token) -> Option<Object> {
    match (token, object) {
        (Token::Id, Object::Vertex(e) | Object::Edge(e)) => Some((*e.id).clone()),
        (Token::Id, Object::VertexProperty(p)) => Some(p.id.clone()),
        (Token::Label, Object::Vertex(e) | Object::Edge(e)) => {
            Some(Object::String(e.label.clone()))
        }
        (Token::Label | Token::Key, Object::VertexProperty(p)) => {
            Some(Object::String(p.key.clone()))
        }
        (Token::Key, Object::Property(p)) => Some(Object::String(p.key.clone())),
        (Token::Value, Object::VertexProperty(p)) => Some(p.value.clone()),
        (Token::Value, Object::Property(p)) => Some(p.value.clone()),
        _ => None,
    }
}
