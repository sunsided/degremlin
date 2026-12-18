//! Decoding of literal tokens: numbers, strings and characters.

use crate::ast::value::{Number, NumberKind, StringLiteral};
use crate::syntax::{SyntaxKind, SyntaxToken};

/// Decodes a number token (`INTEGER` or `FLOAT`).
#[must_use]
pub(super) fn number(token: &SyntaxToken) -> Option<Number> {
    let text = token.text();
    let kind = match token.kind() {
        SyntaxKind::INTEGER => NumberKind::Integer,
        SyntaxKind::FLOAT if text.trim_start_matches(['+', '-']) == "Infinity" => {
            NumberKind::Infinity
        }
        SyntaxKind::FLOAT => NumberKind::Float,
        _ => return None,
    };

    Some(Number {
        text: text.to_string(),
        kind,
    })
}

/// Decodes a `STRING` token.
#[must_use]
pub(super) fn string(token: &SyntaxToken) -> Option<StringLiteral> {
    if token.kind() != SyntaxKind::STRING {
        return None;
    }

    let text = token.text();
    let (body, suffix) = match text.strip_suffix('s') {
        Some(body) => (body, true),
        None => (text, false),
    };

    Some(StringLiteral {
        value: unescape(quoted_body(body)),
        suffix,
    })
}

/// Decodes a `CHAR` token such as `'x'c`.
#[must_use]
pub(super) fn character(token: &SyntaxToken) -> Option<char> {
    if token.kind() != SyntaxKind::CHAR {
        return None;
    }

    let body = token.text().strip_suffix('c')?;
    unescape(quoted_body(body)).chars().next()
}

/// Returns the text between the quotes of a quoted literal. The lexer makes
/// sure that both quotes are there, except in an unterminated string, which
/// also is a syntax error.
fn quoted_body(text: &str) -> &str {
    let inner = text.get(1..).unwrap_or_default();
    let quote = text.chars().next().unwrap_or('"');

    inner.strip_suffix(quote).unwrap_or(inner)
}

/// Resolves the escape sequences of a string body.
///
/// An invalid escape keeps its text; the lexer reports it as an error.
#[must_use]
pub(crate) fn unescape(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }

        match chars.next() {
            Some('b') => out.push('\u{8}'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('f') => out.push('\u{C}'),
            Some('r') => {
                // `\` before `\r\n` joins lines; `\r` alone is a carriage return.
                if chars.peek() == Some(&'\n') {
                    chars.next();
                } else {
                    out.push('\r');
                }
            }
            Some('\n') => {}
            Some(d @ '0'..='7') => out.push(octal_escape(d, &mut chars)),
            Some('u') => out.push(unicode_escape(&mut chars)),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }

    out
}

/// Decodes the rest of an octal escape whose first digit is `first`.
fn octal_escape(first: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> char {
    let max_digits = if first <= '3' { 3 } else { 2 };
    let mut value = first.to_digit(8).unwrap_or(0);
    for _ in 1..max_digits {
        match chars.peek().and_then(|c| c.to_digit(8)) {
            Some(d) => {
                // At most 3 octal digits: the value stays below 512.
                value = value.saturating_mul(8).saturating_add(d);
                chars.next();
            }
            None => break,
        }
    }

    char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Decodes the rest of a `\uXXXX` escape after the first `u`. Extra `u`s
/// are allowed, as in Java.
fn unicode_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> char {
    while chars.peek() == Some(&'u') {
        chars.next();
    }

    let mut value = 0_u32;
    for _ in 0..4 {
        match chars.peek().and_then(|c| c.to_digit(16)) {
            Some(d) => {
                // At most 4 hex digits: the value stays below 0x10000.
                value = value.saturating_mul(16).saturating_add(d);
                chars.next();
            }
            None => break,
        }
    }

    char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes() {
        assert_eq!(unescape(r#"a\"b"#), "a\"b");
        assert_eq!(unescape(r"\t\n\\"), "\t\n\\");
        assert_eq!(unescape(r"\101\7"), "A\u{7}");
        assert_eq!(unescape(r"\u0041\uu0042"), "AB");
        assert_eq!(unescape("a\\\nb"), "ab");
    }
}
