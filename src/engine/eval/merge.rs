//! The upsert steps `mergeV` and `mergeE`.
//!
//! A merge step reads a search map. If elements match it, the step applies the
//! `Merge.onMatch` map to them and returns them. Otherwise it creates one element from
//! the search map and the `Merge.onCreate` map.

use super::{Interp, Mods, Traverser, invalid};
use crate::ast::{EnumKind, Step, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::graph::Cardinality;
use crate::engine::object::{Element, Object, Token};

/// A map of a merge step: key and value pairs.
type Entries = Vec<(Object, Object)>;

/// Runs `step` if it is a merge step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Option<Result<Vec<Traverser>, EngineError>> {
    let vertex = match step.name {
        "mergeV" => true,
        "mergeE" => false,
        _ => return None,
    };

    let mut output = Vec::new();
    for traverser in input {
        match interp.merge(step, mods, traverser, vertex) {
            Ok(objects) => output.extend(objects.into_iter().map(|o| traverser.split(o))),
            Err(err) => return Some(Err(err)),
        }
    }

    Some(Ok(output))
}

/// Returns the key of a map entry as a merge key: a token, a direction or a
/// property key.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    /// `T.id`.
    Id,
    /// `T.label`.
    Label,
    /// `Direction.OUT` or `Direction.from`.
    Out,
    /// `Direction.IN` or `Direction.to`.
    In,
    /// A property key.
    Property(String),
}

/// Returns the merge key of `key`.
fn key(key: &Object) -> Result<Key, EngineError> {
    match key {
        Object::Token(Token::Id) => Ok(Key::Id),
        Object::Token(Token::Label) => Ok(Key::Label),
        Object::String(s) if s == "OUT" || s == "FROM" => Ok(Key::Out),
        Object::String(s) if s == "IN" || s == "TO" => Ok(Key::In),
        Object::String(s) => Ok(Key::Property(s.clone())),
        other => Err(invalid(format!("a merge map cannot have the key {other}"))),
    }
}

