//! The steps that read all traversers at once: reducing, ordering, slicing, grouping
//! and side effects.

use std::cmp::Ordering;

use super::filter::Pop;
use super::map::round_robin;
use super::number::{mean, operator, sum};
use super::value::insert;
use super::{Interp, Mods, Traverser, invalid};
use crate::ast::{EnumKind, Step, Value};
use crate::engine::EngineError;
use crate::engine::object::Object;

/// Runs `step` if it is a barrier step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: Vec<Traverser>,
) -> Option<Result<Vec<Traverser>, EngineError>> {
    if is_local(step) {
        return local(interp, step, mods, input);
    }

    let sack = input.first().and_then(|t| t.sack.clone());
    let reduce = |object: Option<Object>| {
        Ok(object
            .map(|o| vec![Traverser::fresh(o, sack.clone())])
            .unwrap_or_default())
    };
    let objects = || input.iter().map(|t| &t.object);
    let result = match step.name {
        "count" => reduce(Some(count(input.len()))),
        "fold" if step.args.is_empty() => reduce(Some(Object::List(objects().cloned().collect()))),
        "sum" => sum(objects()).and_then(reduce),
        "mean" => mean(objects()).and_then(reduce),
        "min" | "max" => reduce(extreme(objects(), step.name == "max")),
        "dedup" => interp.dedup(step, mods, input),
        "order" => interp.order(mods, input),
        "limit" | "range" | "skip" | "tail" => slice(interp, step, input),
        "group" | "groupCount" => {
            interp
                .group(step, mods, &input)
                .and_then(|(key, map)| match key {
                    Some(key) => {
                        *interp.side_effect_mut(&key, || Object::Map(Vec::new()))? = map;
                        Ok(input)
                    }
                    None => reduce(Some(map)),
                })
        }
        "aggregate" | "store" => interp.aggregate(step, mods, input),
        "cap" => interp.cap(step).and_then(reduce),
        "sack" => interp.sack_step(step, mods, input),
        _ => return None,
    };

    Some(result)
}

/// Returns true if the first argument of `step` is `Scope.local`.
fn is_local(step: &Step) -> bool {
    step.args
        .first()
        .and_then(Value::as_enum)
        .is_some_and(|e| e.kind == EnumKind::Scope && e.name == "local")
}

/// Returns `n` as a `Long` count.
fn count(n: usize) -> Object {
    Object::Long(i64::try_from(n).unwrap_or(i64::MAX))
}

/// Returns the least or the greatest comparable object of `items`. Nulls are skipped,
/// but items that are all null give null. A number result takes the widest number type
/// of the items.
fn extreme<'a>(items: impl Iterator<Item = &'a Object>, greatest: bool) -> Option<Object> {
    let items: Vec<&Object> = items.collect();
    let wide = items.iter().filter_map(|o| o.number_type()).max();
    let mut best: Option<&Object> = None;
    if !items.is_empty() && items.iter().all(|o| **o == Object::Null) {
        return Some(Object::Null);
    }

    for item in items.into_iter().filter(|o| **o != Object::Null) {
        best = match best {
            None => Some(item),
            Some(current) => {
                let order = item.compare(current).unwrap_or_else(|| item.order(current));
                let better = if greatest {
                    order == Ordering::Greater
                } else {
                    order == Ordering::Less
                };
                Some(if better { item } else { current })
            }
        };
    }

    match (best, wide) {
        (Some(number), Some(wide)) if number.is_number() => {
            Some(super::number::widen(number, wide))
        }
        (best, _) => best.cloned(),
    }
}

/// Runs `limit`, `range`, `skip` and `tail` over all traversers.
fn slice(
    interp: &Interp<'_>,
    step: &Step,
    input: Vec<Traverser>,
) -> Result<Vec<Traverser>, EngineError> {
    let (low, high) = bounds(interp, step, input.len())?;
    Ok(input
        .into_iter()
        .skip(low)
        .take(high.saturating_sub(low))
        .collect())
}

