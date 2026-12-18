//! Arithmetic on number objects, with the type promotion of Gremlin.
//!
//! An operation on two numbers gives the wider type of the two. An integer result
//! that overflows its type moves to the next wider integer type, up to `BigInteger`.
//! A `BigInteger` result that overflows `i128` is an
//! [`EngineErrorKind::Arithmetic`] error.

use super::invalid;
use super::value::narrow;
use crate::engine::object::{NumberType, NumberValue, Object, to_f64};
use crate::engine::{EngineError, EngineErrorKind};

/// An arithmetic operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    /// Addition.
    Add,
    /// Subtraction.
    Sub,
    /// Multiplication.
    Mul,
    /// Division. Integer division truncates toward zero.
    Div,
}

/// Returns `a op b`.
///
/// # Errors
///
/// Returns an error if an operand is not a number, for an integer division by zero,
/// and for an overflow of `BigInteger`.
pub(crate) fn apply(op: Op, a: &Object, b: &Object) -> Result<Object, EngineError> {
    let (Some(ta), Some(tb)) = (a.number_type(), b.number_type()) else {
        return Err(invalid(format!("cannot compute with {a} and {b}")));
    };
    let (Some(va), Some(vb)) = (a.number_value(), b.number_value()) else {
        return Err(invalid(format!("cannot compute with {a} and {b}")));
    };
    let wide = ta.max(tb);
    match (va, vb) {
        (NumberValue::Integer(x), NumberValue::Integer(y)) => integer(op, x, y, wide),
        _ => Ok(float(op, to_f64(va), to_f64(vb), wide)),
    }
}

/// Returns `x op y` as an integer of type `wide` or wider.
fn integer(op: Op, x: i128, y: i128, wide: NumberType) -> Result<Object, EngineError> {
    let result = match op {
        Op::Add => x.checked_add(y),
        Op::Sub => x.checked_sub(y),
        Op::Mul => x.checked_mul(y),
        Op::Div if y == 0 => {
            return Err(EngineError::new(
                EngineErrorKind::Arithmetic,
                "division by zero",
            ));
        }
        Op::Div => x.checked_div(y),
    };
    let result = result.ok_or_else(|| {
        EngineError::new(EngineErrorKind::Arithmetic, "the integer result overflows")
    })?;

    Ok(fit_integer(result, wide))
}

/// Returns `value` as an integer object of type `wide`, or of the narrowest wider type
/// that holds it.
pub(crate) fn fit_integer(value: i128, wide: NumberType) -> Object {
    if wide <= NumberType::Byte
        && let Ok(n) = i8::try_from(value)
    {
        return Object::Byte(n);
    }

    if wide <= NumberType::Short
        && let Ok(n) = i16::try_from(value)
    {
        return Object::Short(n);
    }

    if wide <= NumberType::Int
        && let Ok(n) = i32::try_from(value)
    {
        return Object::Int(n);
    }

    if wide <= NumberType::Long
        && let Ok(n) = i64::try_from(value)
    {
        return Object::Long(n);
    }

    Object::BigInt(value)
}

/// Returns `x op y` as a float of type `wide`: `float`, `double` or `BigDecimal`.
fn float(op: Op, x: f64, y: f64, wide: NumberType) -> Object {
    let result = match op {
        Op::Add => x + y,
        Op::Sub => x - y,
        Op::Mul => x * y,
        Op::Div => x / y,
    };

    match wide {
        NumberType::Float => Object::Float(narrow(result)),
        NumberType::Decimal => Object::Decimal(result),
        _ => Object::Double(result),
    }
}

/// Returns the sum of `items`, or `None` if `items` has no numbers. Nulls are
/// skipped.
///
/// # Errors
///
/// Returns an error if an item is not a number, or if the sum overflows.
pub(crate) fn sum<'a>(
    items: impl IntoIterator<Item = &'a Object>,
) -> Result<Option<Object>, EngineError> {
    let mut total: Option<Object> = None;
    for item in items {
        if *item == Object::Null {
            continue;
        }

        total = Some(match total {
            None if item.is_number() => item.clone(),
            None => return Err(invalid(format!("cannot sum {item}"))),
            Some(acc) => apply(Op::Add, &acc, item)?,
        });
    }

    Ok(total)
}

