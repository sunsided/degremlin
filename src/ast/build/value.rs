//! Conversion of CST values to typed values of one parameter [`Kind`].
//!
//! Each kind follows its rule in `Gremlin.g4`. A conversion returns
//! [`Miss::NoMatch`] when the value has another shape, so that the overload
//! matcher can try the next overload, and [`Miss::Error`] when the value has
//! the right shape but is invalid.

use super::call::{Seg, segments, single_arg};
use super::literal;
use super::traversal::{nested_traversal, terminated_traversal};
use super::{Conv, Miss, call};
use crate::ast::enums::{EnumKind, EnumValue};
use crate::ast::keywords::is_keyword;
use crate::ast::predicate::{Predicate, PredicateKind};
use crate::ast::steps::{self, Kind, PredicateNamespace};
use crate::ast::value::{
    MapEntry, MapKey, Number, NumberKind, Strategy, StrategyOption, StringLiteral, Value, ValueKind,
};
use crate::error::{ErrorKind, GremlinError, Span};
use crate::syntax::SyntaxKind;
use crate::syntax::ast::{self as cst, AstNode};

/// The enum kinds a generic literal accepts, in grammar order. `Model` is
/// only accepted qualified.
const LITERAL_ENUMS: &[EnumKind] = &[
    EnumKind::T,
    EnumKind::Cardinality,
    EnumKind::Direction,
    EnumKind::Merge,
    EnumKind::Pick,
    EnumKind::Dt,
    EnumKind::GType,
    EnumKind::Model,
];

/// The functions that build literals, such as `datetime(…)`.
const LITERAL_FUNCTIONS: &[&str] = &[
    "datetime", "DateTime", "UUID", "Duration", "Binary", "Geometry", "geometry", "PDT",
];

/// Returns true if `name` is a function that builds a literal.
pub(super) fn is_literal_function(name: &str) -> bool {
    LITERAL_FUNCTIONS.contains(&name)
}

/// Converts `node` to a value of `kind`.
pub(super) fn convert(kind: Kind, node: &cst::Value) -> Conv<Value> {
    let span = node.span();
    let value = |kind| Ok(Value { kind, span });
    match kind {
        Kind::Str => value(ValueKind::String(string(node)?)),
        Kind::StrNull => nullable(node, |n| string(n).map(ValueKind::String)),
        Kind::StrArg => or_variable(node, |n| string(n).map(ValueKind::String)),
        Kind::StrNullArg => {
            or_variable(node, |n| nullable(n, |n| string(n).map(ValueKind::String)))
        }
        Kind::Int => value(ValueKind::Number(integer(node)?)),
        Kind::IntArg => or_variable(node, |n| integer(n).map(ValueKind::Number)),
        Kind::Num => value(ValueKind::Number(numeric(node)?)),
        Kind::Bool => value(boolean(node)?),
        Kind::Lit => generic_literal(node),
        Kind::Arg => or_variable(node, generic_literal),
        Kind::Map => map(node),
        Kind::MapArg => or_variable(node, map),
        Kind::MapNullArg => or_variable(node, |n| nullable(n, |n| map(n).map(|v| v.kind))),
        Kind::Trav => value(ValueKind::Traversal(traversal(node)?)),
        Kind::Pred => value(ValueKind::Predicate(predicate(node)?)),
        Kind::Cardinality => cardinality(node),
        Kind::Function => enum_of(node, &[EnumKind::T, EnumKind::Column]),
        Kind::Date => date(node),
        Kind::Strategy => strategy(node),
        Kind::Class => value(ValueKind::Class(class(node)?)),
        Kind::GeoArg => or_variable(node, geometry),
        Kind::WithKey => with_key(node),
        Kind::WithValue => with_value(node),
        _ => enum_of(node, &[simple_enum_kind(kind)]),
    }
}

/// Returns the enum kind of a kind that is one enum class.
fn simple_enum_kind(kind: Kind) -> EnumKind {
    match kind {
        Kind::Scope => EnumKind::Scope,
        Kind::Column => EnumKind::Column,
        Kind::Pop => EnumKind::Pop,
        Kind::Order => EnumKind::Order,
        Kind::BiFunction => EnumKind::Operator,
        Kind::Direction => EnumKind::Direction,
        Kind::Merge => EnumKind::Merge,
        Kind::Dt => EnumKind::Dt,
        Kind::GType => EnumKind::GType,
        Kind::Barrier => EnumKind::Barrier,
        _ => EnumKind::T,
    }
}

