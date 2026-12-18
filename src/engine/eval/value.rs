//! The conversion of AST argument values to runtime objects.

use super::{Interp, invalid, unsupported};
use crate::ast::{EnumKind, MapKey, Number, NumberKind, Step, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::object::{Object, Token};

impl Interp<'_> {
    /// Returns the runtime object of the literal `value`. Variables take their value
    /// from the options.
    ///
    /// # Errors
    ///
    /// Returns an error for a predicate, a traversal or a strategy, which are not
    /// objects, and for literals that the engine does not support.
    pub(crate) fn value(&self, value: &Value) -> Result<Object, EngineError> {
        match &value.kind {
            ValueKind::Null => Ok(Object::Null),
            ValueKind::Bool(b) => Ok(Object::Bool(*b)),
            ValueKind::Number(n) => number(n),
            ValueKind::String(s) => Ok(Object::String(s.value.clone())),
            ValueKind::Char(c) => Ok(Object::Char(*c)),
            ValueKind::List(items) => Ok(Object::List(self.values(items)?)),
            ValueKind::Set(items) => {
                let mut set: Vec<Object> = Vec::new();
                for item in self.values(items)? {
                    if !set.contains(&item) {
                        set.push(item);
                    }
                }

                Ok(Object::Set(set))
            }
            ValueKind::Map(entries) => {
                let mut map: Vec<(Object, Object)> = Vec::new();
                for entry in entries {
                    let key = match &entry.key {
                        MapKey::Name(name) => Object::String(name.clone()),
                        MapKey::Value { value, .. } => self.value(value)?,
                    };
                    let value = self.value(&entry.value)?;
                    insert(&mut map, key, value);
                }

                Ok(Object::Map(map))
            }
            ValueKind::Enum(constant) if constant.kind == EnumKind::T => {
                Token::from_name(constant.name)
                    .map(Object::Token)
                    .ok_or_else(|| {
                        invalid(format!("`T.{}` is not an element token", constant.name))
                    })
            }
            ValueKind::Enum(constant) if constant.kind == EnumKind::Direction => {
                Ok(Object::String(constant.name.to_uppercase()))
            }
            ValueKind::Enum(constant) if constant.kind == EnumKind::Merge => {
                Ok(Object::String(format!("Merge.{}", constant.name)))
            }
            ValueKind::CardinalityValue { value, .. } => self.value(value),
            ValueKind::Variable(name) => self.param(name),
            ValueKind::TerminatedTraversal(_) => {
                Err(unsupported("a terminated traversal as a value"))
            }
            _ => Err(unsupported(format!(
                "the value `{}`",
                crate::ast::ToGremlin::to_gremlin(value)
            ))),
        }
    }

    /// Returns the runtime objects of `values`.
    pub(crate) fn values(&self, values: &[Value]) -> Result<Vec<Object>, EngineError> {
        values.iter().map(|v| self.value(v)).collect()
    }

    /// Returns the object of argument `index` of `step`.
    pub(crate) fn arg(&self, step: &Step, index: usize) -> Result<Object, EngineError> {
        let value = step
            .args
            .get(index)
            .ok_or_else(|| invalid(format!("`{}` has no argument {index}", step.name)))?;
        self.value(value)
    }

    /// Returns argument `index` of `step` as a string.
    pub(crate) fn string_arg(&self, step: &Step, index: usize) -> Result<String, EngineError> {
        match self.arg(step, index)? {
            Object::String(s) => Ok(s),
            other => Err(invalid(format!(
                "`{}` expects a string, found {other}",
                step.name
            ))),
        }
    }

    /// Returns the string arguments of `step` from `start` on, as for `out("a", "b")`.
    /// A `null` argument is skipped.
    pub(crate) fn string_args(
        &self,
        step: &Step,
        start: usize,
    ) -> Result<Vec<String>, EngineError> {
        let mut strings = Vec::new();
        for value in step.args.iter().skip(start) {
            match self.value(value)? {
                Object::String(s) => strings.push(s),
                Object::Null => {}
                Object::List(items) | Object::Set(items) => {
                    for item in items {
                        if let Object::String(s) = item {
                            strings.push(s);
                        }
                    }
                }
                other => {
                    return Err(invalid(format!(
                        "`{}` expects strings, found {other}",
                        step.name
                    )));
                }
            }
        }

        Ok(strings)
    }

    /// Returns the integer value of `value`, as for `limit(2)`.
    pub(crate) fn integer(&self, value: &Value) -> Result<i64, EngineError> {
        match self.value(value)? {
            Object::Byte(n) => Ok(i64::from(n)),
            Object::Short(n) => Ok(i64::from(n)),
            Object::Int(n) => Ok(i64::from(n)),
            Object::Long(n) => Ok(n),
            Object::BigInt(n) => i64::try_from(n).map_err(|_| invalid("the integer is too large")),
            other => Err(invalid(format!("expected an integer, found {other}"))),
        }
    }
}

