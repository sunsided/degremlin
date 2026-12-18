//! Prints the AST as canonical gremlin-lang text.
//!
//! The printer writes one query per line, strings in double quotes, and no
//! whitespace inside calls except after commas. Parsing the printed text
//! gives back an equal AST, apart from spans.
//!
//! # Example
//!
//! ```
//! use degremlin::ast::ToGremlin;
//!
//! let query = degremlin::parse("g.V( ).has( 'name' , 'marko' )").unwrap();
//! assert_eq!(query.to_gremlin(), r#"g.V().has("name", "marko")"#);
//! ```

use crate::ast::enums::EnumValue;
use crate::ast::predicate::{Predicate, PredicateKind};
use crate::ast::query::{
    Query, RootTraversal, Statement, StatementKind, Step, Traversal, TraversalSource,
};
use crate::ast::value::{MapEntry, MapKey, Strategy, StringLiteral, Value, ValueKind};

/// Prints an AST node as gremlin-lang text.
pub trait ToGremlin {
    /// Appends the text of `self` to `out`.
    fn write_gremlin(&self, out: &mut String);

    /// Returns the text of `self`.
    #[must_use]
    fn to_gremlin(&self) -> String {
        let mut out = String::new();
        self.write_gremlin(&mut out);
        out
    }
}

impl ToGremlin for Query {
    fn write_gremlin(&self, out: &mut String) {
        for (i, statement) in self.statements.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }

            statement.write_gremlin(out);
        }
    }
}

impl ToGremlin for Statement {
    fn write_gremlin(&self, out: &mut String) {
        match &self.kind {
            StatementKind::Empty => out.push_str("\"\""),
            StatementKind::Source(source) => source.write_gremlin(out),
            StatementKind::Transaction { source, action } => {
                source.write_gremlin(out);
                out.push_str(".tx().");
                out.push_str(action.as_str());
                out.push_str("()");
            }
            StatementKind::Traversal(traversal) => traversal.write_gremlin(out),
        }

        for _ in 0..self.to_string_calls {
            out.push_str(".toString()");
        }
    }
}

impl ToGremlin for TraversalSource {
    fn write_gremlin(&self, out: &mut String) {
        out.push('g');
        for method in &self.methods {
            out.push('.');
            method.write_gremlin(out);
        }
    }
}

impl ToGremlin for RootTraversal {
    fn write_gremlin(&self, out: &mut String) {
        self.source.write_gremlin(out);
        let steps = std::iter::once(&self.start)
            .chain(&self.steps)
            .chain(&self.terminal);
        for step in steps {
            out.push('.');
            step.write_gremlin(out);
        }
    }
}

impl ToGremlin for Traversal {
    fn write_gremlin(&self, out: &mut String) {
        if self.anonymous_root {
            out.push_str("__.");
        }

        for (i, step) in self.steps.iter().enumerate() {
            if i > 0 {
                out.push('.');
            }

            step.write_gremlin(out);
        }
    }
}

impl ToGremlin for Step {
    fn write_gremlin(&self, out: &mut String) {
        out.push_str(self.name);
        write_args(out, &self.args);
    }
}

impl ToGremlin for Predicate {
    fn write_gremlin(&self, out: &mut String) {
        match &self.kind {
            PredicateKind::Call {
                name,
                namespace,
                qualified,
                args,
            } => {
                if *qualified {
                    out.push_str(namespace.as_str());
                    out.push('.');
                }

                out.push_str(name);
                write_args(out, args);
            }
            PredicateKind::And(left, right) => write_combined(out, left, "and", right),
            PredicateKind::Or(left, right) => write_combined(out, left, "or", right),
            PredicateKind::Negate(inner) => {
                inner.write_gremlin(out);
                out.push_str(".negate()");
            }
        }
    }
}

/// Writes `left.method(right)`.
fn write_combined(out: &mut String, left: &Predicate, method: &str, right: &Predicate) {
    left.write_gremlin(out);
    out.push('.');
    out.push_str(method);
    out.push('(');
    right.write_gremlin(out);
    out.push(')');
}

impl ToGremlin for Value {
    fn write_gremlin(&self, out: &mut String) {
        match &self.kind {
            ValueKind::Null => out.push_str("null"),
            ValueKind::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            ValueKind::Number(n) => out.push_str(&n.text),
            ValueKind::String(s) => write_string(out, s),
            ValueKind::Char(c) => {
                write_quoted(out, &c.to_string());
                out.push('c');
            }
            ValueKind::Date(_)
            | ValueKind::Uuid(_)
            | ValueKind::Duration { .. }
            | ValueKind::Binary(_)
            | ValueKind::Geometry { .. }
            | ValueKind::Pdt { .. } => write_literal_call(out, &self.kind),
            ValueKind::List(items) => write_list(out, "[", items, "]"),
            ValueKind::Set(items) => write_list(out, "{", items, "}"),
            ValueKind::Map(entries) => write_map(out, entries),
            ValueKind::Range { start, end } => {
                start.write_gremlin(out);
                out.push_str("..");
                end.write_gremlin(out);
            }
            ValueKind::Enum(e) => write_enum(out, e),
            ValueKind::CardinalityValue { cardinality, value } => {
                write_enum(out, cardinality);
                out.push('(');
                value.write_gremlin(out);
                out.push(')');
            }
            ValueKind::Predicate(p) => p.write_gremlin(out),
            ValueKind::Traversal(t) => t.write_gremlin(out),
            ValueKind::TerminatedTraversal(t) => t.write_gremlin(out),
            ValueKind::Variable(name) | ValueKind::Class(name) => out.push_str(name),
            ValueKind::Strategy(s) => write_strategy(out, s),
        }
    }
}

