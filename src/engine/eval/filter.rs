//! The filter steps that test each traverser on its own.

use super::access::token_value;
use super::predicate::Pred;
use super::{Interp, Mods, Traverser, invalid};
use crate::ast::{EnumKind, Step, Traversal, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::object::{Object, Token};

/// Runs `step` if it is a filter step. Returns which traversers of `input` it keeps,
/// or `None` if `step` is not a filter step.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Option<Result<Vec<bool>, EngineError>> {
    let test: Test = match step.name {
        "has" => match has_test(interp, step) {
            Ok(test) => test,
            Err(err) => return Some(Err(err)),
        },
        "hasLabel" | "hasId" | "hasKey" | "hasValue" => match listed_test(interp, step) {
            Ok(test) => test,
            Err(err) => return Some(Err(err)),
        },
        "hasNot" => {
            let key = match interp.string_arg(step, 0) {
                Ok(key) => key,
                Err(err) => return Some(Err(err)),
            };
            Box::new(move |i, t| {
                Ok(i.properties(&t.object, std::slice::from_ref(&key))?
                    .is_empty())
            })
        }
        "is" => {
            let pred = match step.args.first().map(|a| interp.predicate_or_eq(a)) {
                Some(Ok(pred)) => pred,
                Some(Err(err)) => return Some(Err(err)),
                None => return Some(Err(invalid("`is` needs an argument"))),
            };
            Box::new(move |_, t| Ok(pred.test(&t.object) == Some(true)))
        }
        "where" => return Some(where_step(interp, step, mods, input)),
        "not" | "filter" | "and" | "or" => return Some(traversal_filter(interp, step, input)),
        "simplePath" | "cyclicPath" => {
            let simple = step.name == "simplePath";
            Box::new(move |_, t| Ok(is_simple(t) == simple))
        }
        _ => return None,
    };

    Some(input.iter().map(|t| test(interp, t)).collect())
}

/// Returns true if no object occurs twice in the path of `traverser`.
fn is_simple(traverser: &Traverser) -> bool {
    let objects: Vec<&Object> = traverser.path.objects().collect();
    objects
        .iter()
        .enumerate()
        .all(|(i, a)| objects.iter().skip(i.saturating_add(1)).all(|b| a != b))
}

