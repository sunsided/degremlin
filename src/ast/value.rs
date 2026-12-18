//! Argument values: literals, enum constants, predicates and traversals.

use crate::ast::enums::EnumValue;
use crate::ast::predicate::Predicate;
use crate::ast::query::{RootTraversal, Traversal};
use crate::error::Span;

/// A typed argument value.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Value {
    /// What the value is.
    pub kind: ValueKind,
    /// The span of the value.
    pub span: Span,
}

/// What a [`Value`] is.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum ValueKind {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number literal.
    Number(Number),
    /// A string literal.
    String(StringLiteral),
    /// A character literal such as `'x'c`.
    Char(char),
    /// `datetime(…)`: a date, or the current time without an argument.
    Date(Option<StringLiteral>),
    /// `UUID(…)`: a UUID, or a random one without an argument.
    Uuid(Option<StringLiteral>),
    /// `Duration(seconds, nanos[, negative])`.
    Duration {
        /// The seconds.
        seconds: Number,
        /// The nanoseconds.
        nanos: Number,
        /// The optional sign flag.
        negative: Option<bool>,
    },
    /// `Binary("…")`: Base64 encoded bytes.
    Binary(StringLiteral),
    /// `Geometry("WKT"[, model])`.
    Geometry {
        /// The function name as written: `Geometry` or `geometry`.
        function: &'static str,
        /// The well-known text.
        wkt: StringLiteral,
        /// The model or the spatial reference ID, if given.
        model: Option<Box<Value>>,
    },
    /// `PDT("type", value)`: a provider-defined type.
    Pdt {
        /// The type name.
        type_name: StringLiteral,
        /// The value: a map or a string.
        value: Box<Value>,
    },
    /// A list literal `[a, b]`.
    List(Vec<Value>),
    /// A set literal `{a, b}`.
    Set(Vec<Value>),
    /// A map literal `[k: v]`; `[:]` has no entries.
    Map(Vec<MapEntry>),
    /// A range literal `start..end` of integers or strings.
    Range {
        /// The start.
        start: Box<Value>,
        /// The end.
        end: Box<Value>,
    },
    /// An enum constant such as `T.id`.
    Enum(EnumValue),
    /// A cardinality with a value: `single(x)` or `Cardinality.list(x)`.
    CardinalityValue {
        /// The cardinality.
        cardinality: EnumValue,
        /// The value.
        value: Box<Value>,
    },
    /// A predicate such as `gt(3)`.
    Predicate(Predicate),
    /// An anonymous traversal.
    Traversal(Traversal),
    /// A complete traversal that ends with a terminal method, as a value:
    /// `g.V().count().next()`.
    TerminatedTraversal(Box<RootTraversal>),
    /// A variable (a query parameter), such as `xx1`.
    Variable(String),
    /// A traversal strategy.
    Strategy(Strategy),
    /// A strategy class name, as in `withoutStrategies(ReadOnlyStrategy)`.
    Class(String),
}

/// A number literal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Number {
    /// The literal as written, with sign and suffix: `-12L`, `1.5e3d`, `NaN`.
    pub text: String,
    /// What kind of number it is.
    pub kind: NumberKind,
}

/// The kind of a [`Number`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum NumberKind {
    /// An integer: decimal, hex or octal, with an optional suffix.
    Integer,
    /// A floating-point number, with an optional suffix.
    Float,
    /// `NaN`.
    NaN,
    /// `Infinity`, `+Infinity` or `-Infinity`.
    Infinity,
}

impl Number {
    /// Returns the integer value, if the number is an integer that fits in
    /// an `i128`.
    #[must_use]
    pub fn as_integer(&self) -> Option<i128> {
        if self.kind != NumberKind::Integer {
            return None;
        }

        let text: String = self.text.chars().filter(|&c| c != '_').collect();
        let (negative, text) = match text.strip_prefix('-') {
            Some(rest) => (true, rest.to_string()),
            None => (false, text.trim_start_matches('+').to_string()),
        };
        let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            // The lexer reads `b` and `B` as hex digits, so they are never a
            // suffix here.
            i128::from_str_radix(hex.trim_end_matches(|c: char| "sSnNiIlL".contains(c)), 16).ok()?
        } else {
            let digits = text.trim_end_matches(|c: char| "bBsSnNiIlL".contains(c));
            match digits.strip_prefix('0') {
                Some(octal) if !octal.is_empty() => i128::from_str_radix(octal, 8).ok()?,
                _ => digits.parse::<i128>().ok()?,
            }
        };

        // The digits parse as a non-negative value, so only `i128::MIN` cannot be negated back.
        if negative {
            value.checked_neg()
        } else {
            Some(value)
        }
    }
}

/// A string literal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StringLiteral {
    /// The string value, with escapes resolved.
    pub value: String,
    /// True if the literal has the `s` suffix, as in `'x's`.
    pub suffix: bool,
}

/// One entry of a map literal.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct MapEntry {
    /// The key.
    pub key: MapKey,
    /// The value.
    pub value: Value,
    /// The span of the entry.
    pub span: Span,
}

/// The key of a map entry.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum MapKey {
    /// A naked word, which means the string with that text: `[name: 1]`.
    Name(String),
    /// A value key: a string, a number, a collection, a geometry, or a `T`
    /// or `Direction` constant.
    Value {
        /// The key value.
        value: Value,
        /// True if the key is in parentheses, as in `[(T.id): 1]`. A bare
        /// `T` or `Direction` constant needs them: `[(id): 1]`.
        parenthesized: bool,
    },
}

/// A traversal strategy, as in `withStrategies(new ReadOnlyStrategy())`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Strategy {
    /// True if the strategy is written with `new`.
    pub new_keyword: bool,
    /// The strategy class name.
    pub class: String,
    /// The configuration in parentheses. `None` if the strategy has no
    /// parentheses.
    pub config: Option<Vec<StrategyOption>>,
}

/// One `key: value` option of a strategy.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct StrategyOption {
    /// The option key.
    pub key: String,
    /// The option value.
    pub value: Value,
    /// The span of the option.
    pub span: Span,
}

impl Value {
    /// Returns the string value, if the value is a string literal.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            ValueKind::String(s) => Some(&s.value),
            _ => None,
        }
    }

    /// Returns the traversal, if the value is an anonymous traversal.
    #[must_use]
    pub fn as_traversal(&self) -> Option<&Traversal> {
        match &self.kind {
            ValueKind::Traversal(t) => Some(t),
            _ => None,
        }
    }

    /// Returns the enum constant, if the value is one.
    #[must_use]
    pub fn as_enum(&self) -> Option<&EnumValue> {
        match &self.kind {
            ValueKind::Enum(e) => Some(e),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the integer value of an integer literal written as `text`.
    fn int(text: &str) -> Option<i128> {
        Number {
            text: text.to_string(),
            kind: NumberKind::Integer,
        }
        .as_integer()
    }

    #[test]
    fn integer_values() {
        assert_eq!(int("12"), Some(12));
        assert_eq!(int("-12L"), Some(-12));
        assert_eq!(int("0x1F"), Some(31));
        assert_eq!(int("0x1b"), Some(27));
        assert_eq!(int("017"), Some(15));
        assert_eq!(int("1_000n"), Some(1000));
        assert_eq!(int("0"), Some(0));
    }
}
