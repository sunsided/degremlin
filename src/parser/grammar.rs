//! The grammar rules of the parser.
//!
//! The CST grammar is a generic superset of `Gremlin.g4`:
//!
//! ```text
//! source_file := (query ';'?)*
//! query       := STRING ('.' segment)* | chain
//! chain       := segment ('.' segment)*
//! segment     := IDENT arg_list?
//! arg_list    := '(' (arg (',' arg)*)? ')'
//! arg         := IDENT ':' value | value
//! value       := atom ('..' atom)?
//! atom        := INTEGER | FLOAT | STRING | CHAR
//!              | '[' ':' ']' | '[' ']' | '[' value (',' value)* ']'
//!              | '[' value ':' value (',' value ':' value)* ']'
//!              | '{' (value (',' value)*)? '}'
//!              | '(' value ')'
//!              | 'new' chain | chain
//! ```
//!
//! Queries may follow each other without `;`, but a `;` must follow a query:
//! `;;` and a leading `;` are errors.

use crate::error::Expected;
use crate::parser::Parser;
use crate::syntax::SyntaxKind::{
    ARG_LIST, CALL, CHAIN, CHAR, COLON, COMMA, DOT, DOT_DOT, ERROR, FLOAT, IDENT, INTEGER, L_BRACE,
    L_BRACKET, L_PAREN, LIST, LITERAL, MAP, MAP_ENTRY, NAME, NAMED_ARG, NEW_EXPR, PAREN, QUERY,
    R_BRACE, R_BRACKET, R_PAREN, RANGE, SEMICOLON, SET, SOURCE_FILE, STRING,
};

/// What a value can start with, for diagnostics.
const VALUE: Expected = Expected::Category("a value");

/// Parses the whole input.
pub(crate) fn source_file(p: &mut Parser<'_>) {
    p.start_root(SOURCE_FILE);
    let mut after_query = false;
    while !p.at_end() {
        if p.at(SEMICOLON) {
            if after_query {
                p.bump();
            } else {
                p.error_expected(&[Expected::Category("a query")]);
                p.bump_error();
            }

            after_query = false;
        } else {
            query(p);
            after_query = true;
        }
    }

    p.finish_trivia();
    p.finish_node();
}

/// Parses one query: a chain, or the empty query `""` with optional calls.
fn query(p: &mut Parser<'_>) {
    p.start_node(QUERY);
    if p.at(STRING) {
        literal(p);
        while p.eat(DOT) {
            segment(p);
        }
    } else if p.at(IDENT) {
        chain(p);
    } else {
        p.error_expected(&[Expected::Category("a query")]);
        skip_to_query_end(p);
    }

    p.finish_node();
}

/// Puts the tokens up to the next `;` in an `ERROR` node.
fn skip_to_query_end(p: &mut Parser<'_>) {
    p.start_node(ERROR);
    while !p.at_end() && !p.at(SEMICOLON) {
        p.bump();
    }

    p.finish_node();
}

/// Parses names and calls joined by dots.
fn chain(p: &mut Parser<'_>) {
    p.start_node(CHAIN);
    segment(p);
    while p.eat(DOT) {
        segment(p);
    }

    p.finish_node();
}

/// Parses a name, or a call when an argument list follows.
fn segment(p: &mut Parser<'_>) {
    if !p.at(IDENT) {
        p.error_expected(&[Expected::Category("a method name")]);
        return;
    }

    let kind = if p.nth(1) == Some(L_PAREN) {
        CALL
    } else {
        NAME
    };
    p.start_node(kind);
    p.bump();
    if kind == CALL {
        arg_list(p);
    }

    p.finish_node();
}

/// Parses a parenthesized argument list.
fn arg_list(p: &mut Parser<'_>) {
    p.start_node(ARG_LIST);
    p.bump();
    if !p.at(R_PAREN) {
        comma_separated(p, R_PAREN, arg);
    }

    p.expect(R_PAREN, ")");
    p.finish_node();
}

