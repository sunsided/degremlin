//! The steps that change the graph: `addV`, `addE`, `property` and `drop`, and
//! `inject` in the middle of a traversal.

use super::filter::Pop;
use super::{Interp, Mods, Traverser, invalid, unsupported};
use crate::ast::{EnumKind, Step, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::graph::Cardinality;
use crate::engine::object::{Element, Object};

/// The default label of a new vertex.
const VERTEX_LABEL: &str = "vertex";

/// The default label of a new edge.
const EDGE_LABEL: &str = "edge";

/// Runs `step` if it is a mutation step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: Vec<Traverser>,
) -> Option<Result<Vec<Traverser>, EngineError>> {
    let result = match step.name {
        "addV" | "addE" => interp.add_elements(step, mods, input, None),
        "property" => interp.set_properties(step, input),
        "drop" => interp.drop_all(&input).map(|()| Vec::new()),
        "inject" => interp.inject_values(step, input, None),
        _ => return None,
    };

    Some(result)
}

/// Returns true if `step` is `property(T.id, x)`, which sets the id of a new element.
pub(super) fn is_id_property(step: &Step) -> bool {
    step.name == "property"
        && step
            .args
            .first()
            .and_then(Value::as_enum)
            .is_some_and(|e| e.kind == EnumKind::T && e.name == "id")
}

