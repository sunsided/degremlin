//! The string steps, such as `toUpper` and `format`, and the conversion steps
//! `asString`, `asNumber` and `asBool`.

use super::access::Direction;
use super::filter::Pop;
use super::map::round_robin;
use super::number::fit_integer;
use super::value::narrow;
use super::{Interp, Mods, Traverser, invalid};
use crate::ast::{EnumKind, Step, Value, ValueKind};
use crate::engine::EngineError;
use crate::engine::graph::Graph;
use crate::engine::object::{NumberType, NumberValue, Object, to_f64};

/// The string steps that apply to one string.
const STRING_STEPS: &[&str] = &[
    "toUpper",
    "toLower",
    "trim",
    "lTrim",
    "rTrim",
    "length",
    "reverse",
    "asString",
    "asNumber",
    "asBool",
    "concat",
    "split",
    "substring",
    "replace",
];

/// Runs `step` if it is a string or conversion step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Option<Result<Vec<Traverser>, EngineError>> {
    if step.name == "format" {
        return Some(input.iter().try_fold(Vec::new(), |mut output, t| {
            if let Some(text) = interp.format(step, mods, t)? {
                output.push(t.split(Object::String(text)));
            }
            Ok(output)
        }));
    }

    if !STRING_STEPS.contains(&step.name) {
        return None;
    }

    let local = step
        .args
        .first()
        .and_then(Value::as_enum)
        .is_some_and(|e| e.kind == EnumKind::Scope && e.name == "local");
    let mut output = Vec::with_capacity(input.len());
    for traverser in input {
        let result = match (&traverser.object, local) {
            (Object::List(items) | Object::Set(items), true) => items
                .iter()
                .map(|item| interp.string_step(step, &traverser.split(item.clone())))
                .collect::<Result<Vec<_>, _>>()
                .map(Object::List),
            _ => interp.string_step(step, traverser),
        };
        match result {
            Ok(object) => output.push(traverser.split(object)),
            Err(err) => return Some(Err(err)),
        }
    }

    Some(Ok(output))
}