/// Returns the segments of `node` if it is a chain.
fn chain_segs(node: &cst::Value) -> Option<Vec<Seg>> {
    match node {
        cst::Value::Chain(chain) => Some(segments(chain)),
        _ => None,
    }
}

/// Returns the word of `node` if it is a chain of one name, such as `id`.
fn single_name(node: &cst::Value) -> Option<String> {
    let segs = chain_segs(node)?;
    match segs.as_slice() {
        [seg] if seg.args.is_none() => Some(seg.name.clone()),
        _ => None,
    }
}

/// Returns the token of `node` if it is a literal node.
fn literal_token(node: &cst::Value) -> Option<crate::syntax::SyntaxToken> {
    match node {
        cst::Value::Literal(lit) => lit.token(),
        _ => None,
    }
}

/// Converts a string literal.
fn string(node: &cst::Value) -> Conv<StringLiteral> {
    literal_token(node)
        .and_then(|t| literal::string(&t))
        .ok_or(Miss::NoMatch)
}

/// Converts an integer literal.
fn integer(node: &cst::Value) -> Conv<Number> {
    literal_token(node)
        .filter(|t| t.kind() == SyntaxKind::INTEGER)
        .and_then(|t| literal::number(&t))
        .ok_or(Miss::NoMatch)
}

/// Converts a numeric literal: an integer, a float, `NaN` or `Infinity`.
fn numeric(node: &cst::Value) -> Conv<Number> {
    if let Some(number) = literal_token(node).and_then(|t| literal::number(&t)) {
        return Ok(number);
    }

    let kind = match single_name(node).as_deref() {
        Some("NaN") => NumberKind::NaN,
        Some("Infinity") => NumberKind::Infinity,
        _ => return Err(Miss::NoMatch),
    };

    Ok(Number {
        text: single_name(node).unwrap_or_default(),
        kind,
    })
}

/// Converts `true` or `false`.
fn boolean(node: &cst::Value) -> Conv<ValueKind> {
    match single_name(node).as_deref() {
        Some("true") => Ok(ValueKind::Bool(true)),
        Some("false") => Ok(ValueKind::Bool(false)),
        _ => Err(Miss::NoMatch),
    }
}

/// Converts `null`, or else a value of `inner`.
fn nullable(node: &cst::Value, inner: impl Fn(&cst::Value) -> Conv<ValueKind>) -> Conv<Value> {
    let kind = if single_name(node).as_deref() == Some("null") {
        ValueKind::Null
    } else {
        inner(node)?
    };

    Ok(Value {
        kind,
        span: node.span(),
    })
}

/// Converts a value of `inner`, or else a variable.
fn or_variable<T: Into<ConvValue>>(
    node: &cst::Value,
    inner: impl Fn(&cst::Value) -> Conv<T>,
) -> Conv<Value> {
    match inner(node) {
        Ok(v) => Ok(v.into().into_value(node.span())),
        Err(Miss::NoMatch) => variable(node),
        Err(err) => Err(err),
    }
}

/// A conversion result that is either a whole value or a value kind.
pub(super) enum ConvValue {
    /// A value with its own span.
    Value(Value),
    /// A value kind that takes the span of its node.
    Kind(ValueKind),
}

impl ConvValue {
    /// Returns the value, with `span` for a bare kind.
    fn into_value(self, span: Span) -> Value {
        match self {
            ConvValue::Value(v) => v,
            ConvValue::Kind(kind) => Value { kind, span },
        }
    }
}

impl From<Value> for ConvValue {
    fn from(value: Value) -> Self {
        ConvValue::Value(value)
    }
}

impl From<ValueKind> for ConvValue {
    fn from(kind: ValueKind) -> Self {
        ConvValue::Kind(kind)
    }
}

/// Converts a variable: a single word that is no reserved word.
fn variable(node: &cst::Value) -> Conv<Value> {
    let name = single_name(node).ok_or(Miss::NoMatch)?;
    if is_keyword(&name) {
        return Err(reserved_word(&name, node.span()));
    }

    Ok(Value {
        kind: ValueKind::Variable(name),
        span: node.span(),
    })
}