/// Returns the mean of `items` as a double, or `None` if `items` is empty. Nulls are
/// skipped, but items that are all null give null. A `BigDecimal` input gives a
/// `BigDecimal` mean.
///
/// # Errors
///
/// Returns an error if an item is not a number.
pub(crate) fn mean<'a>(
    items: impl IntoIterator<Item = &'a Object>,
) -> Result<Option<Object>, EngineError> {
    let mut total = 0.0_f64;
    let mut count = 0_u32;
    let mut nulls = false;
    let mut decimal = false;
    for item in items {
        if *item == Object::Null {
            nulls = true;
            continue;
        }

        let Some(value) = item.number_value() else {
            return Err(invalid(format!("cannot average {item}")));
        };
        decimal |= item.number_type() == Some(NumberType::Decimal);
        total += to_f64(value);
        count = count.saturating_add(1);
    }

    if count == 0 {
        return Ok(nulls.then_some(Object::Null));
    }

    let mean = total / f64::from(count);
    Ok(Some(if decimal {
        Object::Decimal(mean)
    } else {
        Object::Double(mean)
    }))
}

/// Returns `operator(a, b)` for the `Operator` constant named `operator`, as `sack`
/// and the side-effect reducers apply it.
///
/// # Errors
///
/// Returns an error for an operand of the wrong type, an arithmetic error, and an
/// operator that the engine does not support.
pub(crate) fn operator(operator: &str, a: &Object, b: &Object) -> Result<Object, EngineError> {
    match operator {
        "sum" => apply(Op::Add, a, b),
        "minus" => apply(Op::Sub, a, b),
        "mult" => apply(Op::Mul, a, b),
        "div" => apply(Op::Div, a, b),
        "assign" => Ok(b.clone()),
        "min" | "max" => {
            let order = a.compare(b).unwrap_or_else(|| a.order(b));
            let keep_a = (order == std::cmp::Ordering::Greater) == (operator == "max");
            Ok(if keep_a { a.clone() } else { b.clone() })
        }
        "and" | "or" => match (a, b) {
            (Object::Bool(x), Object::Bool(y)) => Ok(Object::Bool(if operator == "and" {
                *x && *y
            } else {
                *x || *y
            })),
            _ => Err(invalid(format!("`Operator.{operator}` expects booleans"))),
        },
        "addAll" => match (a, b) {
            (Object::List(x), Object::List(y) | Object::Set(y)) => {
                Ok(Object::List(x.iter().chain(y).cloned().collect()))
            }
            (Object::Set(x), Object::List(y) | Object::Set(y)) => {
                let mut set = x.clone();
                for item in y {
                    if !set.contains(item) {
                        set.push(item.clone());
                    }
                }
                Ok(Object::Set(set))
            }
            (Object::Map(x), Object::Map(y)) => {
                let mut map = x.clone();
                for (k, v) in y {
                    super::value::insert(&mut map, k.clone(), v.clone());
                }
                Ok(Object::Map(map))
            }
            _ => Err(invalid("`Operator.addAll` expects collections")),
        },
        other => Err(super::unsupported(format!("`Operator.{other}`"))),
    }
}

/// Returns the number `number` as the type `wide`, which must be as wide as its type.
pub(crate) fn widen(number: &Object, wide: NumberType) -> Object {
    match (number.number_value(), wide) {
        (Some(NumberValue::Integer(n)), wide) if wide <= NumberType::BigInt => fit_integer(n, wide),
        (Some(value), NumberType::Float) => Object::Float(narrow(to_f64(value))),
        (Some(value), NumberType::Decimal) => Object::Decimal(to_f64(value)),
        (Some(value), _) => Object::Double(to_f64(value)),
        (None, _) => number.clone(),
    }
}