impl Interp<'_> {
    /// Applies the string step `step` to the object of `traverser`.
    fn string_step(&mut self, step: &Step, traverser: &Traverser) -> Result<Object, EngineError> {
        let object = &traverser.object;
        match step.name {
            "asString" if *object == Object::Null => Err(invalid("`asString` cannot convert null")),
            "asString" => Ok(Object::String(java_string(self.graph(), object))),
            "asNumber" => as_number(
                object,
                step.args.iter().find_map(Value::as_enum).map(|e| e.name),
            ),
            "asBool" => as_bool(object),
            "concat" => self.concat(step, traverser),
            _ if *object == Object::Null => Ok(Object::Null),
            _ => {
                let Object::String(s) = object else {
                    return Err(invalid(format!(
                        "`{}` expects a string, found {object}",
                        step.name
                    )));
                };
                self.string_function(step, s)
            }
        }
    }

    /// Applies a string function step to the string `s`.
    fn string_function(&self, step: &Step, s: &str) -> Result<Object, EngineError> {
        let strings: Vec<Option<String>> = step
            .args
            .iter()
            .filter(|a| a.as_enum().is_none())
            .map(|a| match self.value(a)? {
                Object::String(s) => Ok(Some(s)),
                Object::Null => Ok(None),
                other => Err(invalid(format!(
                    "`{}` expects string arguments, found {other}",
                    step.name
                ))),
            })
            .collect::<Result<_, _>>()
            .or_else(|err| {
                if step.name == "substring" {
                    Ok(Vec::new())
                } else {
                    Err(err)
                }
            })?;
        Ok(match step.name {
            "toUpper" => Object::String(s.to_uppercase()),
            "toLower" => Object::String(s.to_lowercase()),
            "trim" => Object::String(s.trim().to_string()),
            "lTrim" => Object::String(s.trim_start().to_string()),
            "rTrim" => Object::String(s.trim_end().to_string()),
            "reverse" => Object::String(s.chars().rev().collect()),
            "length" => Object::Int(
                i32::try_from(s.chars().count()).map_err(|_| invalid("the string is too long"))?,
            ),
            "split" => split(s, strings.first().cloned().flatten().as_deref()),
            "replace" => match (strings.first(), strings.get(1)) {
                (Some(Some(from)), Some(Some(to))) => Object::String(s.replace(from.as_str(), to)),
                _ => Object::String(s.to_string()),
            },
            _ => self.substring(step, s)?,
        })
    }

    /// Runs `substring(start)` or `substring(start, end)`. A negative index counts
    /// from the end. Indexes outside the string are clamped.
    fn substring(&self, step: &Step, s: &str) -> Result<Object, EngineError> {
        let chars: Vec<char> = s.chars().collect();
        let len = i64::try_from(chars.len()).unwrap_or(i64::MAX);
        let resolve = |n: i64| {
            let n = if n < 0 { len.saturating_add(n) } else { n };
            usize::try_from(n.clamp(0, len)).unwrap_or(0)
        };
        let args: Vec<&Value> = step.args.iter().filter(|a| a.as_enum().is_none()).collect();
        let start = match args.first() {
            Some(arg) => resolve(self.integer(arg)?),
            None => 0,
        };
        let end = match args.get(1) {
            Some(arg) => resolve(self.integer(arg)?),
            None => chars.len(),
        };

        Ok(Object::String(chars.iter().take(end).skip(start).collect()))
    }

    /// Runs `concat(…)`: appends the string arguments, or the first results of the
    /// traversal arguments. Null values are skipped.
    fn concat(&mut self, step: &Step, traverser: &Traverser) -> Result<Object, EngineError> {
        let mut text = match &traverser.object {
            Object::String(s) => Some(s.clone()),
            Object::Null => None,
            other => return Err(invalid(format!("`concat` expects a string, found {other}"))),
        };
        for arg in &step.args {
            let value = match &arg.kind {
                ValueKind::Traversal(t) => self
                    .eval_child(t, vec![traverser.clone()])?
                    .into_iter()
                    .next()
                    .map_or(Object::Null, |t| t.object),
                _ => self.value(arg)?,
            };
            match value {
                Object::String(s) => text.get_or_insert_with(String::new).push_str(&s),
                Object::Null => {}
                other => return Err(invalid(format!("`concat` expects strings, found {other}"))),
            }
        }

        Ok(text.map_or(Object::Null, Object::String))
    }

    /// Runs `format(text)`: replaces each `%{name}` with the property, map entry or
    /// step label `name`, and each `%{_}` with the next `by` value. Returns `None` if a
    /// placeholder has no value.
    fn format(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        traverser: &Traverser,
    ) -> Result<Option<String>, EngineError> {
        let template = self.string_arg(step, 0)?;
        let mut output = String::new();
        let mut rest = template.as_str();
        let mut by_index = 0;
        while let Some(start) = rest.find("%{") {
            let Some(len) = rest.get(start..).and_then(|r| r.find('}')) else {
                break;
            };
            output.push_str(rest.get(..start).unwrap_or_default());
            let name = rest
                .get(start.saturating_add(2)..start.saturating_add(len))
                .unwrap_or_default();
            rest = rest
                .get(start.saturating_add(len).saturating_add(1)..)
                .unwrap_or_default();
            let value = if name == "_" {
                let by = round_robin(&mods.by, by_index);
                by_index = by_index.saturating_add(1);
                self.by_value(by, traverser)?
            } else {
                self.property_value(&traverser.object, name)
                    .or_else(|| self.select_label(traverser, name, Pop::Last))
            };
            let Some(value) = value else {
                return Ok(None);
            };
            output.push_str(&java_string(self.graph(), &value));
        }

        output.push_str(rest);
        Ok(Some(output))
    }
}

/// Splits `s` at `separator`: at whitespace for `None`, into characters for `""`.
fn split(s: &str, separator: Option<&str>) -> Object {
    let parts: Vec<Object> = match separator {
        None => s
            .split_whitespace()
            .map(|p| Object::String(p.to_string()))
            .collect(),
        Some("") => s.chars().map(|c| Object::String(c.to_string())).collect(),
        Some(sep) => s
            .split(sep)
            .map(|p| Object::String(p.to_string()))
            .collect(),
    };

    Object::List(parts)
}

/// Runs `asBool`: numbers are true unless zero or NaN, strings must be `true` or
/// `false` in any case.
fn as_bool(object: &Object) -> Result<Object, EngineError> {
    match object {
        Object::Bool(b) => Ok(Object::Bool(*b)),
        Object::String(s) if s.eq_ignore_ascii_case("true") => Ok(Object::Bool(true)),
        Object::String(s) if s.eq_ignore_ascii_case("false") => Ok(Object::Bool(false)),
        other => match other.number_value() {
            Some(NumberValue::Integer(n)) => Ok(Object::Bool(n != 0)),
            Some(NumberValue::Float(f)) => Ok(Object::Bool(f != 0.0 && !f.is_nan())),
            None => Err(invalid(format!("cannot parse {other} as a boolean"))),
        },
    }
}

/// Runs `asNumber` and `asNumber(GType)`: parses a string, then converts to the type.
fn as_number(object: &Object, gtype: Option<&str>) -> Result<Object, EngineError> {
    let number = match object {
        Object::String(s) => parse_number(s)?,
        other if other.is_number() => other.clone(),
        other => return Err(invalid(format!("cannot parse {other} as a number"))),
    };
    let Some(gtype) = gtype else {
        return Ok(number);
    };

    convert(&number, gtype)
}