/// Writes a call of a literal function such as `datetime("…")`.
fn write_literal_call(out: &mut String, kind: &ValueKind) {
    match kind {
        ValueKind::Date(s) => write_optional_string_call(out, "datetime", s.as_ref()),
        ValueKind::Uuid(s) => write_optional_string_call(out, "UUID", s.as_ref()),
        ValueKind::Binary(s) => write_optional_string_call(out, "Binary", Some(s)),
        ValueKind::Duration {
            seconds,
            nanos,
            negative,
        } => {
            out.push_str("Duration(");
            out.push_str(&seconds.text);
            out.push_str(", ");
            out.push_str(&nanos.text);
            if let Some(b) = negative {
                out.push_str(if *b { ", true" } else { ", false" });
            }

            out.push(')');
        }
        ValueKind::Geometry {
            function,
            wkt,
            model,
        } => {
            out.push_str(function);
            out.push('(');
            write_string(out, wkt);
            if let Some(model) = model {
                out.push_str(", ");
                model.write_gremlin(out);
            }

            out.push(')');
        }
        ValueKind::Pdt { type_name, value } => {
            out.push_str("PDT(");
            write_string(out, type_name);
            out.push_str(", ");
            value.write_gremlin(out);
            out.push(')');
        }
        _ => {}
    }
}

/// Writes `name()` or `name("…")`.
fn write_optional_string_call(out: &mut String, name: &str, arg: Option<&StringLiteral>) {
    out.push_str(name);
    out.push('(');
    if let Some(s) = arg {
        write_string(out, s);
    }

    out.push(')');
}

/// Writes an enum constant.
fn write_enum(out: &mut String, constant: &EnumValue) {
    out.push_str(&constant.to_string());
}

/// Writes a parenthesized, comma-separated argument list.
fn write_args(out: &mut String, args: &[Value]) {
    write_list(out, "(", args, ")");
}

/// Writes `open`, the values separated by `, `, and `close`.
fn write_list(out: &mut String, open: &str, items: &[Value], close: &str) {
    out.push_str(open);
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }

        item.write_gremlin(out);
    }

    out.push_str(close);
}

/// Writes a map literal.
fn write_map(out: &mut String, entries: &[MapEntry]) {
    if entries.is_empty() {
        out.push_str("[:]");
        return;
    }

    out.push('[');
    for (i, entry) in entries.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }

        match &entry.key {
            MapKey::Name(name) => out.push_str(name),
            MapKey::Value {
                value,
                parenthesized,
            } => {
                if *parenthesized {
                    out.push('(');
                }

                value.write_gremlin(out);
                if *parenthesized {
                    out.push(')');
                }
            }
        }

        out.push_str(": ");
        entry.value.write_gremlin(out);
    }

    out.push(']');
}

/// Writes a traversal strategy.
fn write_strategy(out: &mut String, strategy: &Strategy) {
    if strategy.new_keyword {
        out.push_str("new ");
    }

    out.push_str(&strategy.class);
    let Some(config) = &strategy.config else {
        return;
    };

    out.push('(');
    for (i, option) in config.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }

        out.push_str(&option.key);
        out.push_str(": ");
        option.value.write_gremlin(out);
    }

    out.push(')');
}

/// Writes a string literal in double quotes, with its suffix.
fn write_string(out: &mut String, s: &StringLiteral) {
    write_quoted(out, &s.value);
    if s.suffix {
        out.push('s');
    }
}

/// Writes `text` in double quotes, escaping what a string needs escaped.
fn write_quoted(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{C}' => out.push_str("\\f"),
            c if c.is_control() => {
                let mut units = [0_u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str("\\u");
                    push_hex4(out, *unit);
                }
            }
            c => out.push(c),
        }
    }

    out.push('"');
}

/// Appends `unit` as exactly 4 lowercase hex digits.
fn push_hex4(out: &mut String, unit: u16) {
    for shift in [12_u32, 8, 4, 0] {
        let nibble = unit.checked_shr(shift).unwrap_or(0) & 0xF;
        let digit = char::from_digit(u32::from(nibble), 16).unwrap_or('0');
        out.push(digit);
    }
}
