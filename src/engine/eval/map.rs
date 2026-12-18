//! The steps that map each traverser to zero or more new objects.

use super::access::{Direction, property_key, property_value, token_value};
use super::filter::Pop;
use super::value::insert;
use super::{Interp, Mods, Traverser, invalid};
use crate::ast::{EnumKind, Step, Traversal, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::object::{Element, Object, Path, Token};

/// Runs `step` if it is a map step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Option<Result<Vec<Traverser>, EngineError>> {
    if !is_map_step(step) {
        return None;
    }

    let mut output = Vec::new();
    for traverser in input {
        let objects = match objects(interp, step, mods, traverser) {
            Some(Ok(objects)) => objects,
            Some(Err(err)) => return Some(Err(err)),
            None => return None,
        };
        output.extend(objects.into_iter().map(|o| traverser.split(o)));
        if let Err(err) = interp.check_count(output.len()) {
            return Some(Err(err));
        }
    }

    Some(Ok(output))
}

/// Returns true if `step` is a map step that [`objects`] runs.
fn is_map_step(step: &Step) -> bool {
    matches!(
        step.name,
        "V" | "E"
            | "out"
            | "in"
            | "both"
            | "outE"
            | "inE"
            | "bothE"
            | "outV"
            | "inV"
            | "bothV"
            | "otherV"
            | "values"
            | "properties"
            | "id"
            | "label"
            | "key"
            | "value"
            | "valueMap"
            | "propertyMap"
            | "elementMap"
            | "constant"
            | "identity"
            | "barrier"
            | "unfold"
            | "path"
            | "select"
            | "project"
            | "loops"
            | "map"
            | "flatMap"
            | "element"
    ) || (step.name == "sack" && step.args.is_empty())
}

/// Returns the objects that `step` maps `traverser` to, or `None` if `step` is not a
/// map step.
fn objects(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    traverser: &Traverser,
) -> Option<Result<Vec<Object>, EngineError>> {
    let object = &traverser.object;
    let result = match step.name {
        "V" | "E" => elements(interp, step),
        "out" | "in" | "both" => adjacent(interp, step, object, false),
        "outE" | "inE" | "bothE" => adjacent(interp, step, object, true),
        "outV" | "inV" | "bothV" => edge_ends(interp, step, object),
        "otherV" => other_vertex(interp, traverser),
        "values" => interp
            .string_args(step, 0)
            .and_then(|keys| interp.property_values(object, &keys)),
        "properties" => interp
            .string_args(step, 0)
            .and_then(|keys| interp.properties(object, &keys)),
        "id" => token(object, Token::Id),
        "label" => token(object, Token::Label),
        "key" => Ok(property_key(object)
            .map(|k| Object::String(k.to_string()))
            .into_iter()
            .collect()),
        "value" => Ok(property_value(object).into_iter().collect()),
        "valueMap" | "propertyMap" | "elementMap" => {
            element_map(interp, step, mods, object).map(|m| vec![m])
        }
        "constant" => interp.arg(step, 0).map(|o| vec![o]),
        "identity" | "barrier" => Ok(vec![object.clone()]),
        "unfold" => Ok(unfold(object)),
        "path" => interp
            .path(mods, traverser)
            .map(|p| p.into_iter().collect()),
        "select" => interp
            .select(step, mods, traverser)
            .map(|o| o.into_iter().collect()),
        "project" => interp.project(step, mods, traverser).map(|o| vec![o]),
        "loops" => Ok(vec![Object::Int(
            traverser
                .loops
                .last()
                .and_then(|n| i32::try_from(*n).ok())
                .unwrap_or(0),
        )]),
        "sack" if step.args.is_empty() => Ok(traverser.sack.clone().into_iter().collect()),
        "map" | "flatMap" => child_results(interp, step, traverser, step.name == "map"),
        "element" => Ok(match object {
            Object::VertexProperty(p) => vec![Object::Vertex(p.vertex.clone())],
            Object::Property(p) => vec![Object::Edge(p.edge.clone())],
            _ => Vec::new(),
        }),
        _ => return None,
    };

    Some(result)
}

/// Runs `V(ids…)` and `E(ids…)`: all elements, or the elements with the ids.
fn elements(interp: &Interp<'_>, step: &Step) -> Result<Vec<Object>, EngineError> {
    let vertex = step.name == "V";
    let graph = interp.graph();
    let wrap = |e: Element| {
        if vertex {
            Object::Vertex(e)
        } else {
            Object::Edge(e)
        }
    };
    let mut ids = Vec::new();
    for object in interp.values(&step.args)? {
        match object {
            Object::List(items) | Object::Set(items) => ids.extend(items),
            Object::Null => {}
            other => ids.push(other),
        }
    }

    if ids.is_empty() && step.args.is_empty() {
        let all = if vertex {
            graph.vertices()
        } else {
            graph.edges()
        };
        return Ok(all.into_iter().map(wrap).collect());
    }

    Ok(ids
        .iter()
        .filter_map(|id| {
            let id = match id {
                Object::Vertex(e) | Object::Edge(e) => (*e.id).clone(),
                other => other.clone(),
            };
            let found = if vertex {
                graph.vertex(&id)
            } else {
                graph.edge(&id)
            };
            found.or_else(|| find_by_value(graph, vertex, &id))
        })
        .map(wrap)
        .collect())
}