impl Interp<'_> {
    /// Runs `addV` or `addE` for each traverser. `id` is the value of a following
    /// `property(T.id, x)`, if the query has one.
    pub(super) fn add_elements(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
        id: Option<&Value>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let mut output = Vec::with_capacity(input.len());
        for traverser in input {
            let id = id.map(|v| self.value(v)).transpose()?;
            let object = if step.name == "addV" {
                let label = self.element_label(step, &traverser, VERTEX_LABEL)?;
                Object::Vertex(self.graph_mut()?.add_vertex(id, &label)?)
            } else {
                let label = self.element_label(step, &traverser, EDGE_LABEL)?;
                let out = self.edge_end(mods.from, &traverser)?;
                let into = self.edge_end(mods.to, &traverser)?;
                Object::Edge(self.graph_mut()?.add_edge(id, &label, &out, &into)?)
            };
            output.push(traverser.split(object));
        }

        Ok(output)
    }

    /// Returns the label argument of `addV` or `addE`: a string, a traversal that gives
    /// a string, or `default`.
    fn element_label(
        &mut self,
        step: &Step,
        traverser: &Traverser,
        default: &str,
    ) -> Result<String, EngineError> {
        let label = match step.args.first() {
            None => return Ok(default.to_string()),
            Some(Value {
                kind: ValueKind::Traversal(t),
                ..
            }) => self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map(|t| t.object),
            Some(value) => Some(self.value(value)?),
        };

        match label {
            Some(Object::String(label)) => Ok(label),
            other => Err(invalid(format!(
                "`{}` expects a string label, found {other:?}",
                step.name
            ))),
        }
    }

    /// Returns the vertex of a `from` or `to` modulator: a step label, a traversal, or
    /// a vertex value. Without a modulator, the current vertex.
    fn edge_end(
        &mut self,
        modulator: Option<&Step>,
        traverser: &Traverser,
    ) -> Result<Element, EngineError> {
        let found = match modulator.and_then(|m| m.args.first()) {
            None => Some(traverser.object.clone()),
            Some(Value {
                kind: ValueKind::Traversal(t),
                ..
            }) => self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map(|t| t.object),
            Some(value) => match self.value(value)? {
                Object::String(label) => self.select_label(traverser, &label, Pop::Last),
                other => Some(other),
            },
        };

        match found {
            Some(Object::Vertex(vertex)) => Ok(vertex),
            Some(id) if id.is_number() || matches!(id, Object::String(_)) => self
                .graph()
                .vertex(&id)
                .ok_or_else(|| invalid(format!("the vertex {id} does not exist"))),
            other => Err(invalid(format!("`addE` expects a vertex, found {other:?}"))),
        }
    }

    /// Runs `property` on each traverser and keeps the traversers.
    fn set_properties(
        &mut self,
        step: &Step,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        if is_id_property(step) {
            return Err(unsupported(
                "`property(T.id, …)` on an element that already exists",
            ));
        }

        for traverser in &input {
            for (cardinality, key, value) in self.property_entries(step, traverser)? {
                self.set_property(&traverser.object, cardinality, &key, value)?;
            }
        }

        Ok(input)
    }

    /// Returns the cardinality, key and value of each property that `step` sets.
    fn property_entries(
        &mut self,
        step: &Step,
        traverser: &Traverser,
    ) -> Result<Vec<(Option<Cardinality>, String, Object)>, EngineError> {
        let (cardinality, args) = match step.args.split_first() {
            Some((first, rest))
                if first
                    .as_enum()
                    .is_some_and(|e| e.kind == EnumKind::Cardinality) =>
            {
                (first.as_enum().map(|e| cardinality(e.name)), rest)
            }
            _ => (None, step.args.as_slice()),
        };

        match args {
            [map] if matches!(map.kind, ValueKind::Map(_)) => {
                let Object::Map(entries) = self.value(map)? else {
                    return Err(invalid("`property` expects a map"));
                };
                entries
                    .into_iter()
                    .map(|(k, v)| match k {
                        Object::String(k) => Ok((cardinality, k, v)),
                        other => Err(invalid(format!(
                            "`property` expects string keys, found {other}"
                        ))),
                    })
                    .collect()
            }
            [key, value] => {
                let Object::String(key) = self.value(key)? else {
                    return Err(invalid("`property` expects a string key"));
                };
                let value = self.property_argument(value, traverser)?;
                Ok(vec![(cardinality, key, value)])
            }
            _ => Err(unsupported("`property` with meta-properties")),
        }
    }

    /// Returns the value of a `property` argument: a value, or the first result of a
    /// traversal.
    fn property_argument(
        &mut self,
        value: &Value,
        traverser: &Traverser,
    ) -> Result<Object, EngineError> {
        match &value.kind {
            ValueKind::Traversal(t) => Ok(self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map_or(Object::Null, |t| t.object)),
            ValueKind::CardinalityValue { value, .. } => self.value(value),
            _ => self.value(value),
        }
    }

    /// Sets the property `key` of `object` to `value`. A null value removes the
    /// property.
    fn set_property(
        &mut self,
        object: &Object,
        cardinality: Option<Cardinality>,
        key: &str,
        value: Object,
    ) -> Result<(), EngineError> {
        match object {
            Object::Vertex(vertex) if value == Object::Null => {
                for property in self.graph().vertex_properties(vertex) {
                    if property.key == key {
                        self.graph_mut()?.remove_vertex_property(&property)?;
                    }
                }

                Ok(())
            }
            Object::Vertex(vertex) => {
                let cardinality = cardinality.unwrap_or(Cardinality::Single);
                Ok(self
                    .graph_mut()?
                    .add_vertex_property(vertex, cardinality, key, value)?)
            }
            Object::Edge(edge) if value == Object::Null => {
                Ok(self.graph_mut()?.remove_edge_property(edge, key)?)
            }
            Object::Edge(edge) => Ok(self.graph_mut()?.set_edge_property(edge, key, value)?),
            Object::VertexProperty(_) => Err(unsupported("meta-properties")),
            other => Err(invalid(format!(
                "`property` expects an element, found {other}"
            ))),
        }
    }

    /// Runs `drop`: removes each element or property of `input` from the graph.
    fn drop_all(&mut self, input: &[Traverser]) -> Result<(), EngineError> {
        for traverser in input {
            let graph = self.graph_mut()?;
            match &traverser.object {
                Object::Vertex(vertex) => graph.remove_vertex(vertex)?,
                Object::Edge(edge) => graph.remove_edge(edge)?,
                Object::VertexProperty(property) => graph.remove_vertex_property(property)?,
                Object::Property(property) => {
                    graph.remove_edge_property(&property.edge, &property.key)?;
                }
                _ => {}
            }
        }

        Ok(())
    }
}

/// Returns the cardinality named `name`: `single`, `list` or `set`.
fn cardinality(name: &str) -> Cardinality {
    match name {
        "list" => Cardinality::List,
        "set" => Cardinality::Set,
        _ => Cardinality::Single,
    }
}