/// Returns the index range that `limit`, `range`, `skip` or `tail` keeps of `len`
/// items. The arguments start after a scope argument.
fn bounds(interp: &Interp<'_>, step: &Step, len: usize) -> Result<(usize, usize), EngineError> {
    let args: Vec<&Value> = step.args.iter().filter(|a| a.as_enum().is_none()).collect();
    let number = |index: usize, default: i64| -> Result<i64, EngineError> {
        args.get(index).map_or(Ok(default), |a| interp.integer(a))
    };
    let index = |n: i64| usize::try_from(n).unwrap_or(0);
    let to_end = |n: i64| if n < 0 { len } else { index(n).min(len) };
    if step.name == "range" {
        let (low, high) = (number(0, 0)?, number(1, -1)?);
        if high != -1 && high < low {
            return Err(invalid(format!(
                "`range` has an end {high} before its start {low}"
            )));
        }
    }

    Ok(match step.name {
        "limit" => (0, to_end(number(0, 0)?)),
        "range" => (index(number(0, 0)?).min(len), to_end(number(1, -1)?)),
        "skip" => (index(number(0, 0)?).min(len), len),
        _ => (len.saturating_sub(index(number(0, 1)?)), len),
    })
}

/// Runs a barrier step with `Scope.local` on the collection of each traverser.
fn local(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: Vec<Traverser>,
) -> Option<Result<Vec<Traverser>, EngineError>> {
    if !matches!(
        step.name,
        "count"
            | "sum"
            | "mean"
            | "min"
            | "max"
            | "dedup"
            | "order"
            | "limit"
            | "range"
            | "skip"
            | "tail"
    ) {
        return None;
    }

    let mut output = Vec::with_capacity(input.len());
    for traverser in input {
        match interp.local_object(step, mods, &traverser) {
            Ok(Some(object)) => output.push(traverser.split(object)),
            Ok(None) => {}
            Err(err) => return Some(Err(err)),
        }
    }

    Some(Ok(output))
}

/// Returns the items of a collection object, the entries of a map, or the object as a
/// single item.
fn items_of(object: &Object) -> Vec<Object> {
    match object {
        Object::List(items) | Object::Set(items) => items.clone(),
        Object::Map(entries) => entries
            .iter()
            .map(|e| Object::Map(vec![e.clone()]))
            .collect(),
        Object::Path(path) => path.objects().cloned().collect(),
        other => vec![other.clone()],
    }
}