/// Returns the element whose id equals `id` by value, as `V(1L)` finds the vertex with
/// the id `1`.
fn find_by_value(graph: &dyn crate::engine::Graph, vertex: bool, id: &Object) -> Option<Element> {
    let all = if vertex {
        graph.vertices()
    } else {
        graph.edges()
    };
    let ids = super::filter::with_numeric_ids(vec![id.clone()]);
    all.into_iter()
        .find(|e| ids.iter().any(|id| e.id.compares_equal(id)))
}

/// Runs `out`, `in`, `both` and their edge forms.
fn adjacent(
    interp: &Interp<'_>,
    step: &Step,
    object: &Object,
    edges: bool,
) -> Result<Vec<Object>, EngineError> {
    let Object::Vertex(vertex) = object else {
        return Err(invalid(format!(
            "`{}` expects a vertex, found {object}",
            step.name
        )));
    };
    let direction = match step.name.trim_end_matches('E') {
        "out" => Direction::Out,
        "in" => Direction::In,
        _ => Direction::Both,
    };
    let labels = interp.string_args(step, 0)?;
    Ok(if edges {
        interp
            .adjacent_edges(vertex, direction, &labels)
            .into_iter()
            .map(Object::Edge)
            .collect()
    } else {
        interp
            .adjacent_vertices(vertex, direction, &labels)
            .into_iter()
            .map(Object::Vertex)
            .collect()
    })
}

/// Runs `outV`, `inV` and `bothV`.
fn edge_ends(
    interp: &Interp<'_>,
    step: &Step,
    object: &Object,
) -> Result<Vec<Object>, EngineError> {
    let Object::Edge(edge) = object else {
        return Err(invalid(format!(
            "`{}` expects an edge, found {object}",
            step.name
        )));
    };
    let direction = match step.name {
        "outV" => Direction::Out,
        "inV" => Direction::In,
        _ => Direction::Both,
    };

    Ok(interp
        .edge_ends(edge, direction)
        .into_iter()
        .map(Object::Vertex)
        .collect())
}

/// Runs `otherV`: the vertex of the edge that is not the vertex before it in the path.
fn other_vertex(interp: &Interp<'_>, traverser: &Traverser) -> Result<Vec<Object>, EngineError> {
    let Object::Edge(edge) = &traverser.object else {
        return Err(invalid(format!(
            "`otherV` expects an edge, found {}",
            traverser.object
        )));
    };
    let previous = traverser
        .path
        .steps
        .iter()
        .rev()
        .skip(1)
        .find_map(|(o, _)| match o {
            Object::Vertex(v) => Some(v.clone()),
            _ => None,
        });
    let ends = interp.edge_ends(edge, Direction::Both);
    let other = match (ends.as_slice(), previous) {
        ([out, into], Some(prev)) if *out == prev => into.clone(),
        ([out, _], _) => out.clone(),
        _ => return Ok(Vec::new()),
    };

    Ok(vec![Object::Vertex(other)])
}

/// Returns the token value of `object` as a list of zero or one object.
fn token(object: &Object, token: Token) -> Result<Vec<Object>, EngineError> {
    token_value(object, token)
        .map(|v| vec![v])
        .ok_or_else(|| invalid(format!("{object} has no {}", token.name())))
}

/// Runs `unfold`: the items of a collection, the entries of a map, or the object.
fn unfold(object: &Object) -> Vec<Object> {
    match object {
        Object::List(items) | Object::Set(items) => items.clone(),
        Object::Map(entries) => entries
            .iter()
            .map(|entry| Object::Map(vec![entry.clone()]))
            .collect(),
        Object::Path(path) => path.objects().cloned().collect(),
        other => vec![other.clone()],
    }
}

/// Runs `map(t)` and `flatMap(t)`: the first result, or all results, of `t`.
fn child_results(
    interp: &mut Interp<'_>,
    step: &Step,
    traverser: &Traverser,
    first_only: bool,
) -> Result<Vec<Object>, EngineError> {
    let Some(traversal) = step.args.first().and_then(Value::as_traversal) else {
        return Err(invalid(format!("`{}` expects a traversal", step.name)));
    };
    let mut results: Vec<Object> = interp
        .eval_child(traversal, vec![traverser.clone()])?
        .into_iter()
        .map(|t| t.object)
        .collect();
    if first_only {
        results.truncate(1);
    }

    Ok(results)
}