/// Returns the error for a reserved word used as a name.
fn reserved_word(word: &str, span: Span) -> Miss {
    GremlinError::new(
        ErrorKind::ReservedWord {
            word: word.to_string(),
        },
        span,
    )
    .into()
}

/// Converts an enum constant of one of `kinds`, bare or qualified, trying
/// the kinds in order.
fn enum_of(node: &cst::Value, kinds: &[EnumKind]) -> Conv<Value> {
    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    let constant = match segs.as_slice() {
        [member] if member.args.is_none() => kinds.iter().find_map(|&kind| {
            kind.bare_member(&member.name).map(|name| EnumValue {
                kind,
                name,
                qualified: false,
            })
        }),
        [class, member] if class.args.is_none() && member.args.is_none() => {
            kinds.iter().find_map(|&kind| {
                (kind.class() == class.name)
                    .then(|| kind.member(&member.name))
                    .flatten()
                    .map(|name| EnumValue {
                        kind,
                        name,
                        qualified: true,
                    })
            })
        }
        _ => None,
    };

    constant
        .map(|c| Value {
            kind: ValueKind::Enum(c),
            span: node.span(),
        })
        .ok_or(Miss::NoMatch)
}

/// Converts a cardinality: a constant, or a constant called with a value
/// (`single(x)`, `Cardinality.list(x)`).
fn cardinality(node: &cst::Value) -> Conv<Value> {
    if let Ok(value) = enum_of(node, &[EnumKind::Cardinality]) {
        return Ok(value);
    }

    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    let (call, qualified) = match segs.as_slice() {
        [call] => (call, false),
        [class, call] if class.is_name("Cardinality") => (call, true),
        _ => return Err(Miss::NoMatch),
    };
    let name = EnumKind::Cardinality
        .member(&call.name)
        .ok_or(Miss::NoMatch)?;
    if call.args.is_none() {
        return Err(Miss::NoMatch);
    }

    let value = single_arg(Kind::Lit, call)?;

    Ok(Value {
        kind: ValueKind::CardinalityValue {
            cardinality: EnumValue {
                kind: EnumKind::Cardinality,
                name,
                qualified,
            },
            value: Box::new(value),
        },
        span: node.span(),
    })
}

/// Converts a generic literal, trying the alternatives of the
/// `genericLiteral` rule in grammar order.
fn generic_literal(node: &cst::Value) -> Conv<Value> {
    let span = node.span();
    let kind = match node {
        cst::Value::Literal(_) => token_literal(node)?,
        cst::Value::List(list) => ValueKind::List(items(list.items())?),
        cst::Value::Set(set) => ValueKind::Set(items(set.items())?),
        cst::Value::Map(_) => return map(node),
        cst::Value::Range(range) => range_literal(range)?,
        cst::Value::Paren(_) | cst::Value::New(_) => return Err(Miss::NoMatch),
        cst::Value::Chain(_) => return chain_literal(node),
    };

    Ok(Value { kind, span })
}

/// Converts a number, string or character token.
fn token_literal(node: &cst::Value) -> Conv<ValueKind> {
    let token = literal_token(node).ok_or(Miss::NoMatch)?;
    if let Some(number) = literal::number(&token) {
        return Ok(ValueKind::Number(number));
    }

    if let Some(string) = literal::string(&token) {
        return Ok(ValueKind::String(string));
    }

    literal::character(&token)
        .map(ValueKind::Char)
        .ok_or(Miss::NoMatch)
}

/// Converts the items of a list or set, each a generic literal.
fn items(nodes: impl Iterator<Item = cst::Value>) -> Conv<Vec<Value>> {
    nodes.map(|n| generic_literal(&n)).collect()
}

/// Converts a range literal: two integers or two strings.
fn range_literal(range: &cst::Range) -> Conv<ValueKind> {
    let (start, end) = range.start().zip(range.end()).ok_or(Miss::NoMatch)?;
    let int_range = convert(Kind::Int, &start).and_then(|s| Ok((s, convert(Kind::Int, &end)?)));
    let (start, end) = match int_range {
        Ok(pair) => pair,
        Err(_) => (convert(Kind::Str, &start)?, convert(Kind::Str, &end)?),
    };

    Ok(ValueKind::Range {
        start: Box::new(start),
        end: Box::new(end),
    })
}