impl Interp<'_> {
    /// Applies the local form of `step` to the collection of `traverser`.
    fn local_object(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Option<Object>, EngineError> {
        let object = &traverser.object;
        let collection = matches!(
            object,
            Object::List(_) | Object::Set(_) | Object::Map(_) | Object::Path(_)
        );
        if !collection
            && matches!(
                step.name,
                "dedup" | "order" | "limit" | "range" | "skip" | "tail"
            )
        {
            return Ok(Some(object.clone()));
        }

        let items = items_of(object);
        let wrap = |items: Vec<Object>| match object {
            Object::Map(_) => Object::Map(
                items
                    .into_iter()
                    .filter_map(|i| match i {
                        Object::Map(mut e) => e.pop(),
                        _ => None,
                    })
                    .collect(),
            ),
            Object::Set(_) | Object::List(_) if step.name == "dedup" => Object::Set(items),
            Object::Set(_) if step.name != "order" => Object::Set(items),
            _ => Object::List(items),
        };
        match step.name {
            "count" => Ok(Some(count(if collection { items.len() } else { 1 }))),
            "sum" => sum(&items),
            "mean" => mean(&items),
            "min" | "max" => Ok(extreme(items.iter(), step.name == "max")),
            "dedup" | "order" => {
                let children: Vec<Traverser> =
                    items.into_iter().map(|i| traverser.split(i)).collect();
                let result = if step.name == "dedup" {
                    self.dedup(step, mods, children)?
                } else {
                    self.order(mods, children)?
                };
                Ok(Some(wrap(result.into_iter().map(|t| t.object).collect())))
            }
            _ => {
                let (low, high) = bounds(self, step, items.len())?;
                let kept: Vec<Object> = items
                    .into_iter()
                    .skip(low)
                    .take(high.saturating_sub(low))
                    .collect();
                Ok(Some(wrap(kept)))
            }
        }
    }

    /// Runs `dedup`: keeps the first traverser of each distinct object, or of each
    /// distinct `by` value. Label arguments dedup on the labeled objects.
    fn dedup(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        if mods.by.len() > 1 {
            return Err(invalid("`dedup` takes one `by` modulator"));
        }

        let labels: Vec<String> = step
            .args
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        let by = mods.by.first().copied();
        let mut seen: Vec<Object> = Vec::new();
        let mut output = Vec::new();
        for traverser in input {
            let key = if labels.is_empty() {
                self.by_value(by, &traverser)?
            } else {
                let mut values = Vec::new();
                for label in &labels {
                    let found = self
                        .select_label(&traverser, label, Pop::Last)
                        .unwrap_or(Object::Null);
                    values.push(
                        self.by_value(by, &traverser.split(found))?
                            .unwrap_or(Object::Null),
                    );
                }
                Some(Object::List(values))
            };
            let Some(key) = key else {
                continue;
            };

            if !seen.contains(&key) {
                seen.push(key);
                output.push(traverser);
            }
        }

        Ok(output)
    }

    /// Runs `order`: sorts the traversers by the `by` modulators, each ascending
    /// unless its order argument says otherwise. Traversers without a `by` value are
    /// removed.
    fn order(
        &mut self,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let criteria: Vec<(Option<&Step>, bool, bool)> = if mods.by.is_empty() {
            vec![(None, false, false)]
        } else {
            mods.by
                .iter()
                .map(|by| {
                    let order = by
                        .args
                        .iter()
                        .filter_map(Value::as_enum)
                        .find(|e| e.kind == EnumKind::Order);
                    let descending = order.is_some_and(|e| e.name == "desc" || e.name == "decr");
                    let shuffle = order.is_some_and(|e| e.name == "shuffle");
                    let key = by
                        .args
                        .first()
                        .filter(|a| a.as_enum().is_none_or(|e| e.kind != EnumKind::Order))
                        .map(|_| *by);
                    (key, descending, shuffle)
                })
                .collect()
        };

        let mut keyed = Vec::with_capacity(input.len());
        'next: for traverser in input {
            let mut keys = Vec::with_capacity(criteria.len());
            for (by, _, _) in &criteria {
                match self.by_value(*by, &traverser)? {
                    Some(key) => keys.push(key),
                    None => continue 'next,
                }
            }
            keyed.push((keys, traverser));
        }

        keyed.sort_by(|(a, _), (b, _)| {
            for ((x, y), (_, descending, shuffle)) in a.iter().zip(b).zip(&criteria) {
                if *shuffle {
                    continue;
                }

                let order = x.order(y);
                let order = if *descending { order.reverse() } else { order };
                if order != Ordering::Equal {
                    return order;
                }
            }

            Ordering::Equal
        });

        Ok(keyed.into_iter().map(|(_, t)| t).collect())
    }

    /// Returns the map of `group` or `groupCount`, and the side-effect key if the step
    /// has one.
    fn group(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: &[Traverser],
    ) -> Result<(Option<String>, Object), EngineError> {
        let key = step
            .args
            .first()
            .and_then(Value::as_str)
            .map(str::to_string);
        let key_by = mods.by.first().copied();
        let mut groups: Vec<(Object, Vec<Traverser>)> = Vec::new();
        for traverser in input {
            let Some(group_key) = self.by_value(key_by, traverser)? else {
                continue;
            };
            match groups.iter_mut().find(|(k, _)| *k == group_key) {
                Some((_, members)) => members.push(traverser.clone()),
                None => groups.push((group_key, vec![traverser.clone()])),
            }
        }

        let mut map = match key.as_deref().and_then(|k| self.side_effect(k)) {
            Some(Object::Map(existing)) => existing.clone(),
            _ => Vec::new(),
        };
        for (group_key, members) in groups {
            let value = if step.name == "groupCount" {
                let previous =
                    map.iter()
                        .find(|(k, _)| *k == group_key)
                        .and_then(|(_, v)| match v {
                            Object::Long(n) => Some(*n),
                            _ => None,
                        });
                Some(Object::Long(previous.unwrap_or(0).saturating_add(
                    i64::try_from(members.len()).unwrap_or(i64::MAX),
                )))
            } else {
                self.group_value(mods.by.get(1).copied(), members)?
            };
            if let Some(value) = value {
                insert(&mut map, group_key, value);
            }
        }

        Ok((key, Object::Map(map)))
    }

    /// Returns the value of one group: the list of its objects, their `by` values, or
    /// the result of a reducing `by` traversal. Returns `None` if a `by` traversal
    /// gives no result, which removes the group.
    fn group_value(
        &mut self,
        by: Option<&Step>,
        members: Vec<Traverser>,
    ) -> Result<Option<Object>, EngineError> {
        let Some(arg) = by.and_then(|b| b.args.first()) else {
            return Ok(Some(Object::List(
                members.into_iter().map(|t| t.object).collect(),
            )));
        };

        if let Some(traversal) = arg.as_traversal() {
            let results = self.eval_child(traversal, members)?;
            let reduces = traversal.steps.iter().any(|s| {
                matches!(
                    s.name,
                    "count" | "fold" | "sum" | "mean" | "min" | "max" | "groupCount" | "group"
                )
            });
            let mut objects: Vec<Object> = results.into_iter().map(|t| t.object).collect();
            return Ok(match (reduces, objects.len()) {
                (_, 0) => None,
                (true, 1) => objects.pop(),
                _ => Some(Object::List(objects)),
            });
        }

        let mut values = Vec::with_capacity(members.len());
        for member in &members {
            if let Some(value) = self.project_value(arg, member)? {
                values.push(value);
            }
        }

        Ok(Some(Object::List(values)))
    }

    /// Runs `aggregate(key)` and `store(key)`: adds the objects, or their `by` values,
    /// to the side-effect list `key`.
    fn aggregate(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let key = step
            .args
            .iter()
            .find_map(Value::as_str)
            .ok_or_else(|| invalid(format!("`{}` needs a key", step.name)))?
            .to_string();
        if mods.by.len() > 1 {
            return Err(invalid(format!("`{}` takes one `by` modulator", step.name)));
        }

        let mut values = Vec::with_capacity(input.len());
        for (i, traverser) in input.iter().enumerate() {
            if let Some(value) = self.by_value(round_robin(&mods.by, i), traverser)? {
                values.push(value);
            }
        }

        let reducer = self.reducer(&key);
        let target = self.side_effect_mut(&key, || Object::List(Vec::new()))?;
        for value in values {
            match (reducer, &mut *target) {
                (Some(op), current) => *current = operator(op, current, &value)?,
                (None, Object::List(items)) => items.push(value),
                (None, Object::Set(items)) => {
                    if !items.contains(&value) {
                        items.push(value);
                    }
                }
                (None, other) => return Err(invalid(format!("cannot aggregate into {other}"))),
            }
        }

        Ok(input)
    }

    /// Runs `sack(operator)`: sets the sack of each traverser to `operator(sack, v)`,
    /// with `v` the `by` value or the object.
    fn sack_step(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        mut input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let op = step
            .args
            .first()
            .and_then(Value::as_enum)
            .filter(|e| e.kind == EnumKind::Operator)
            .ok_or_else(|| invalid("`sack` expects an operator"))?
            .name;
        for traverser in &mut input {
            let Some(value) = self.by_value(mods.by.first().copied(), traverser)? else {
                continue;
            };
            let current = traverser.sack.clone().unwrap_or(Object::Null);
            traverser.sack = Some(operator(op, &current, &value)?);
        }

        Ok(input)
    }

    /// Runs `cap(keys…)`: the side effect, or a map of the side effects.
    fn cap(&self, step: &Step) -> Result<Option<Object>, EngineError> {
        let keys = self.string_args(step, 0)?;
        let read = |key: &str| {
            self.side_effect(key)
                .cloned()
                .ok_or_else(|| invalid(format!("the side effect `{key}` does not exist")))
        };
        if let [key] = keys.as_slice() {
            return read(key).map(Some);
        }

        let mut map = Vec::new();
        for key in &keys {
            map.push((Object::String(key.clone()), read(key)?));
        }

        Ok(Some(Object::Map(map)))
    }
}