/// Runs `valueMap`, `propertyMap` and `elementMap` on `object`.
fn element_map(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    object: &Object,
) -> Result<Object, EngineError> {
    let with_tokens = step.name == "elementMap"
        || step
            .args
            .first()
            .is_some_and(|a| matches!(a.kind, ValueKind::Bool(true)))
        || mods.with.iter().any(|w| {
            w.args
                .first()
                .and_then(Value::as_enum)
                .is_some_and(|e| e.name == "tokens" || e.name == "all")
        });
    let key_start = usize::from(
        step.args
            .first()
            .is_some_and(|a| matches!(a.kind, ValueKind::Bool(_))),
    );
    let keys = interp.string_args(step, key_start)?;
    let mut map = Vec::new();
    if with_tokens {
        for token in [Token::Id, Token::Label] {
            if let Some(value) = token_value(object, token) {
                map.push((Object::Token(token), value));
            }
        }
    }

    if step.name == "elementMap"
        && let Object::Edge(edge) = object
    {
        for (direction, name) in [(Direction::In, "IN"), (Direction::Out, "OUT")] {
            if let Some(vertex) = interp.edge_ends(edge, direction).into_iter().next() {
                let ends = vec![
                    (Object::Token(Token::Id), (*vertex.id).clone()),
                    (
                        Object::Token(Token::Label),
                        Object::String(vertex.label.clone()),
                    ),
                ];
                map.push((Object::String(name.to_string()), Object::Map(ends)));
            }
        }
    }

    for property in interp.properties(object, &keys)? {
        let (Some(key), Some(value)) = (property_key(&property), property_value(&property)) else {
            continue;
        };
        let key = Object::String(key.to_string());
        let item = if step.name == "propertyMap" {
            property.clone()
        } else {
            value
        };
        let listed = step.name != "elementMap" && matches!(object, Object::Vertex(_));
        match map.iter_mut().find(|(k, _)| *k == key) {
            Some((_, Object::List(items))) if listed => items.push(item),
            Some(_) => {}
            None if listed => map.push((key, Object::List(vec![item]))),
            None => map.push((key, item)),
        }
    }

    Ok(Object::Map(map))
}