/// Converts a chain in generic-literal position: a keyword literal, an enum
/// constant, a literal function, a traversal or a terminated traversal.
fn chain_literal(node: &cst::Value) -> Conv<Value> {
    let span = node.span();
    if let Ok(kind) = boolean(node) {
        return Ok(Value { kind, span });
    }

    match single_name(node).as_deref() {
        Some("null") => {
            return Ok(Value {
                kind: ValueKind::Null,
                span,
            });
        }
        Some("NaN" | "Infinity") => {
            return Ok(Value {
                kind: ValueKind::Number(numeric(node)?),
                span,
            });
        }
        _ => {}
    }

    if let Ok(value) = enum_of(node, LITERAL_ENUMS) {
        return Ok(value);
    }

    if let Ok(value) = cardinality(node) {
        return Ok(value);
    }

    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    if let [call] = segs.as_slice()
        && call.args.is_some()
        && is_literal_function(&call.name)
    {
        return literal_function(call).map(|kind| Value { kind, span });
    }

    if segs.first().is_some_and(|s| s.is_name("g")) {
        return terminated_traversal(&segs, span).map(|t| Value {
            kind: ValueKind::TerminatedTraversal(Box::new(t)),
            span,
        });
    }

    nested_traversal(&segs, span).map(|t| Value {
        kind: ValueKind::Traversal(t),
        span,
    })
}

/// Converts a call of a literal function such as `datetime('…')`.
fn literal_function(call: &Seg) -> Conv<ValueKind> {
    let args: Vec<cst::Value> = call
        .args
        .iter()
        .flatten()
        .map(|a| match a {
            cst::Arg::Value(v) => Ok(v.clone()),
            cst::Arg::Named(_) => Err(Miss::NoMatch),
        })
        .collect::<Conv<_>>()?;
    let kind = match (call.name.as_str(), args.as_slice()) {
        ("datetime" | "DateTime", []) => ValueKind::Date(None),
        ("datetime" | "DateTime", [s]) => ValueKind::Date(Some(string(s)?)),
        ("UUID", []) => ValueKind::Uuid(None),
        ("UUID", [s]) => ValueKind::Uuid(Some(string(s)?)),
        ("Binary", [s]) => ValueKind::Binary(string(s)?),
        ("Duration", [s, n, rest @ ..]) if rest.len() <= 1 => duration(s, n, rest.first())?,
        ("Geometry" | "geometry", [wkt, rest @ ..]) if rest.len() <= 1 => {
            geometry_call(call, wkt, rest.first())?
        }
        ("PDT", [t, v]) => pdt(t, v)?,
        _ => return Err(invalid_literal_call(call)),
    };

    Ok(kind)
}

/// Returns the error for a literal function called with wrong arguments.
fn invalid_literal_call(call: &Seg) -> Miss {
    let usage = match call.name.as_str() {
        "datetime" | "DateTime" => "datetime() or datetime(String)",
        "UUID" => "UUID() or UUID(String)",
        "Binary" => "Binary(String)",
        "Duration" => "Duration(int, int) or Duration(int, int, boolean)",
        "Geometry" | "geometry" => "Geometry(String) or Geometry(String, Model|int)",
        _ => "PDT(String, Map) or PDT(String, String)",
    };

    GremlinError::new(
        ErrorKind::InvalidArguments {
            method: call.name.clone(),
            overloads: vec![usage.to_string()],
        },
        call.span,
    )
    .into()
}

/// Converts the arguments of `Duration(seconds, nanos[, negative])`.
fn duration(
    seconds: &cst::Value,
    nanos: &cst::Value,
    negative: Option<&cst::Value>,
) -> Conv<ValueKind> {
    let negative = match negative {
        Some(node) => match boolean(node)? {
            ValueKind::Bool(b) => Some(b),
            _ => return Err(Miss::NoMatch),
        },
        None => None,
    };

    Ok(ValueKind::Duration {
        seconds: integer(seconds)?,
        nanos: integer(nanos)?,
        negative,
    })
}