/// Parses items with `item` up to `close`, separated by commas. Skips a
/// token that starts no item, so that the loop always makes progress.
fn comma_separated(
    p: &mut Parser<'_>,
    close: crate::syntax::SyntaxKind,
    item: fn(&mut Parser<'_>) -> bool,
) {
    loop {
        if !item(p) {
            if p.at_end() || p.at(close) || p.at(SEMICOLON) {
                return;
            }

            if !p.at(COMMA) {
                p.bump_error();
            }
        }

        if !p.eat(COMMA) {
            return;
        }
    }
}

/// Parses one argument: a named argument `key: value` or a value.
fn arg(p: &mut Parser<'_>) -> bool {
    if p.at(IDENT) && p.nth(1) == Some(COLON) {
        p.start_node(NAMED_ARG);
        p.bump();
        p.bump();
        value(p);
        p.finish_node();
        return true;
    }

    value(p)
}

/// Parses a value, which may be a range. Returns false if no value starts
/// here; the caller then decides how to recover.
fn value(p: &mut Parser<'_>) -> bool {
    if !p.enter() {
        return false;
    }

    let checkpoint = p.checkpoint();
    let found = atom(p);
    if found && p.at(DOT_DOT) {
        p.start_node_at(checkpoint, RANGE);
        p.bump();
        if !atom(p) {
            p.error_expected(&[VALUE]);
        }

        p.finish_node();
    }

    p.leave();
    found
}

/// Parses a value that is not a range.
fn atom(p: &mut Parser<'_>) -> bool {
    match p.current() {
        Some(INTEGER | FLOAT | STRING | CHAR) => literal(p),
        Some(L_BRACKET) => list_or_map(p),
        Some(L_BRACE) => set(p),
        Some(L_PAREN) => paren(p),
        Some(IDENT) if p.at_word("new") && p.nth(1) == Some(IDENT) => new_expr(p),
        Some(IDENT) => chain(p),
        _ => {
            p.error_expected(&[VALUE]);
            return false;
        }
    }

    true
}

/// Parses a number, string or character literal.
fn literal(p: &mut Parser<'_>) {
    p.start_node(LITERAL);
    p.bump();
    p.finish_node();
}

/// Parses `[…]`: a list, a map, or the empty map `[:]`.
fn list_or_map(p: &mut Parser<'_>) {
    let checkpoint = p.checkpoint();
    p.bump();
    let kind = if p.at(COLON) && p.nth(1) == Some(R_BRACKET) {
        p.bump();
        MAP
    } else if p.at(R_BRACKET) {
        LIST
    } else {
        list_or_map_items(p)
    };
    p.expect(R_BRACKET, "]");
    p.start_node_at(checkpoint, kind);
    p.finish_node();
}

/// Parses the items of a non-empty list or map. The first item decides:
/// a `:` after it makes the literal a map.
fn list_or_map_items(p: &mut Parser<'_>) -> crate::syntax::SyntaxKind {
    let first = p.checkpoint();
    value(p);
    if !p.at(COLON) {
        if p.eat(COMMA) {
            comma_separated(p, R_BRACKET, value);
        }

        return LIST;
    }

    p.start_node_at(first, MAP_ENTRY);
    p.bump();
    value(p);
    p.finish_node();
    if p.eat(COMMA) {
        comma_separated(p, R_BRACKET, map_entry);
    }

    MAP
}

/// Parses one `key: value` entry of a map.
fn map_entry(p: &mut Parser<'_>) -> bool {
    p.start_node(MAP_ENTRY);
    let found = value(p);
    if found {
        p.expect(COLON, ":");
        value(p);
    }

    p.finish_node();
    found
}

/// Parses a set literal `{…}`.
fn set(p: &mut Parser<'_>) {
    p.start_node(SET);
    p.bump();
    if !p.at(R_BRACE) {
        comma_separated(p, R_BRACE, value);
    }

    p.expect(R_BRACE, "}");
    p.finish_node();
}

/// Parses a value in parentheses.
fn paren(p: &mut Parser<'_>) {
    p.start_node(PAREN);
    p.bump();
    value(p);
    p.expect(R_PAREN, ")");
    p.finish_node();
}

/// Parses `new` and the strategy chain after it.
fn new_expr(p: &mut Parser<'_>) {
    p.start_node(NEW_EXPR);
    p.bump();
    chain(p);
    p.finish_node();
}