impl Interp<'_> {
    /// Returns the projection of `traverser` by the `by` modulator `by`: the object
    /// itself without a modulator, or `None` if the modulator gives no value.
    ///
    /// With `ProductiveByStrategy`, a modulator without a value gives null.
    pub(crate) fn by_value(
        &mut self,
        by: Option<&Step>,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let value = match by.and_then(|b| b.args.first()) {
            None => Some(traverser.object.clone()),
            Some(arg) => self.project_value(arg, traverser)?,
        };

        Ok(value.or_else(|| self.productive_by().then_some(Object::Null)))
    }

    /// Returns the projection of `traverser` by the modulator argument `arg`: a
    /// traversal, a property key, an element token or a map column.
    pub(crate) fn project_value(
        &mut self,
        arg: &Value,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let object = &traverser.object;
        match &arg.kind {
            ValueKind::Traversal(traversal) => Ok(self
                .eval_child(traversal, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map(|t| t.object)),
            ValueKind::Enum(e) if e.kind == EnumKind::T => {
                Ok(Token::from_name(e.name).and_then(|t| token_value(object, t)))
            }
            ValueKind::Enum(e) if e.kind == EnumKind::Column => Ok(column(object, e.name)),
            ValueKind::Enum(e) if e.kind == EnumKind::Order => Ok(Some(object.clone())),
            _ => match self.value(arg)? {
                Object::String(key) => Ok(self.property_value(object, &key)),
                other => Err(invalid(format!("`by` does not take {other}"))),
            },
        }
    }

    /// Runs `path()`, with its `by` modulators applied round-robin.
    ///
    /// The `from` and `to` modulators cut the path to the part between the first object
    /// with the `from` label and the last object with the `to` label. If a `by`
    /// modulator gives no value for an object, the traverser has no path and is removed.
    fn path(
        &mut self,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let steps = &traverser.path.steps;
        let start = match mods
            .from
            .and_then(|m| m.args.first())
            .and_then(Value::as_str)
        {
            Some(label) => match steps
                .iter()
                .position(|(_, labels)| labels.iter().any(|l| l == label))
            {
                Some(index) => index,
                None => return Ok(None),
            },
            None => 0,
        };
        let end = match mods.to.and_then(|m| m.args.first()).and_then(Value::as_str) {
            Some(label) => match steps
                .iter()
                .rposition(|(_, labels)| labels.iter().any(|l| l == label))
            {
                Some(index) => index.saturating_add(1),
                None => return Ok(None),
            },
            None => steps.len(),
        };

        let mut path = Path::default();
        for (i, (object, labels)) in steps.iter().enumerate().take(end).skip(start) {
            let by = round_robin(&mods.by, i.saturating_sub(start));
            let Some(value) = self.by_value(by, &traverser.split(object.clone()))? else {
                return Ok(None);
            };
            path.steps.push((value, labels.clone()));
        }

        Ok(Some(Object::Path(path)))
    }

    /// Runs `select`: from the current map, the path labels or the side effects.
    fn select(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let (pop, args) = match step.args.split_first() {
            Some((first, rest)) if first.as_enum().is_some_and(|e| e.kind == EnumKind::Pop) => {
                let pop = match first.as_enum().map(|e| e.name) {
                    Some("first") => Pop::First,
                    Some("all") => Pop::All,
                    _ => Pop::Last,
                };
                (pop, rest)
            }
            _ => (Pop::Last, step.args.as_slice()),
        };
        if let [single] = args
            && let Some(column_name) = single.as_enum().filter(|e| e.kind == EnumKind::Column)
        {
            return Ok(column(&traverser.object, column_name.name));
        }

        if let [
            Value {
                kind: ValueKind::Traversal(t),
                ..
            },
        ] = args
        {
            return self.select_by_traversal(t, pop, mods, traverser);
        }

        let keys = self.string_args(step, step.args.len().saturating_sub(args.len()))?;
        if let [key] = keys.as_slice() {
            return self.select_one(key, pop, mods.by.first().copied(), traverser);
        }

        let mut map = Vec::new();
        for (i, key) in keys.iter().enumerate() {
            match self.select_one(key, pop, round_robin(&mods.by, i), traverser)? {
                Some(value) => insert(&mut map, Object::String(key.clone()), value),
                None => return Ok(None),
            }
        }

        Ok(Some(Object::Map(map)))
    }

    /// Runs `select(t)`: selects the key that `t` gives. A key that is not a string
    /// selects an entry of the current map.
    fn select_by_traversal(
        &mut self,
        t: &Traversal,
        pop: Pop,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let by = mods.by.first().copied();
        let key = self
            .eval_child(t, vec![traverser.clone()])?
            .into_iter()
            .next()
            .map(|k| k.object);
        let found = match (key, &traverser.object) {
            (Some(Object::String(key)), _) => return self.select_one(&key, pop, by, traverser),
            (Some(key), Object::Map(entries)) => entries
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.clone()),
            _ => None,
        };

        match found {
            Some(found) => self.by_value(by, &traverser.split(found)),
            None => Ok(None),
        }
    }

    /// Selects one key: from the current map, else from the path, else from the side
    /// effects, then applies `by`.
    fn select_one(
        &mut self,
        key: &str,
        pop: Pop,
        by: Option<&Step>,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let found = match &traverser.object {
            Object::Map(entries) => entries
                .iter()
                .find(|(k, _)| k.as_str() == Some(key))
                .map(|(_, v)| v.clone())
                .or_else(|| self.select_label(traverser, key, pop)),
            _ => self.select_label(traverser, key, pop),
        };
        let Some(found) = found else {
            return Ok(None);
        };

        self.by_value(by, &traverser.split(found))
    }

    /// Runs `project(keys…)` with one `by` per key. A key whose `by` gives no value is
    /// left out.
    fn project(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Object, EngineError> {
        let keys = self.string_args(step, 0)?;
        let mut map = Vec::new();
        for (i, key) in keys.into_iter().enumerate() {
            if let Some(value) = self.by_value(round_robin(&mods.by, i), traverser)? {
                insert(&mut map, Object::String(key), value);
            }
        }

        Ok(Object::Map(map))
    }
}

/// Returns the `by` modulator for item `index`: the modulators repeat in turn.
pub(crate) fn round_robin<'a>(by: &[&'a Step], index: usize) -> Option<&'a Step> {
    if by.is_empty() {
        return None;
    }

    by.get(index.checked_rem(by.len()).unwrap_or(0)).copied()
}

/// Returns the keys or the values of a map, or the key or value of a map entry.
fn column(object: &Object, name: &str) -> Option<Object> {
    let Object::Map(entries) = object else {
        return None;
    };
    let keys = name == "keys";
    let pick = |(k, v): &(Object, Object)| if keys { k.clone() } else { v.clone() };
    Some(match entries.as_slice() {
        [entry] => pick(entry),
        _ if keys => Object::Set(entries.iter().map(pick).collect()),
        _ => Object::List(entries.iter().map(pick).collect()),
    })
}