/// Converts the arguments of `Geometry(wkt[, model])`. The model is a
/// `Model` constant (`CARTESIAN` or `GEOGRAPHIC`, bare or qualified) or an
/// integer.
fn geometry_call(call: &Seg, wkt: &cst::Value, model: Option<&cst::Value>) -> Conv<ValueKind> {
    let model = match model {
        Some(node) => Some(Box::new(geometry_model(node)?)),
        None => None,
    };
    let function = if call.name == "Geometry" {
        "Geometry"
    } else {
        "geometry"
    };

    Ok(ValueKind::Geometry {
        function,
        wkt: string(wkt)?,
        model,
    })
}

/// Converts the model of a geometry: `CARTESIAN`, `GEOGRAPHIC`, their
/// `Model.` forms, or an integer.
fn geometry_model(node: &cst::Value) -> Conv<Value> {
    if let Ok(number) = integer(node) {
        return Ok(Value {
            kind: ValueKind::Number(number),
            span: node.span(),
        });
    }

    let value = enum_of(node, &[EnumKind::Model]).or_else(|_| bare_geometry_model(node))?;
    match value.as_enum() {
        Some(c) if c.name != "OTHER" => Ok(value),
        _ => Err(Miss::NoMatch),
    }
}

/// Converts a bare `CARTESIAN` or `GEOGRAPHIC`, which only a geometry
/// literal accepts.
fn bare_geometry_model(node: &cst::Value) -> Conv<Value> {
    let name = single_name(node).ok_or(Miss::NoMatch)?;
    let name = ["CARTESIAN", "GEOGRAPHIC"]
        .into_iter()
        .find(|m| *m == name)
        .ok_or(Miss::NoMatch)?;

    Ok(Value {
        kind: ValueKind::Enum(EnumValue {
            kind: EnumKind::Model,
            name,
            qualified: false,
        }),
        span: node.span(),
    })
}

/// Converts the arguments of `PDT(type, value)`: the value is a map or a
/// string.
fn pdt(type_name: &cst::Value, value: &cst::Value) -> Conv<ValueKind> {
    let value = match map(value) {
        Ok(v) => v,
        Err(Miss::NoMatch) => convert(Kind::Str, value)?,
        Err(err) => return Err(err),
    };

    Ok(ValueKind::Pdt {
        type_name: string(type_name)?,
        value: Box::new(value),
    })
}

/// Converts a geometry literal.
fn geometry(node: &cst::Value) -> Conv<ValueKind> {
    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    match segs.as_slice() {
        [call] if call.args.is_some() && matches!(call.name.as_str(), "Geometry" | "geometry") => {
            literal_function(call)
        }
        _ => Err(Miss::NoMatch),
    }
}

/// Converts a date literal: `datetime(…)` or `DateTime(…)`.
fn date(node: &cst::Value) -> Conv<Value> {
    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    match segs.as_slice() {
        [call] if call.args.is_some() && matches!(call.name.as_str(), "datetime" | "DateTime") => {
            Ok(Value {
                kind: literal_function(call)?,
                span: node.span(),
            })
        }
        _ => Err(Miss::NoMatch),
    }
}

/// Converts a map literal.
fn map(node: &cst::Value) -> Conv<Value> {
    let cst::Value::Map(map) = node else {
        return Err(Miss::NoMatch);
    };
    let entries = map
        .entries()
        .map(|entry| map_entry(&entry))
        .collect::<Conv<Vec<_>>>()?;

    Ok(Value {
        kind: ValueKind::Map(entries),
        span: node.span(),
    })
}

/// Converts one map entry: its key and its generic-literal value.
fn map_entry(entry: &cst::MapEntry) -> Conv<MapEntry> {
    let (key, value) = entry.key().zip(entry.value()).ok_or(Miss::NoMatch)?;

    Ok(MapEntry {
        key: map_key(&key)?,
        value: generic_literal(&value)?,
        span: entry.span(),
    })
}

/// Converts a map key, following the `mapKey` rule.
fn map_key(node: &cst::Value) -> Conv<MapKey> {
    if let cst::Value::Paren(paren) = node {
        let inner = paren.value().ok_or(Miss::NoMatch)?;
        let value = paren_key(&inner)?;
        return Ok(MapKey::Value {
            value,
            parenthesized: true,
        });
    }

    if let Ok(value) = bare_key(node) {
        return Ok(MapKey::Value {
            value,
            parenthesized: false,
        });
    }

    single_name(node).map(MapKey::Name).ok_or(Miss::NoMatch)
}

