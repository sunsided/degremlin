//! The conversion of Rust values to Gremlin argument values.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Debug;

use crate::ast::value::{Strategy, StrategyOption};
use crate::ast::{
    EnumKind, EnumValue, MapEntry, MapKey, Number, NumberKind, Predicate, PredicateKind,
    PredicateNamespace, StringLiteral, Value, ValueKind,
};
use crate::error::Span;

/// Returns a value of `kind` with an empty span.
pub(super) fn spanless(kind: ValueKind) -> Value {
    Value {
        kind,
        span: Span::default(),
    }
}

/// Returns a number value with the literal `text`.
fn number(text: String, kind: NumberKind) -> Value {
    spanless(ValueKind::Number(Number { text, kind }))
}

/// Returns a string value without the `s` suffix.
fn string(value: String) -> Value {
    spanless(ValueKind::String(StringLiteral {
        value,
        suffix: false,
    }))
}

/// Returns the float literal for `x`, with the type `suffix` of `Gremlin.g4`: `f` for
/// a float and `d` for a double.
///
/// NaN becomes `NaN` and the infinities become `Infinity` and `-Infinity`, because a
/// float literal cannot write them. The `{:?}` format keeps the `.0` of a whole
/// number, so `1.0` does not print as the integer `1`.
fn float(x: impl Debug, nan: bool, infinite: bool, negative: bool, suffix: char) -> Value {
    if nan {
        return number("NaN".to_string(), NumberKind::NaN);
    }

    if infinite {
        let text = if negative { "-Infinity" } else { "Infinity" };
        return number(text.to_string(), NumberKind::Infinity);
    }

    number(format!("{x:?}{suffix}"), NumberKind::Float)
}

/// A Rust value that converts to one Gremlin argument value.
///
/// The integer types print with the type suffix of `Gremlin.g4`:
///
/// | Rust | Gremlin | Example |
/// |---|---|---|
/// | `i8` | byte | `1b` |
/// | `i16` | short | `1s` |
/// | `i32`, `u8`, `u16` | int | `1` |
/// | `i64`, `u32` | long | `1L` |
/// | `u64`, `usize` | long, or `BigInteger` above `i64::MAX` | `1L` |
/// | `i128`, `u128` | `BigInteger` | `1n` |
/// | `f32` | float | `1.5f` |
/// | `f64` | double | `1.5d` |
///
/// Strings, `char` and `bool` become literals. `None` becomes `null`. A `Vec`, an
/// array or a slice becomes a list. A set becomes a set, and a map becomes a map.
/// [`Pred`], [`Const`], [`super::AnonymousTraversal`] and [`StrategyBuilder`] become
/// a predicate, an enum constant, a traversal and a strategy. A [`Value`] passes as it
/// is.
pub trait IntoValue {
    /// Converts `self` to a Gremlin value.
    fn into_value(self) -> Value;
}

impl IntoValue for Value {
    fn into_value(self) -> Value {
        self
    }
}

impl IntoValue for &str {
    fn into_value(self) -> Value {
        string(self.to_string())
    }
}

impl IntoValue for String {
    fn into_value(self) -> Value {
        string(self)
    }
}

impl IntoValue for &String {
    fn into_value(self) -> Value {
        string(self.clone())
    }
}

impl IntoValue for char {
    fn into_value(self) -> Value {
        spanless(ValueKind::Char(self))
    }
}

impl IntoValue for bool {
    fn into_value(self) -> Value {
        spanless(ValueKind::Bool(self))
    }
}

/// Implements [`IntoValue`] for integer types with the literal suffix `$suffix`.
macro_rules! integer_values {
    ($($ty:ty => $suffix:literal),* $(,)?) => {
        $(
            impl IntoValue for $ty {
                fn into_value(self) -> Value {
                    number(format!("{self}{}", $suffix), NumberKind::Integer)
                }
            }
        )*
    };
}

integer_values! {
    i8 => "b",
    i16 => "s",
    i32 => "",
    u8 => "",
    u16 => "",
    i64 => "L",
    u32 => "L",
    i128 => "n",
    u128 => "n",
}

/// Implements [`IntoValue`] for unsigned types that print as a long (`L`) if the value
/// fits in an `i64`, and as a `BigInteger` (`n`) if it does not.
macro_rules! unsigned_values {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoValue for $ty {
                fn into_value(self) -> Value {
                    let suffix = if i64::try_from(self).is_ok() { "L" } else { "n" };
                    number(format!("{self}{suffix}"), NumberKind::Integer)
                }
            }
        )*
    };
}