/// The test of one traverser.
type Test = Box<dyn Fn(&mut Interp<'_>, &Traverser) -> Result<bool, EngineError>>;

/// What a `has` step reads from the element.
enum HasKey {
    /// A property key.
    Property(String),
    /// An element token, as in `has(T.label, "person")`.
    Token(Token),
}

/// Returns the test of a `has` step.
fn has_test(interp: &Interp<'_>, step: &Step) -> Result<Test, EngineError> {
    let (label, key_arg, value_arg) = match step.args.as_slice() {
        [key] => (None, key, None),
        [key, value] => (None, key, Some(value)),
        [label, key, value] => (Some(interp.value(label)?), key, Some(value)),
        _ => return Err(invalid("`has` takes one to three arguments")),
    };
    let key = match &key_arg.kind {
        ValueKind::Enum(e) if e.kind == EnumKind::T => Token::from_name(e.name)
            .map(HasKey::Token)
            .ok_or_else(|| invalid(format!("`T.{}` is not an element token", e.name)))?,
        _ => match interp.value(key_arg)? {
            Object::String(s) => HasKey::Property(s),
            Object::Null => return Ok(Box::new(|_, _| Ok(false))),
            other => return Err(invalid(format!("`has` expects a key, found {other}"))),
        },
    };
    let check = match value_arg.map(|v| &v.kind) {
        None => ValueCheck::Exists,
        Some(ValueKind::Traversal(t)) => ValueCheck::Traversal(t.clone()),
        Some(_) => ValueCheck::Pred(
            value_arg.map_or(Ok(Pred::Within(Vec::new())), |v| interp.predicate_or_eq(v))?,
        ),
    };

    Ok(Box::new(move |i, t| {
        if let Some(label) = &label
            && token_value(&t.object, Token::Label).as_ref() != Some(label)
        {
            return Ok(false);
        }

        let values = match &key {
            HasKey::Property(k) => i
                .property_values(&t.object, std::slice::from_ref(k))
                .unwrap_or_default(),
            HasKey::Token(token) => token_value(&t.object, *token).into_iter().collect(),
        };
        check.matches(i, t, &values)
    }))
}

/// How a `has` step checks the values of a key.
enum ValueCheck {
    /// The key exists.
    Exists,
    /// A value satisfies the predicate.
    Pred(Pred),
    /// A value equals the first result of the traversal, started at the element.
    Traversal(Traversal),
}

impl ValueCheck {
    /// Returns true if `values` pass the check.
    fn matches(
        &self,
        interp: &mut Interp<'_>,
        traverser: &Traverser,
        values: &[Object],
    ) -> Result<bool, EngineError> {
        match self {
            ValueCheck::Exists => Ok(!values.is_empty()),
            ValueCheck::Pred(pred) => Ok(values.iter().any(|v| pred.test(v) == Some(true))),
            ValueCheck::Traversal(traversal) => {
                let expected = interp.eval_child(traversal, vec![traverser.clone()])?;
                Ok(expected
                    .first()
                    .is_some_and(|e| values.iter().any(|v| v.compares_equal(&e.object))))
            }
        }
    }
}

/// Returns the test of `hasLabel`, `hasId`, `hasKey` or `hasValue`: the read value is
/// one of the arguments, or satisfies the predicate argument.
fn listed_test(interp: &Interp<'_>, step: &Step) -> Result<Test, EngineError> {
    let pred = match step.args.as_slice() {
        [
            single @ Value {
                kind: ValueKind::Predicate(_),
                ..
            },
        ] => interp.predicate_or_eq(single)?,
        [single] => match interp.value(single)? {
            Object::List(items) | Object::Set(items) => Pred::Within(items),
            other => Pred::Within(vec![other]),
        },
        args => Pred::Within(interp.values(args)?),
    };
    let pred = match (step.name, pred) {
        ("hasId", Pred::Within(items)) => Pred::Within(with_numeric_ids(items)),
        (_, pred) => pred,
    };
    let read: fn(&Object) -> Vec<Object> = match step.name {
        "hasLabel" => |o| token_value(o, Token::Label).into_iter().collect(),
        "hasId" => |o| token_value(o, Token::Id).into_iter().collect(),
        "hasKey" => |o| token_value(o, Token::Key).into_iter().collect(),
        _ => |o| token_value(o, Token::Value).into_iter().collect(),
    };

    Ok(Box::new(move |_, t| {
        Ok(read(&t.object).iter().any(|v| pred.test(v) == Some(true)))
    }))
}

/// Returns `ids` with the number of each string that holds an integer added, so that
/// `hasId("1")` finds the element with the id `1`.
pub(crate) fn with_numeric_ids(ids: Vec<Object>) -> Vec<Object> {
    let mut all = ids.clone();
    for id in ids {
        if let Object::String(s) = id
            && let Ok(n) = s.parse::<i64>()
        {
            all.push(Object::Long(n));
        }
    }

    all
}

/// Runs `not`, `filter`, `and` and `or` with traversal arguments.
fn traversal_filter(
    interp: &mut Interp<'_>,
    step: &Step,
    input: &[Traverser],
) -> Result<Vec<bool>, EngineError> {
    let traversals: Vec<&Traversal> = step.args.iter().filter_map(Value::as_traversal).collect();
    if traversals.len() != step.args.len() {
        return Err(invalid(format!("`{}` expects traversals", step.name)));
    }

    let mut keep = Vec::with_capacity(input.len());
    for t in input {
        let mut results = Vec::with_capacity(traversals.len());
        for traversal in &traversals {
            results.push(interp.where_traversal(traversal, t)?);
        }

        keep.push(match step.name {
            "not" => !results.iter().any(|r| *r),
            "and" => results.iter().all(|r| *r),
            _ => results.iter().any(|r| *r),
        });
    }

    Ok(keep)
}

/// Runs `where` with a predicate or a traversal.
fn where_step(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Result<Vec<bool>, EngineError> {
    match step.args.as_slice() {
        [
            Value {
                kind: ValueKind::Traversal(traversal),
                ..
            },
        ] => input
            .iter()
            .map(|t| interp.where_traversal(traversal, t))
            .collect(),
        [
            Value {
                kind: ValueKind::Predicate(p),
                ..
            },
        ] => {
            let pred = interp.predicate(p)?;
            input
                .iter()
                .map(|t| interp.where_predicate(&pred, None, mods, t))
                .collect()
        }
        [
            start,
            Value {
                kind: ValueKind::Predicate(p),
                ..
            },
        ] => {
            let start = match interp.value(start)? {
                Object::String(label) => label,
                other => return Err(invalid(format!("`where` expects a label, found {other}"))),
            };
            let pred = interp.predicate(p)?;
            input
                .iter()
                .map(|t| interp.where_predicate(&pred, Some(&start), mods, t))
                .collect()
        }
        _ => Err(invalid("`where` expects a predicate or a traversal")),
    }
}

impl Interp<'_> {
    /// Returns true if `traversal` gives a result for `traverser`.
    ///
    /// A leading `as("a")` starts the traversal at the object labeled `a`, and a final
    /// `as("b")` keeps only the results equal to the object labeled `b`.
    pub(crate) fn where_traversal(
        &mut self,
        traversal: &Traversal,
        traverser: &Traverser,
    ) -> Result<bool, EngineError> {
        let mut steps: &[Step] = &traversal.steps;
        let mut start = traverser.clone();
        if let Some((first, rest)) = steps.split_first()
            && first.name == "as"
            && !rest.is_empty()
        {
            let label = self.string_arg(first, 0)?;
            match self.select_label(traverser, &label, Pop::Last) {
                Some(object) => start.object = object,
                None => return Ok(false),
            }
            steps = rest;
        }

        let end = match steps.split_last() {
            Some((last, rest)) if last.name == "as" && !rest.is_empty() => {
                steps = rest;
                Some(self.string_arg(last, 0)?)
            }
            _ => None,
        };
        let child = Traversal {
            anonymous_root: traversal.anonymous_root,
            steps: steps.to_vec(),
            span: traversal.span,
        };
        let results = self.eval_child(&child, vec![start])?;
        let Some(end) = end else {
            return Ok(!results.is_empty());
        };

        let Some(expected) = self.select_label(traverser, &end, Pop::Last) else {
            return Ok(false);
        };
        Ok(results.iter().any(|r| r.object == expected))
    }

    /// Tests `where(start, pred)` for `traverser`. The string arguments of `pred` name
    /// step labels. The `by` modulators project both sides.
    fn where_predicate(
        &mut self,
        pred: &Pred,
        start: Option<&str>,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<bool, EngineError> {
        let left_object = match start {
            Some(label) => match self.select_label(traverser, label, Pop::Last) {
                Some(object) => object,
                None => return Ok(false),
            },
            None => traverser.object.clone(),
        };
        let first_by = mods.by.first().copied();
        let second_by = mods.by.get(1).copied().or(first_by);
        let Some(left) = self.by_value(first_by, &traverser.split(left_object))? else {
            return Ok(false);
        };

        let mut missing = false;
        let resolved = pred.map_objects(&mut |object| {
            let Object::String(label) = object else {
                return Ok(object.clone());
            };
            let found = match self.select_label(traverser, label, Pop::Last) {
                Some(found) => self.by_value(second_by, &traverser.split(found))?,
                None => None,
            };
            missing |= found.is_none();
            Ok(found.unwrap_or(Object::Null))
        })?;
        if missing {
            return Ok(false);
        }

        Ok(resolved.test(&left) == Some(true))
    }

    /// Returns the object labeled `label` in the path of `traverser`, or the side effect
    /// `label`.
    pub(crate) fn select_label(
        &self,
        traverser: &Traverser,
        label: &str,
        pop: Pop,
    ) -> Option<Object> {
        let mut labeled = traverser.path.labeled(label).cloned().collect::<Vec<_>>();
        if labeled.is_empty() {
            return self.side_effect(label).cloned();
        }

        match pop {
            Pop::First => labeled.into_iter().next(),
            Pop::Last => labeled.pop(),
            Pop::All => Some(Object::List(labeled)),
        }
    }
}

/// Which labeled objects a `select` reads when a label occurs more than once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pop {
    /// The first object.
    First,
    /// The last object.
    Last,
    /// All objects, as a list.
    All,
}