/// Converts a map key in parentheses: a `T` or `Direction` constant, or any
/// key that may also stand without parentheses.
fn paren_key(node: &cst::Value) -> Conv<Value> {
    enum_of(node, &[EnumKind::T, EnumKind::Direction]).or_else(|_| bare_key(node))
}

/// Converts a map key without parentheses that is a value: a qualified `T`
/// or `Direction` constant, a collection, a string, a number or a geometry.
fn bare_key(node: &cst::Value) -> Conv<Value> {
    let span = node.span();
    let kind = match node {
        cst::Value::Set(set) => ValueKind::Set(items(set.items())?),
        cst::Value::List(list) => ValueKind::List(items(list.items())?),
        cst::Value::Map(_) => return map(node),
        cst::Value::Literal(_) => {
            let token = literal_token(node).ok_or(Miss::NoMatch)?;
            match (literal::string(&token), literal::number(&token)) {
                (Some(s), _) => ValueKind::String(s),
                (_, Some(n)) => ValueKind::Number(n),
                _ => return Err(Miss::NoMatch),
            }
        }
        cst::Value::Chain(_) => return chain_key(node),
        _ => return Err(Miss::NoMatch),
    };

    Ok(Value { kind, span })
}

/// Converts a chain map key: a qualified `T` or `Direction` constant,
/// `NaN`, `Infinity` or a geometry.
fn chain_key(node: &cst::Value) -> Conv<Value> {
    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    let span = node.span();
    if segs.len() == 2 {
        return enum_of(node, &[EnumKind::T, EnumKind::Direction]);
    }

    if let Ok(number) = numeric(node) {
        return Ok(Value {
            kind: ValueKind::Number(number),
            span,
        });
    }

    geometry(node).map(|kind| Value { kind, span })
}

/// Converts a nested traversal.
fn traversal(node: &cst::Value) -> Conv<crate::ast::query::Traversal> {
    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    nested_traversal(&segs, node.span())
}

/// Converts a predicate: a predicate call, optionally qualified, followed
/// by `and(…)`, `or(…)` and `negate()` calls.
pub(super) fn predicate(node: &cst::Value) -> Conv<Predicate> {
    let segs = chain_segs(node).ok_or(Miss::NoMatch)?;
    let (head, rest) = predicate_head(&segs)?;
    // Each link of the chain wraps the tree in one more level, which the
    // printer, the visitors and drop then walk recursively.
    if rest.len() > crate::parser::MAX_NESTING {
        let limit = crate::parser::MAX_NESTING;
        return Err(GremlinError::new(ErrorKind::NestingTooDeep { limit }, node.span()).into());
    }

    let mut pred = head;
    for seg in rest {
        let span = Span::new(node.span().start, seg.span.end);
        let kind = match seg.name.as_str() {
            "and" | "or" if seg.args.is_some() => {
                let other = predicate_arg(seg)?;
                if seg.name == "and" {
                    PredicateKind::And(Box::new(pred), Box::new(other))
                } else {
                    PredicateKind::Or(Box::new(pred), Box::new(other))
                }
            }
            "negate" if seg.is_empty_call("negate") => PredicateKind::Negate(Box::new(pred)),
            _ => return Err(Miss::NoMatch),
        };
        pred = Predicate { kind, span };
    }

    Ok(pred)
}

/// Converts the one predicate argument of `and(…)` or `or(…)`.
fn predicate_arg(seg: &Seg) -> Conv<Predicate> {
    match single_arg(Kind::Pred, seg)?.kind {
        ValueKind::Predicate(p) => Ok(p),
        _ => Err(Miss::NoMatch),
    }
}

/// Converts the first predicate call of a predicate chain. Returns it and
/// the segments after it.
fn predicate_head(segs: &[Seg]) -> Conv<(Predicate, &[Seg])> {
    let (call, qualified, rest) = match segs {
        [class, call, rest @ ..] if class.args.is_none() && is_predicate_class(&class.name) => {
            (call, Some(class.name.as_str()), rest)
        }
        [call, rest @ ..] => (call, None, rest),
        [] => return Err(Miss::NoMatch),
    };
    let info = steps::find_predicate(&call.name).ok_or(Miss::NoMatch)?;
    if call.args.is_none() || qualified.is_some_and(|ns| ns != info.namespace.as_str()) {
        return Err(Miss::NoMatch);
    }

    let (args, _) = call::match_overloads(info.name, info.overloads, call)?;
    let start = segs.first().map_or(call.span.start, |s| s.span.start);

    Ok((
        Predicate {
            kind: PredicateKind::Call {
                name: info.name,
                namespace: info.namespace,
                qualified: qualified.is_some(),
                args,
            },
            span: Span::new(start, call.span.end),
        },
        rest,
    ))
}