/// Parses a string as an `int`, a `long`, a `BigInteger` or a `double`.
fn parse_number(s: &str) -> Result<Object, EngineError> {
    let text = s.trim();
    if let Ok(n) = text.parse::<i128>() {
        return Ok(fit_integer(n, NumberType::Int));
    }

    text.parse::<f64>()
        .ok()
        .filter(|_| text.chars().any(|c| c.is_ascii_digit()))
        .map(Object::Double)
        .ok_or_else(|| invalid(format!("cannot parse the string '{s}' as a number")))
}

/// Converts the number `number` to the `GType` named `gtype`. A float becomes an
/// integer by truncation. A value out of the range of the type is an error.
fn convert(number: &Object, gtype: &str) -> Result<Object, EngineError> {
    let value = number
        .number_value()
        .ok_or_else(|| invalid("expected a number"))?;
    let overflow = || invalid(format!("the number {number} does not fit in {gtype}"));
    let integer = || -> Result<i128, EngineError> {
        match value {
            NumberValue::Integer(n) => Ok(n),
            NumberValue::Float(f) => truncate(f).ok_or_else(overflow),
        }
    };
    Ok(match gtype.to_ascii_uppercase().as_str() {
        "BYTE" => Object::Byte(i8::try_from(integer()?).map_err(|_| overflow())?),
        "SHORT" => Object::Short(i16::try_from(integer()?).map_err(|_| overflow())?),
        "INT" => Object::Int(i32::try_from(integer()?).map_err(|_| overflow())?),
        "LONG" => Object::Long(i64::try_from(integer()?).map_err(|_| overflow())?),
        "BIGINT" => Object::BigInt(integer()?),
        "FLOAT" => Object::Float(narrow(to_f64(value))),
        "DOUBLE" => Object::Double(to_f64(value)),
        "BIGDECIMAL" => Object::Decimal(to_f64(value)),
        "NUMBER" => number.clone(),
        other => return Err(invalid(format!("`asNumber` does not convert to {other}"))),
    })
}

/// Returns `f` truncated toward zero, or `None` if it is not finite or does not fit
/// in an `i128`.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the value is finite and inside the i128 range, checked before the cast"
)]
fn truncate(f: f64) -> Option<i128> {
    let bound = 1.7e38_f64;
    (f.is_finite() && f.abs() < bound).then(|| f.trunc() as i128)
}

/// Returns the string form of `object` as Java's `toString` gives it.
pub(crate) fn java_string(graph: &dyn Graph, object: &Object) -> String {
    let items = |items: &[Object]| {
        items
            .iter()
            .map(|i| java_string(graph, i))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match object {
        Object::Null => "null".to_string(),
        Object::Bool(b) => b.to_string(),
        Object::Byte(n) => n.to_string(),
        Object::Short(n) => n.to_string(),
        Object::Int(n) => n.to_string(),
        Object::Long(n) => n.to_string(),
        Object::BigInt(n) => n.to_string(),
        Object::Float(f) => format!("{f:?}"),
        Object::Double(f) | Object::Decimal(f) => format!("{f:?}"),
        Object::Char(c) => c.to_string(),
        Object::String(s) => s.clone(),
        Object::List(list) | Object::Set(list) => format!("[{}]", items(list)),
        Object::Map(entries) => {
            let entries: Vec<String> = entries
                .iter()
                .map(|(k, v)| format!("{}={}", java_string(graph, k), java_string(graph, v)))
                .collect();
            format!("{{{}}}", entries.join(", "))
        }
        Object::Vertex(v) => format!("v[{}]", java_string(graph, &v.id)),
        Object::Edge(e) => {
            let end = |d: Direction| match (graph.edge_vertices(e), d) {
                (Some((out, _)), Direction::Out) => java_string(graph, &out.id),
                (Some((_, into)), _) => java_string(graph, &into.id),
                (None, _) => String::new(),
            };
            format!(
                "e[{}][{}-{}->{}]",
                java_string(graph, &e.id),
                end(Direction::Out),
                e.label,
                end(Direction::In)
            )
        }
        Object::VertexProperty(p) => format!("vp[{}->{}]", p.key, java_string(graph, &p.value)),
        Object::Property(p) => format!("p[{}->{}]", p.key, java_string(graph, &p.value)),
        Object::Path(path) => format!(
            "path[{}]",
            items(&path.objects().cloned().collect::<Vec<_>>())
        ),
        Object::Token(t) => t.name().to_string(),
    }
}
