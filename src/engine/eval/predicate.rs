//! Predicates: `P`, `TextP` and the ternary logic of their tests.

use std::cmp::Ordering;

use super::{Interp, invalid, unsupported};
use crate::ast::{Predicate, PredicateKind, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::object::{NumberType, Object};

/// A compiled predicate.
#[derive(Debug, Clone)]
pub(crate) enum Pred {
    /// A comparison with one object: `eq`, `neq`, `lt`, `lte`, `gt`, `gte`.
    Compare(CompareOp, Object),
    /// `inside(a, b)`: `a < x < b`.
    Inside(Object, Object),
    /// `outside(a, b)`: `x < a` or `x > b`.
    Outside(Object, Object),
    /// `between(a, b)`: `a <= x < b`.
    Between(Object, Object),
    /// `within(…)`: equal to one of the objects.
    Within(Vec<Object>),
    /// `without(…)`: equal to none of the objects.
    Without(Vec<Object>),
    /// A string test, and true if it is negated, as in `notContaining`.
    Text(TextOp, String, bool),
    /// `typeOf(GType)`: the object has the type.
    TypeOf(String),
    /// `not(p)` and `p.negate()`.
    Not(Box<Pred>),
    /// `p.and(q)`.
    And(Box<Pred>, Box<Pred>),
    /// `p.or(q)`.
    Or(Box<Pred>, Box<Pred>),
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompareOp {
    /// `eq`.
    Eq,
    /// `neq`.
    Neq,
    /// `lt`.
    Lt,
    /// `lte`.
    Lte,
    /// `gt`.
    Gt,
    /// `gte`.
    Gte,
}

/// A string test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextOp {
    /// `containing`.
    Containing,
    /// `startingWith`.
    StartingWith,
    /// `endingWith`.
    EndingWith,
}

impl Pred {
    /// Tests `object` with ternary logic: `Some(true)`, `Some(false)`, or `None` if the
    /// test is an error, such as a number compared with a string. A filter keeps a
    /// traverser only for `Some(true)`, and `not` keeps an error.
    pub(crate) fn test(&self, object: &Object) -> Option<bool> {
        match self {
            Pred::Compare(op, other) => compare(*op, object, other),
            Pred::Inside(low, high) => and(
                compare(CompareOp::Gt, object, low),
                compare(CompareOp::Lt, object, high),
            ),
            Pred::Outside(low, high) => or(
                compare(CompareOp::Lt, object, low),
                compare(CompareOp::Gt, object, high),
            ),
            Pred::Between(low, high) => and(
                compare(CompareOp::Gte, object, low),
                compare(CompareOp::Lt, object, high),
            ),
            Pred::Within(items) => Some(items.iter().any(|item| object.compares_equal(item))),
            Pred::Without(items) => Some(!items.iter().any(|item| object.compares_equal(item))),
            Pred::Text(op, text, negated) => {
                let s = object.as_str()?;
                let found = match op {
                    TextOp::Containing => s.contains(text.as_str()),
                    TextOp::StartingWith => s.starts_with(text.as_str()),
                    TextOp::EndingWith => s.ends_with(text.as_str()),
                };
                Some(found != *negated)
            }
            Pred::TypeOf(gtype) => Some(has_type(object, gtype)),
            Pred::Not(inner) => inner.test(object).map(|b| !b),
            Pred::And(a, b) => and(a.test(object), b.test(object)),
            Pred::Or(a, b) => or(a.test(object), b.test(object)),
        }
    }

    /// Returns the predicate with each argument object replaced by `f` of it. `where`
    /// uses it to read step labels. A collection that replaces an item of `within` or
    /// `without` adds its items.
    pub(crate) fn map_objects(
        &self,
        f: &mut impl FnMut(&Object) -> Result<Object, EngineError>,
    ) -> Result<Pred, EngineError> {
        let mut list = |items: &[Object]| -> Result<Vec<Object>, EngineError> {
            let mut resolved = Vec::with_capacity(items.len());
            for item in items {
                match f(item)? {
                    Object::List(inner) | Object::Set(inner) => resolved.extend(inner),
                    other => resolved.push(other),
                }
            }
            Ok(resolved)
        };
        Ok(match self {
            Pred::Compare(op, o) => Pred::Compare(*op, f(o)?),
            Pred::Inside(a, b) => Pred::Inside(f(a)?, f(b)?),
            Pred::Outside(a, b) => Pred::Outside(f(a)?, f(b)?),
            Pred::Between(a, b) => Pred::Between(f(a)?, f(b)?),
            Pred::Within(items) => Pred::Within(list(items)?),
            Pred::Without(items) => Pred::Without(list(items)?),
            Pred::Not(inner) => Pred::Not(Box::new(inner.map_objects(f)?)),
            Pred::And(a, b) => Pred::And(Box::new(a.map_objects(f)?), Box::new(b.map_objects(f)?)),
            Pred::Or(a, b) => Pred::Or(Box::new(a.map_objects(f)?), Box::new(b.map_objects(f)?)),
            other => other.clone(),
        })
    }
}

/// Returns the ternary `and`: false if one side is false, else error if one side is an
/// error.
fn and(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// Returns the ternary `or`: true if one side is true, else error if one side is an
/// error.
fn or(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

/// Compares `object` with `other` with `op`. Equality of objects that do not compare is
/// false; an order comparison of them is an error.
fn compare(op: CompareOp, object: &Object, other: &Object) -> Option<bool> {
    match op {
        CompareOp::Eq => Some(object.compares_equal(other) && !is_nan(object)),
        CompareOp::Neq => Some(!object.compares_equal(other) || is_nan(object)),
        CompareOp::Lt => object.compare(other).map(|o| o == Ordering::Less),
        CompareOp::Lte => object.compare(other).map(|o| o != Ordering::Greater),
        CompareOp::Gt => object.compare(other).map(|o| o == Ordering::Greater),
        CompareOp::Gte => object.compare(other).map(|o| o != Ordering::Less),
    }
}

/// Returns true for a NaN float.
fn is_nan(object: &Object) -> bool {
    match object {
        Object::Float(f) => f.is_nan(),
        Object::Double(f) | Object::Decimal(f) => f.is_nan(),
        _ => false,
    }
}

/// Returns true if `object` has the `GType` named `gtype`, in any case.
fn has_type(object: &Object, gtype: &str) -> bool {
    let number = object.number_type();
    match gtype.to_ascii_uppercase().as_str() {
        "NULL" => matches!(object, Object::Null),
        "BOOLEAN" => matches!(object, Object::Bool(_)),
        "NUMBER" => number.is_some(),
        "BYTE" => number == Some(NumberType::Byte),
        "SHORT" => number == Some(NumberType::Short),
        "INT" => number == Some(NumberType::Int),
        "LONG" => number == Some(NumberType::Long),
        "BIGINT" => number == Some(NumberType::BigInt),
        "FLOAT" => number == Some(NumberType::Float),
        "DOUBLE" => number == Some(NumberType::Double),
        "BIGDECIMAL" => number == Some(NumberType::Decimal),
        "CHAR" => matches!(object, Object::Char(_)),
        "STRING" => matches!(object, Object::String(_)),
        "LIST" => matches!(object, Object::List(_)),
        "SET" => matches!(object, Object::Set(_)),
        "MAP" => matches!(object, Object::Map(_)),
        "VERTEX" => matches!(object, Object::Vertex(_)),
        "EDGE" => matches!(object, Object::Edge(_)),
        "VPROPERTY" => matches!(object, Object::VertexProperty(_)),
        "PROPERTY" => matches!(object, Object::Property(_)),
        "PATH" => matches!(object, Object::Path(_)),
        _ => false,
    }
}

impl Interp<'_> {
    /// Compiles the AST predicate `predicate`.
    ///
    /// # Errors
    ///
    /// Returns an error for `regex`, the geometry predicates and wrong arguments.
    pub(crate) fn predicate(&self, predicate: &Predicate) -> Result<Pred, EngineError> {
        match &predicate.kind {
            PredicateKind::Call { name, args, .. } => self.predicate_call(name, args),
            PredicateKind::And(a, b) => Ok(Pred::And(
                Box::new(self.predicate(a)?),
                Box::new(self.predicate(b)?),
            )),
            PredicateKind::Or(a, b) => Ok(Pred::Or(
                Box::new(self.predicate(a)?),
                Box::new(self.predicate(b)?),
            )),
            PredicateKind::Negate(inner) => Ok(Pred::Not(Box::new(self.predicate(inner)?))),
        }
    }

    /// Returns the predicate of `value`: a predicate value, or `eq(value)` for any other
    /// value, as `is(5)` and `has("age", 29)` mean.
    pub(crate) fn predicate_or_eq(&self, value: &Value) -> Result<Pred, EngineError> {
        match &value.kind {
            ValueKind::Predicate(p) => self.predicate(p),
            _ => Ok(Pred::Compare(CompareOp::Eq, self.value(value)?)),
        }
    }

    /// Compiles the predicate call `name(args)`.
    fn predicate_call(&self, name: &str, args: &[Value]) -> Result<Pred, EngineError> {
        let one = |index: usize| -> Result<Object, EngineError> {
            let value = args.get(index).ok_or_else(|| {
                invalid(format!(
                    "`{name}` needs {} arguments",
                    index.saturating_add(1)
                ))
            })?;
            self.value(value)
        };
        let text = |negated: bool, op: TextOp| -> Result<Pred, EngineError> {
            match one(0)? {
                Object::String(s) => Ok(Pred::Text(op, s, negated)),
                other => Err(invalid(format!("`{name}` expects a string, found {other}"))),
            }
        };

        match name {
            "eq" => Ok(Pred::Compare(CompareOp::Eq, one(0)?)),
            "neq" => Ok(Pred::Compare(CompareOp::Neq, one(0)?)),
            "lt" => Ok(Pred::Compare(CompareOp::Lt, one(0)?)),
            "lte" => Ok(Pred::Compare(CompareOp::Lte, one(0)?)),
            "gt" => Ok(Pred::Compare(CompareOp::Gt, one(0)?)),
            "gte" => Ok(Pred::Compare(CompareOp::Gte, one(0)?)),
            "inside" => Ok(Pred::Inside(one(0)?, one(1)?)),
            "outside" => Ok(Pred::Outside(one(0)?, one(1)?)),
            "between" => Ok(Pred::Between(one(0)?, one(1)?)),
            "within" | "without" => {
                let items = self.collection_args(args)?;
                Ok(if name == "within" {
                    Pred::Within(items)
                } else {
                    Pred::Without(items)
                })
            }
            "not" => match args.first().map(|a| &a.kind) {
                Some(ValueKind::Predicate(p)) => Ok(Pred::Not(Box::new(self.predicate(p)?))),
                _ => Err(invalid("`not` expects a predicate")),
            },
            "containing" => text(false, TextOp::Containing),
            "notContaining" => text(true, TextOp::Containing),
            "startingWith" => text(false, TextOp::StartingWith),
            "notStartingWith" => text(true, TextOp::StartingWith),
            "endingWith" => text(false, TextOp::EndingWith),
            "notEndingWith" => text(true, TextOp::EndingWith),
            "typeOf" => match args.first().and_then(Value::as_enum) {
                Some(gtype) => Ok(Pred::TypeOf(gtype.name.to_string())),
                None => Err(invalid("`typeOf` expects a GType")),
            },
            other => Err(unsupported(format!("the predicate `{other}`"))),
        }
    }

    /// Returns the objects of `within(…)`: the arguments, or the items of a single
    /// list argument.
    fn collection_args(&self, args: &[Value]) -> Result<Vec<Object>, EngineError> {
        let objects = self.values(args)?;
        Ok(match objects.as_slice() {
            [Object::List(items) | Object::Set(items)] => items.clone(),
            _ => objects,
        })
    }
}