unsigned_values!(u64, usize);

impl IntoValue for f32 {
    fn into_value(self) -> Value {
        float(
            self,
            self.is_nan(),
            self.is_infinite(),
            self.is_sign_negative(),
            'f',
        )
    }
}

impl IntoValue for f64 {
    fn into_value(self) -> Value {
        float(
            self,
            self.is_nan(),
            self.is_infinite(),
            self.is_sign_negative(),
            'd',
        )
    }
}

impl<T: IntoValue> IntoValue for Option<T> {
    fn into_value(self) -> Value {
        self.map_or_else(|| spanless(ValueKind::Null), IntoValue::into_value)
    }
}

/// Returns the list value of `items`.
fn list(items: impl IntoIterator<Item = impl IntoValue>) -> Value {
    spanless(ValueKind::List(
        items.into_iter().map(IntoValue::into_value).collect(),
    ))
}

/// Returns the set value of `items`.
fn set(items: impl IntoIterator<Item = impl IntoValue>) -> Value {
    spanless(ValueKind::Set(
        items.into_iter().map(IntoValue::into_value).collect(),
    ))
}

/// Returns the map value of `entries`. A `T` or `Direction` key is written in
/// parentheses, as `Gremlin.g4` requires.
fn map(entries: impl IntoIterator<Item = (impl IntoValue, impl IntoValue)>) -> Value {
    let entries = entries
        .into_iter()
        .map(|(key, value)| {
            let key = key.into_value();
            let parenthesized = matches!(&key.kind, ValueKind::Enum(_));
            MapEntry {
                key: MapKey::Value {
                    value: key,
                    parenthesized,
                },
                value: value.into_value(),
                span: Span::default(),
            }
        })
        .collect();

    spanless(ValueKind::Map(entries))
}

impl<T: IntoValue> IntoValue for Vec<T> {
    fn into_value(self) -> Value {
        list(self)
    }
}

impl<T: IntoValue, const N: usize> IntoValue for [T; N] {
    fn into_value(self) -> Value {
        list(self)
    }
}

impl<T: IntoValue + Clone> IntoValue for &[T] {
    fn into_value(self) -> Value {
        list(self.iter().cloned())
    }
}

impl<T: IntoValue> IntoValue for BTreeSet<T> {
    fn into_value(self) -> Value {
        set(self)
    }
}

impl<T: IntoValue, S> IntoValue for HashSet<T, S> {
    fn into_value(self) -> Value {
        set(self)
    }
}

impl<K: IntoValue, V: IntoValue> IntoValue for BTreeMap<K, V> {
    fn into_value(self) -> Value {
        map(self)
    }
}

impl<K: IntoValue, V: IntoValue, S> IntoValue for HashMap<K, V, S> {
    fn into_value(self) -> Value {
        map(self)
    }
}

/// The arguments of one method call.
///
/// `()` is no argument, an [`IntoValue`] is one argument, and a tuple of up to 12
/// [`IntoValue`]s is one argument per element. [`args`] makes [`Args`] from a list
/// whose length is only known at run time.
pub trait IntoArgs {
    /// Converts `self` to the argument values.
    fn into_args(self) -> Vec<Value>;
}

impl IntoArgs for () {
    fn into_args(self) -> Vec<Value> {
        Vec::new()
    }
}

impl<A: IntoValue> IntoArgs for A {
    fn into_args(self) -> Vec<Value> {
        vec![self.into_value()]
    }
}

/// Implements [`IntoArgs`] for a tuple of [`IntoValue`]s.
macro_rules! tuple_args {
    ($($name:ident),+) => {
        impl<$($name: IntoValue),+> IntoArgs for ($($name,)+) {
            #[expect(non_snake_case, reason = "the bindings reuse the type parameter names")]
            fn into_args(self) -> Vec<Value> {
                let ($($name,)+) = self;
                vec![$($name.into_value()),+]
            }
        }
    };
}

tuple_args!(A);
tuple_args!(A, B);
tuple_args!(A, B, C);
tuple_args!(A, B, C, D);
tuple_args!(A, B, C, D, E);
tuple_args!(A, B, C, D, E, F);
tuple_args!(A, B, C, D, E, F, G);
tuple_args!(A, B, C, D, E, F, G, H);
tuple_args!(A, B, C, D, E, F, G, H, I);
tuple_args!(A, B, C, D, E, F, G, H, I, J);
tuple_args!(A, B, C, D, E, F, G, H, I, J, K);
tuple_args!(A, B, C, D, E, F, G, H, I, J, K, L);