/// Returns true for `P`, `TextP` and `GeoP`.
fn is_predicate_class(name: &str) -> bool {
    [
        PredicateNamespace::P,
        PredicateNamespace::TextP,
        PredicateNamespace::GeoP,
    ]
    .iter()
    .any(|ns| ns.as_str() == name)
}

/// Converts a traversal strategy: `new X(k: v)`, `X(k: v)` or `X`.
fn strategy(node: &cst::Value) -> Conv<Value> {
    let (new_keyword, chain) = match node {
        cst::Value::New(new) => (true, new.chain().ok_or(Miss::NoMatch)?),
        cst::Value::Chain(chain) => (false, chain.clone()),
        _ => return Err(Miss::NoMatch),
    };
    let segs = segments(&chain);
    let [seg] = segs.as_slice() else {
        return Err(Miss::NoMatch);
    };
    if is_keyword(&seg.name) {
        return Err(reserved_word(&seg.name, seg.name_span));
    }

    let config = match &seg.args {
        Some(args) => Some(args.iter().map(strategy_option).collect::<Conv<Vec<_>>>()?),
        None => None,
    };

    Ok(Value {
        kind: ValueKind::Strategy(Strategy {
            new_keyword,
            class: seg.name.clone(),
            config,
        }),
        span: node.span(),
    })
}

/// Converts one `key: value` option of a strategy.
fn strategy_option(arg: &cst::Arg) -> Conv<StrategyOption> {
    let cst::Arg::Named(named) = arg else {
        return Err(GremlinError::new(
            ErrorKind::InvalidTraversal {
                message: "a strategy option must be written as `key: value`".into(),
            },
            arg.syntax().text_range().into_span(),
        )
        .into());
    };
    let key = named.key().ok_or(Miss::NoMatch)?;
    let value = named.value().ok_or(Miss::NoMatch)?;

    Ok(StrategyOption {
        key: key.text().to_string(),
        value: convert(Kind::Arg, &value)?,
        span: named.span(),
    })
}

/// Converts a strategy class name.
fn class(node: &cst::Value) -> Conv<String> {
    let name = single_name(node).ok_or(Miss::NoMatch)?;
    if is_keyword(&name) {
        return Err(reserved_word(&name, node.span()));
    }

    Ok(name)
}

/// Converts the key of the `with` step: an option key constant, or a string.
fn with_key(node: &cst::Value) -> Conv<Value> {
    let options = enum_of(
        node,
        &[
            EnumKind::ShortestPath,
            EnumKind::ConnectedComponent,
            EnumKind::PageRank,
            EnumKind::PeerPressure,
            EnumKind::Io,
            EnumKind::WithOptions,
        ],
    );
    let is_key = |c: &EnumValue| match c.kind {
        EnumKind::Io => matches!(c.name, "reader" | "writer"),
        EnumKind::WithOptions => matches!(c.name, "tokens" | "indexer"),
        _ => true,
    };
    match options {
        Ok(value) if value.as_enum().is_some_and(is_key) => Ok(value),
        _ => convert(Kind::Str, node),
    }
}

/// Converts the value of the `with` step: an option value constant, or a
/// generic literal.
fn with_value(node: &cst::Value) -> Conv<Value> {
    let options = enum_of(node, &[EnumKind::WithOptions, EnumKind::Io]);
    let is_value = |c: &EnumValue| match c.kind {
        EnumKind::Io => matches!(c.name, "gryo" | "graphson" | "graphml"),
        _ => c.name != "indexer",
    };
    match options {
        Ok(value) if value.as_enum().is_some_and(is_value) => Ok(value),
        _ => generic_literal(node),
    }
}

/// Converts a rowan text range to a [`Span`].
trait IntoSpan {
    /// Returns the span of the range.
    fn into_span(self) -> Span;
}

impl IntoSpan for rowan::TextRange {
    fn into_span(self) -> Span {
        Span::new(self.start().into(), self.end().into())
    }
}
