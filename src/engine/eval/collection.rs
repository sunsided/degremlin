//! The list steps of `TinkerPop` 4: `combine`, `merge`, `difference`, `disjunct`,
//! `intersect`, `product`, `conjoin`, and the list filters `all`, `any` and `none`.

use super::text::java_string;
use super::value::insert;
use super::{Interp, Traverser, invalid};
use crate::ast::{Step, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::object::Object;

/// Runs `step` if it is a list step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    input: &[Traverser],
) -> Option<Result<Vec<Traverser>, EngineError>> {
    if !matches!(
        step.name,
        "combine"
            | "merge"
            | "difference"
            | "disjunct"
            | "intersect"
            | "product"
            | "conjoin"
            | "all"
            | "any"
            | "none"
    ) {
        return None;
    }

    let mut output = Vec::with_capacity(input.len());
    for traverser in input {
        match interp.list_step(step, traverser) {
            Ok(Some(object)) => output.push(traverser.split(object)),
            Ok(None) => {}
            Err(err) => return Some(Err(err)),
        }
    }

    Some(Ok(output))
}

/// Returns the items of `object` if it is a list, a set or a path.
fn items(object: &Object) -> Option<Vec<Object>> {
    match object {
        Object::List(items) | Object::Set(items) => Some(items.clone()),
        Object::Path(path) => Some(path.objects().cloned().collect()),
        _ => None,
    }
}

/// Returns `items` with duplicates removed, as a set.
fn to_set(items: impl IntoIterator<Item = Object>) -> Object {
    let mut set: Vec<Object> = Vec::new();
    for item in items {
        if !set.contains(&item) {
            set.push(item);
        }
    }

    Object::Set(set)
}

impl Interp<'_> {
    /// Applies the list step `step` to the object of `traverser`. Returns `None` if a
    /// list filter removes the traverser.
    fn list_step(
        &mut self,
        step: &Step,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let object = &traverser.object;
        if *object == Object::Null {
            return Err(invalid(format!(
                "the incoming traverser for `{}` is null",
                step.name
            )));
        }

        if step.name == "merge"
            && let Object::Map(entries) = object
        {
            return self.merge_maps(step, entries, traverser).map(Some);
        }

        let Some(left) = items(object) else {
            if matches!(step.name, "all" | "any" | "none") {
                return Ok(None);
            }

            return Err(invalid(format!(
                "`{}` expects a list, found {object}",
                step.name
            )));
        };

        match step.name {
            "conjoin" => self.conjoin(step, &left).map(Some),
            "all" | "any" | "none" => self.list_filter(step, &left, object),
            _ => {
                let right = self.list_argument(step, traverser)?;
                Ok(Some(combine(step.name, left, &right)))
            }
        }
    }

    /// Returns the list argument of a list step: a list value, or the first result of
    /// a traversal, which must be a list.
    fn list_argument(
        &mut self,
        step: &Step,
        traverser: &Traverser,
    ) -> Result<Vec<Object>, EngineError> {
        let value = match step.args.first() {
            Some(Value {
                kind: ValueKind::Traversal(t),
                ..
            }) => {
                let results = self.eval_child(t, vec![traverser.clone()])?;
                results
                    .into_iter()
                    .next()
                    .map_or(Object::Null, |t| t.object)
            }
            Some(value) => self.value(value)?,
            None => return Err(invalid(format!("`{}` needs an argument", step.name))),
        };

        items(&value).ok_or_else(|| {
            invalid(format!(
                "the argument of `{}` must be a list, found {value}",
                step.name
            ))
        })
    }

    /// Runs `merge` on a map: adds the entries of the map argument.
    fn merge_maps(
        &mut self,
        step: &Step,
        entries: &[(Object, Object)],
        traverser: &Traverser,
    ) -> Result<Object, EngineError> {
        let argument = match step.args.first() {
            Some(Value {
                kind: ValueKind::Traversal(t),
                ..
            }) => self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map_or(Object::Null, |t| t.object),
            Some(value) => self.value(value)?,
            None => Object::Null,
        };
        let Object::Map(other) = argument else {
            return Err(invalid(format!(
                "`merge` expects a map argument, found {argument}"
            )));
        };

        let mut merged = entries.to_vec();
        for (key, value) in other {
            insert(&mut merged, key, value);
        }

        Ok(Object::Map(merged))
    }

    /// Runs `conjoin(delimiter)`: joins the string forms of the items. Nulls are
    /// skipped.
    fn conjoin(&self, step: &Step, items: &[Object]) -> Result<Object, EngineError> {
        let delimiter = self.string_arg(step, 0)?;
        let parts: Vec<String> = items
            .iter()
            .filter(|i| **i != Object::Null)
            .map(|i| java_string(self.graph(), i))
            .collect();

        Ok(Object::String(parts.join(&delimiter)))
    }

    /// Runs `all`, `any` or `none`: keeps the list if all, some or none of its items
    /// satisfy the predicate.
    fn list_filter(
        &self,
        step: &Step,
        items: &[Object],
        object: &Object,
    ) -> Result<Option<Object>, EngineError> {
        let pred = match step.args.first() {
            Some(arg) => self.predicate_or_eq(arg)?,
            None => return Err(invalid(format!("`{}` needs a predicate", step.name))),
        };
        let mut results = items.iter().map(|i| pred.test(i) == Some(true));
        let keep = match step.name {
            "all" => results.all(|r| r),
            "any" => results.any(|r| r),
            _ => !results.any(|r| r),
        };

        Ok(keep.then(|| object.clone()))
    }
}

/// Applies the set or list operation `name` to `left` and `right`.
fn combine(name: &str, left: Vec<Object>, right: &[Object]) -> Object {
    match name {
        "combine" => Object::List(left.into_iter().chain(right.iter().cloned()).collect()),
        "merge" => to_set(left.into_iter().chain(right.iter().cloned())),
        "difference" => to_set(left.into_iter().filter(|i| !right.contains(i))),
        "intersect" => to_set(left.into_iter().filter(|i| right.contains(i))),
        "disjunct" => {
            let only_right: Vec<Object> = right
                .iter()
                .filter(|i| !left.contains(i))
                .cloned()
                .collect();
            to_set(
                left.iter()
                    .filter(|i| !right.contains(i))
                    .cloned()
                    .chain(only_right),
            )
        }
        _ => Object::List(
            left.iter()
                .flat_map(|a| {
                    right
                        .iter()
                        .map(move |b| Object::List(vec![a.clone(), b.clone()]))
                })
                .collect(),
        ),
    }
}