/// Arguments whose number is only known at run time. [`args`] makes them.
#[derive(Debug, Clone, PartialEq)]
pub struct Args(Vec<Value>);

impl IntoArgs for Args {
    fn into_args(self) -> Vec<Value> {
        self.0
    }
}

/// Returns each item of `items` as one argument, as in `.values(args(keys))`.
#[must_use]
pub fn args(items: impl IntoIterator<Item = impl IntoValue>) -> Args {
    Args(items.into_iter().map(IntoValue::into_value).collect())
}

/// Returns the variable `name`: a query parameter that the server binds.
///
/// The name must be a Gremlin identifier that is not a keyword. Otherwise the
/// traversal does not build.
#[must_use]
pub fn var(name: impl Into<String>) -> Value {
    spanless(ValueKind::Variable(name.into()))
}

/// Returns the strategy class `name`, as in `withoutStrategies(ReadOnlyStrategy)`.
#[must_use]
pub fn class(name: impl Into<String>) -> Value {
    spanless(ValueKind::Class(name.into()))
}

/// An enum constant, such as [`super::T::ID`]. It prints qualified: `T.id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Const(EnumValue);

impl Const {
    /// Returns the constant `name` of `kind`. The generated constants call it with a
    /// member of `kind`.
    pub(crate) const fn new(kind: EnumKind, name: &'static str) -> Self {
        Self(EnumValue {
            kind,
            name,
            qualified: true,
        })
    }
}

impl IntoValue for Const {
    fn into_value(self) -> Value {
        spanless(ValueKind::Enum(self.0))
    }
}

/// A predicate, such as `P::gt(30)`. Combine predicates with [`Pred::and`],
/// [`Pred::or`] and [`Pred::negate`].
#[derive(Debug, Clone, PartialEq)]
pub struct Pred(Predicate);

impl Pred {
    /// Returns the predicate call `namespace.name(args)`.
    pub(crate) fn call(
        namespace: PredicateNamespace,
        name: &'static str,
        args: Vec<Value>,
    ) -> Self {
        Self::from_kind(PredicateKind::Call {
            name,
            namespace,
            qualified: true,
            args,
        })
    }

    /// Returns the predicate of `kind` with an empty span.
    fn from_kind(kind: PredicateKind) -> Self {
        Self(Predicate {
            kind,
            span: Span::default(),
        })
    }

    /// Returns `self.and(other)`: both predicates must hold.
    #[must_use]
    pub fn and(self, other: Pred) -> Pred {
        Self::from_kind(PredicateKind::And(Box::new(self.0), Box::new(other.0)))
    }

    /// Returns `self.or(other)`: one of the predicates must hold.
    #[must_use]
    pub fn or(self, other: Pred) -> Pred {
        Self::from_kind(PredicateKind::Or(Box::new(self.0), Box::new(other.0)))
    }

    /// Returns `self.negate()`: the predicate must not hold.
    #[must_use]
    pub fn negate(self) -> Pred {
        Self::from_kind(PredicateKind::Negate(Box::new(self.0)))
    }
}

impl IntoValue for Pred {
    fn into_value(self) -> Value {
        spanless(ValueKind::Predicate(self.0))
    }
}

/// A traversal strategy, as in `withStrategies(new ReadOnlyStrategy())`.
///
/// [`StrategyBuilder::new`] starts one, and [`StrategyBuilder::option`] adds its
/// configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct StrategyBuilder(Strategy);

impl StrategyBuilder {
    /// Returns the strategy `new class()` without options.
    #[must_use]
    pub fn new(class: impl Into<String>) -> Self {
        Self(Strategy {
            new_keyword: true,
            class: class.into(),
            config: Some(Vec::new()),
        })
    }

    /// Adds the option `key: value`.
    #[must_use]
    pub fn option(mut self, key: impl Into<String>, value: impl IntoValue) -> Self {
        let option = StrategyOption {
            key: key.into(),
            value: value.into_value(),
            span: Span::default(),
        };
        self.0.config.get_or_insert_with(Vec::new).push(option);
        self
    }
}

impl IntoValue for StrategyBuilder {
    fn into_value(self) -> Value {
        spanless(ValueKind::Strategy(self.0))
    }
}