/// Inserts `key` with `value` into `map`, replacing the value of an equal key.
pub(crate) fn insert(map: &mut Vec<(Object, Object)>, key: Object, value: Object) {
    match map.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => map.push((key, value)),
    }
}

/// Returns the object of a number literal, typed by its suffix as in `Gremlin.g4`.
///
/// Integers without a suffix are `int` if they fit, then `long`, then `BigInteger`.
/// Floats without a suffix are `double`.
fn number(n: &Number) -> Result<Object, EngineError> {
    let suffix = n.text.chars().last().map(|c| c.to_ascii_lowercase());
    let is_hex = n.text.contains(['x', 'X']);
    match n.kind {
        NumberKind::NaN => Ok(Object::Double(f64::NAN)),
        NumberKind::Infinity if n.text.starts_with('-') => Ok(Object::Double(f64::NEG_INFINITY)),
        NumberKind::Infinity => Ok(Object::Double(f64::INFINITY)),
        NumberKind::Integer => {
            let value = n
                .as_integer()
                .ok_or_else(|| unsupported(format!("the integer `{}`", n.text)))?;
            let suffix = if is_hex && suffix == Some('b') {
                None
            } else {
                suffix
            };
            integer(value, suffix, &n.text)
        }
        NumberKind::Float => float(n, suffix),
    }
}

/// Returns the integer `value` with the type of `suffix`.
fn integer(value: i128, suffix: Option<char>, text: &str) -> Result<Object, EngineError> {
    let out_of_range = || invalid(format!("the integer `{text}` is out of range"));
    match suffix {
        Some('b') => i8::try_from(value)
            .map(Object::Byte)
            .map_err(|_| out_of_range()),
        Some('s') => i16::try_from(value)
            .map(Object::Short)
            .map_err(|_| out_of_range()),
        Some('i') => i32::try_from(value)
            .map(Object::Int)
            .map_err(|_| out_of_range()),
        Some('l') => i64::try_from(value)
            .map(Object::Long)
            .map_err(|_| out_of_range()),
        Some('n') => Ok(Object::BigInt(value)),
        _ => Ok(i32::try_from(value)
            .map(Object::Int)
            .or_else(|_| i64::try_from(value).map(Object::Long))
            .unwrap_or(Object::BigInt(value))),
    }
}

/// Returns the float literal `n` with the type of `suffix`.
fn float(n: &Number, suffix: Option<char>) -> Result<Object, EngineError> {
    let digits = n
        .text
        .trim_end_matches(['f', 'F', 'd', 'D', 'm', 'M'])
        .replace('_', "");
    let value: f64 = digits
        .parse()
        .map_err(|_| invalid(format!("the number `{}` is not valid", n.text)))?;

    Ok(match suffix {
        Some('f') => Object::Float(narrow(value)),
        Some('m') => Object::Decimal(value),
        _ => Object::Double(value),
    })
}

/// Returns `value` rounded to the nearest `f32`.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a float literal rounds to the nearest f32, as Java parses a float"
)]
pub(crate) fn narrow(value: f64) -> f32 {
    value as f32
}