impl Interp<'_> {
    /// Runs one merge for `traverser`.
    fn merge(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        traverser: &Traverser,
        vertex: bool,
    ) -> Result<Vec<Object>, EngineError> {
        let search = match step.args.first() {
            Some(arg) => self.merge_map(arg, traverser)?,
            None => match &traverser.object {
                Object::Map(entries) => Some(entries.clone()),
                other => {
                    return Err(invalid(format!(
                        "`{}` expects a map, found {other}",
                        step.name
                    )));
                }
            },
        }
        .unwrap_or_default();
        check_merge_keys(&search, vertex, false)?;
        let search = self.resolve_ends(&search, mods, traverser)?;

        let matches = self.merge_matches(&search, vertex)?;
        if matches.is_empty() {
            let on_create = self.merge_option(mods, "onCreate", traverser)?;
            if let Some(on_create) = &on_create {
                check_merge_keys(on_create, vertex, false)?;
            }
            let mut entries = search;
            for (k, v) in self.resolve_ends(&on_create.unwrap_or_default(), mods, traverser)? {
                let fixed = !matches!(key(&k)?, Key::Property(_));
                if fixed && entries.iter().any(|(sk, sv)| *sk == k && *sv != v) {
                    return Err(invalid(format!(
                        "the onCreate map cannot override {k} of the search map"
                    )));
                }
                super::value::insert(&mut entries, k, v);
            }
            return self.merge_create(&entries, vertex).map(|o| vec![o]);
        }

        let mut output = Vec::with_capacity(matches.len());
        for element in matches {
            let object = if vertex {
                Object::Vertex(element)
            } else {
                Object::Edge(element)
            };
            if let Some(on_match) =
                self.merge_option(mods, "onMatch", &traverser.split(object.clone()))?
            {
                check_merge_keys(&on_match, vertex, true)?;
                self.merge_update(&object, &on_match)?;
            }
            output.push(object);
        }

        Ok(output)
    }

    /// Returns the map of a merge argument: a map, null, or the first result of a
    /// traversal. `None` means an empty search.
    fn merge_map(
        &mut self,
        arg: &Value,
        traverser: &Traverser,
    ) -> Result<Option<Entries>, EngineError> {
        let object = match &arg.kind {
            ValueKind::Traversal(t) => self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map_or(Object::Null, |t| t.object),
            _ => self.value(arg)?,
        };

        match object {
            Object::Map(entries) => Ok(Some(entries)),
            Object::Null => Ok(None),
            other => Err(invalid(format!(
                "a merge step expects a map, found {other}"
            ))),
        }
    }

    /// Returns the map of the `option(Merge.<name>, map)` modulator, if any.
    fn merge_option(
        &mut self,
        mods: &Mods<'_>,
        name: &str,
        traverser: &Traverser,
    ) -> Result<Option<Entries>, EngineError> {
        let option = mods.options.iter().find(|o| {
            o.args
                .first()
                .and_then(Value::as_enum)
                .is_some_and(|e| e.kind == EnumKind::Merge && e.name == name)
        });
        match option.and_then(|o| o.args.get(1)) {
            Some(arg) => self.merge_map(arg, traverser),
            None => Ok(None),
        }
    }

    /// Replaces `Merge.outV` and `Merge.inV` values in `entries` with the vertices of
    /// the `option(Merge.outV, …)` and `option(Merge.inV, …)` modulators.
    fn resolve_ends(
        &mut self,
        entries: &Entries,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Entries, EngineError> {
        let mut resolved = Vec::with_capacity(entries.len());
        for (k, v) in entries {
            let value = match v {
                Object::String(s) if s == "Merge.outV" || s == "Merge.inV" => {
                    let name = s.trim_start_matches("Merge.");
                    match self.merge_end_option(mods, name, traverser)? {
                        Some(found) => found,
                        None => return Err(invalid(format!("`Merge.{name}` has no option"))),
                    }
                }
                other => other.clone(),
            };
            resolved.push((k.clone(), value));
        }

        Ok(resolved)
    }

    /// Returns the vertex or id of the `option(Merge.outV|inV, …)` modulator.
    fn merge_end_option(
        &mut self,
        mods: &Mods<'_>,
        name: &str,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let option = mods.options.iter().find(|o| {
            o.args
                .first()
                .and_then(Value::as_enum)
                .is_some_and(|e| e.kind == EnumKind::Merge && e.name == name)
        });
        let Some(arg) = option.and_then(|o| o.args.get(1)) else {
            return Ok(None);
        };

        let found = match &arg.kind {
            ValueKind::Traversal(t) => self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map(|t| t.object),
            _ => Some(self.value(arg)?),
        };
        Ok(match found {
            Some(Object::Map(entries)) => entries
                .into_iter()
                .find(|(k, _)| *k == Object::Token(Token::Id))
                .map(|(_, v)| v),
            other => other,
        })
    }

    /// Returns the elements that match all entries of `search`.
    fn merge_matches(&self, search: &Entries, vertex: bool) -> Result<Vec<Element>, EngineError> {
        let graph = self.graph();
        let candidates = if vertex {
            graph.vertices()
        } else {
            graph.edges()
        };
        let mut matches = Vec::new();
        'next: for element in candidates {
            for (k, v) in search {
                let ok = match key(k)? {
                    Key::Id => element.id.compares_equal(v),
                    Key::Label => Some(element.label.as_str()) == v.as_str(),
                    Key::Out | Key::In => {
                        let Some((out, into)) = graph.edge_vertices(&element) else {
                            continue 'next;
                        };
                        let end = if key(k)? == Key::Out { out } else { into };
                        match v {
                            Object::Vertex(wanted) => end == *wanted,
                            id => end.id.compares_equal(id),
                        }
                    }
                    Key::Property(name) => {
                        let object = if vertex {
                            Object::Vertex(element.clone())
                        } else {
                            Object::Edge(element.clone())
                        };
                        self.property_values(&object, std::slice::from_ref(&name))?
                            .iter()
                            .any(|p| p.compares_equal(v))
                    }
                };
                if !ok {
                    continue 'next;
                }
            }
            matches.push(element);
        }

        Ok(matches)
    }

    /// Creates the element of `entries`.
    fn merge_create(&mut self, entries: &Entries, vertex: bool) -> Result<Object, EngineError> {
        let mut id = None;
        let mut label = None;
        let mut ends = (None, None);
        let mut properties = Vec::new();
        for (k, v) in entries {
            match key(k)? {
                Key::Id => id = Some(v.clone()),
                Key::Label => label = v.as_str().map(str::to_string),
                Key::Out => ends.0 = Some(v.clone()),
                Key::In => ends.1 = Some(v.clone()),
                Key::Property(name) => properties.push((name, v.clone())),
            }
        }

        let object = if vertex {
            let label = label.unwrap_or_else(|| "vertex".to_string());
            Object::Vertex(self.graph_mut()?.add_vertex(id, &label)?)
        } else {
            let label = label.unwrap_or_else(|| "edge".to_string());
            let out = self.merge_vertex(ends.0)?;
            let into = self.merge_vertex(ends.1)?;
            Object::Edge(self.graph_mut()?.add_edge(id, &label, &out, &into)?)
        };
        self.merge_update(
            &object,
            &properties
                .into_iter()
                .map(|(k, v)| (Object::String(k), v))
                .collect(),
        )?;

        Ok(object)
    }

    /// Returns the vertex of a `Direction.OUT` or `Direction.IN` value.
    fn merge_vertex(&self, value: Option<Object>) -> Result<Element, EngineError> {
        match value {
            Some(Object::Vertex(vertex)) => Ok(vertex),
            Some(id) => self
                .graph()
                .vertex(&id)
                .ok_or_else(|| invalid(format!("the vertex {id} does not exist"))),
            None => Err(invalid("`mergeE` needs `Direction.OUT` and `Direction.IN`")),
        }
    }

    /// Sets the properties of `entries` on `object`, with single cardinality. A null
    /// value removes the property.
    fn merge_update(&mut self, object: &Object, entries: &Entries) -> Result<(), EngineError> {
        for (k, v) in entries {
            let Key::Property(name) = key(k)? else {
                continue;
            };
            match (object, v) {
                (Object::Vertex(vertex), Object::Null) => {
                    for property in self.graph().vertex_properties(vertex) {
                        if property.key == name {
                            self.graph_mut()?.remove_vertex_property(&property)?;
                        }
                    }
                }
                (Object::Vertex(vertex), _) => {
                    self.graph_mut()?.add_vertex_property(
                        vertex,
                        Cardinality::Single,
                        &name,
                        v.clone(),
                    )?;
                }
                (Object::Edge(edge), Object::Null) => {
                    self.graph_mut()?.remove_edge_property(edge, &name)?;
                }
                (Object::Edge(edge), _) => {
                    self.graph_mut()?
                        .set_edge_property(edge, &name, v.clone())?;
                }
                _ => {}
            }
        }

        Ok(())
    }
}

/// Checks the keys and values of a merge map. `on_match` forbids `T.id` and
/// `T.label`; a vertex map forbids directions.
fn check_merge_keys(entries: &Entries, vertex: bool, on_match: bool) -> Result<(), EngineError> {
    for (k, v) in entries {
        match key(k)? {
            Key::Id | Key::Label if on_match => {
                return Err(invalid("the onMatch map cannot change `T.id` or `T.label`"));
            }
            Key::Label if !matches!(v, Object::String(_)) => {
                return Err(invalid(format!("`T.label` must be a string, found {v}")));
            }
            Key::Id if *v == Object::Null => return Err(invalid("`T.id` cannot be null")),
            Key::Out | Key::In if vertex => {
                return Err(invalid("a `mergeV` map cannot have a direction key"));
            }
            _ => {}
        }
    }

    Ok(())
}
