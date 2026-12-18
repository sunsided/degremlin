//! The Gremlin lexer.
//!
//! The lexer splits the input into [`Token`]s. Every byte of the input is in
//! exactly one token, so the CST built from the tokens is lossless. Words are
//! always [`SyntaxKind::IDENT`]: the lexer does not know keywords, because a
//! Gremlin keyword can also be a map key, and its meaning depends on its
//! position.
//!
//! The literal rules follow the lexer rules of `Gremlin.g4`:
//!
//! - integers: decimal, hex (`0x1F`) and octal (`017`) numerals with `_`
//!   separators, an optional sign and a suffix from `bBsSnNiIlL`;
//! - floats: `1.5`, `.5`, `1e3`, `1.5e-3`, an optional sign, a suffix from
//!   `fFdDmM`, and also an integer numeral with a float suffix (`1d`);
//!   `+Infinity` and `-Infinity` are floats too;
//! - strings: single or double quotes, escapes `\b \t \n \f \r \" \' \\`,
//!   octal escapes, `\uXXXX`, line joins (`\` before a line break), and an
//!   optional `s` suffix;
//! - characters: one character in quotes followed by `c`;
//! - comments: `//` up to the end of the line.
//!
//! A sign belongs to the number: `-1` is one token. `1..5` is the integer
//! `1`, a `..` and the integer `5`, because a float needs a digit after its
//! `.`.

use crate::error::ErrorKind;
use crate::syntax::SyntaxKind;

/// One token: its kind, its length in bytes and an optional lexical error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    /// The kind of the token.
    pub kind: SyntaxKind,
    /// The length of the token in bytes. Never zero.
    pub len: usize,
    /// The lexical error of the token, if the token is malformed.
    pub error: Option<ErrorKind>,
}

/// Splits `input` into tokens. The token lengths add up to `input.len()`.
pub(crate) fn tokenize(input: &str) -> Vec<Token> {
    let mut lexer = Lexer { input, pos: 0 };
    let mut tokens = Vec::new();
    while lexer.pos < input.len() {
        tokens.push(lexer.next_token());
    }

    tokens
}

/// The lexer state: the input and the byte offset of the next token.
struct Lexer<'a> {
    /// The complete input.
    input: &'a str,
    /// The byte offset of the next unread character.
    pos: usize,
}

impl<'a> Lexer<'a> {
    /// Reads the next token. The caller makes sure that input is left.
    fn next_token(&mut self) -> Token {
        let start = self.pos;
        let (kind, error) = self.scan();
        if self.pos == start {
            // Every branch of `scan` consumes input; this keeps the loop finite
            // even if one does not.
            self.bump_char();
        }

        Token {
            kind,
            len: self.pos.saturating_sub(start),
            error,
        }
    }

    /// Reads the next token and returns its kind and lexical error.
    fn scan(&mut self) -> (SyntaxKind, Option<ErrorKind>) {
        let Some(c) = self.peek() else {
            return (SyntaxKind::ERROR, None);
        };

        if is_whitespace(c) {
            self.eat_while(is_whitespace);
            return (SyntaxKind::WHITESPACE, None);
        }

        if self.rest().starts_with("//") {
            self.eat_while(|c| c != '\n' && c != '\r');
            return (SyntaxKind::COMMENT, None);
        }

        if let Some(kind) = self.punctuation() {
            return (kind, None);
        }

        if c == '"' || c == '\'' {
            return self.string(c);
        }

        if self.at_number() {
            return self.number();
        }

        if is_ident_start(c) {
            self.eat_while(is_ident_continue);
            return (SyntaxKind::IDENT, None);
        }

        self.bump_char();
        (
            SyntaxKind::ERROR,
            Some(ErrorKind::UnknownCharacter { ch: c }),
        )
    }

    /// Reads a punctuation token, if one starts here.
    fn punctuation(&mut self) -> Option<SyntaxKind> {
        let rest = self.rest();
        let kind = match rest.as_bytes().first()? {
            b'(' => SyntaxKind::L_PAREN,
            b')' => SyntaxKind::R_PAREN,
            b'{' => SyntaxKind::L_BRACE,
            b'}' => SyntaxKind::R_BRACE,
            b'[' => SyntaxKind::L_BRACKET,
            b']' => SyntaxKind::R_BRACKET,
            b';' => SyntaxKind::SEMICOLON,
            b',' => SyntaxKind::COMMA,
            b':' => SyntaxKind::COLON,
            b'.' if rest.starts_with("..") => {
                self.advance(2);
                return Some(SyntaxKind::DOT_DOT);
            }
            b'.' if !rest[1..].starts_with(|c: char| c.is_ascii_digit()) => SyntaxKind::DOT,
            _ => return None,
        };
        self.advance(1);

        Some(kind)
    }

    /// Returns true if a number starts here: a digit, `.` and a digit, or a
    /// sign followed by one of these or by `Infinity`.
    fn at_number(&self) -> bool {
        let rest = self.rest();
        let unsigned = rest.strip_prefix(['+', '-']).unwrap_or(rest);
        let starts_numeral = unsigned.starts_with(|c: char| c.is_ascii_digit())
            || (unsigned.starts_with('.')
                && unsigned[1..].starts_with(|c: char| c.is_ascii_digit()));

        starts_numeral || (unsigned.len() < rest.len() && is_word(unsigned, "Infinity"))
    }

    /// Reads a number literal and validates it against the grammar.
    fn number(&mut self) -> (SyntaxKind, Option<ErrorKind>) {
        let start = self.pos;
        if self.peek().is_some_and(|c| c == '+' || c == '-') {
            self.advance(1);
        }

        if is_word(self.rest(), "Infinity") {
            self.advance("Infinity".len());
            return (SyntaxKind::FLOAT, None);
        }

        let (kind, valid) = if self.rest().starts_with("0x") || self.rest().starts_with("0X") {
            self.hex_number()
        } else {
            self.decimal_number()
        };
        let error = (!valid).then(|| ErrorKind::InvalidNumber {
            text: self.input[start..self.pos].to_string(),
        });

        (kind, error)
    }

    /// Reads a hex integer after its sign. Returns its kind and validity.
    fn hex_number(&mut self) -> (SyntaxKind, bool) {
        self.advance(2);
        let digits = self.eat_while(|c| c.is_ascii_hexdigit() || c == '_');
        self.eat_one_of("bBsSnNiIlL");

        (
            SyntaxKind::INTEGER,
            is_digit_group(digits, char::is_ascii_hexdigit),
        )
    }

    /// Reads a decimal or octal integer, or a float, after its sign. Returns
    /// its kind and validity.
    fn decimal_number(&mut self) -> (SyntaxKind, bool) {
        let int_part = self.eat_while(|c| c.is_ascii_digit() || c == '_');
        let mut valid = true;
        let mut is_float = false;
        if self.rest().starts_with('.')
            && self.rest()[1..].starts_with(|c: char| c.is_ascii_digit())
        {
            self.advance(1);
            let fraction = self.eat_while(|c| c.is_ascii_digit() || c == '_');
            valid &= is_digit_group(fraction, char::is_ascii_digit);
            is_float = true;
        }

        if self.at_exponent() {
            self.advance(1);
            self.eat_one_of("+-");
            let exponent = self.eat_while(|c| c.is_ascii_digit() || c == '_');
            valid &= is_digit_group(exponent, char::is_ascii_digit);
            is_float = true;
        }

        if self.eat_one_of("fFdDmM") {
            is_float = true;
        } else if !is_float {
            self.eat_one_of("bBsSnNiIlL");
        }

        if is_float {
            valid &= int_part.is_empty() || is_digit_group(int_part, char::is_ascii_digit);
            (SyntaxKind::FLOAT, valid)
        } else {
            (SyntaxKind::INTEGER, is_integer_numeral(int_part))
        }
    }

    /// Returns true at an exponent: `e` or `E`, an optional sign, a digit.
    fn at_exponent(&self) -> bool {
        let rest = self.rest();
        let Some(after) = rest.strip_prefix(['e', 'E']) else {
            return false;
        };
        let after = after.strip_prefix(['+', '-']).unwrap_or(after);

        after.starts_with(|c: char| c.is_ascii_digit())
    }

    /// Reads a string or character literal that starts with `quote`.
    fn string(&mut self, quote: char) -> (SyntaxKind, Option<ErrorKind>) {
        self.advance(1);
        let mut units = 0_usize;
        let mut error = None;
        loop {
            let Some(c) = self.peek() else {
                return (SyntaxKind::STRING, Some(ErrorKind::UnterminatedString));
            };

            self.bump_char();
            if c == quote {
                break;
            }

            if c == '\\'
                && let Some(bad) = self.escape()
            {
                error.get_or_insert(bad);
            }

            units = units.saturating_add(1);
        }

        let kind = if units == 1 && self.eat_one_of("c") {
            SyntaxKind::CHAR
        } else {
            self.eat_one_of("s");
            SyntaxKind::STRING
        };

        (kind, error)
    }

    /// Reads an escape sequence after its `\`. Returns the error of an
    /// invalid escape.
    fn escape(&mut self) -> Option<ErrorKind> {
        let start = self.pos.saturating_sub(1);
        let c = self.peek()?;
        match c {
            'b' | 't' | 'n' | 'f' | 'r' | '"' | '\'' | '\\' | '\n' => self.bump_char(),
            '\r' => {
                self.bump_char();
                if !self.eat_one_of("\n") {
                    return Some(self.invalid_escape(start));
                }
            }
            '0'..='7' => self.octal_escape(),
            'u' => {
                self.eat_while(|c| c == 'u');
                let digits = self
                    .rest()
                    .chars()
                    .take(4)
                    .take_while(char::is_ascii_hexdigit)
                    .count();
                self.advance(digits);
                if digits < 4 {
                    return Some(self.invalid_escape(start));
                }
            }
            _ => {
                self.bump_char();
                return Some(self.invalid_escape(start));
            }
        }

        None
    }

    /// Reads the digits of an octal escape: up to three digits, and three
    /// only when the first is `0` to `3`.
    fn octal_escape(&mut self) {
        let max = if self.peek().is_some_and(|c| ('0'..='3').contains(&c)) {
            3
        } else {
            2
        };
        let digits = self
            .rest()
            .chars()
            .take(max)
            .take_while(|c| ('0'..='7').contains(c))
            .count();
        self.advance(digits);
    }

    /// Returns the error for the escape that starts at byte `start`.
    fn invalid_escape(&self, start: usize) -> ErrorKind {
        ErrorKind::InvalidEscape {
            escape: self.input[start..self.pos].to_string(),
        }
    }

    /// Moves the read position `len` bytes forward.
    ///
    /// The callers pass lengths of characters or of ASCII runs that they have
    /// just read, so the new position is a character boundary. The position
    /// never passes the end of the input, so [`Lexer::rest`] cannot panic.
    fn advance(&mut self, len: usize) {
        self.pos = self.pos.saturating_add(len).min(self.input.len());
    }

    /// Returns the unread input.
    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    /// Returns the next character without consuming it.
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Consumes one character, if any.
    fn bump_char(&mut self) {
        if let Some(c) = self.peek() {
            self.advance(c.len_utf8());
        }
    }

    /// Consumes the next character if it is one of `chars`.
    fn eat_one_of(&mut self, chars: &str) -> bool {
        match self.peek() {
            Some(c) if chars.contains(c) => {
                self.advance(c.len_utf8());
                true
            }
            _ => false,
        }
    }

    /// Consumes characters while `pred` holds and returns them.
    fn eat_while(&mut self, pred: impl Fn(char) -> bool) -> &'a str {
        let start = self.pos;
        let len = self
            .rest()
            .find(|c: char| !pred(c))
            .unwrap_or(self.rest().len());
        self.advance(len);

        &self.input[start..self.pos]
    }
}

/// Returns true if `text` starts with the word `word`, not followed by an
/// identifier character.
fn is_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word)
        .is_some_and(|rest| !rest.starts_with(is_ident_continue))
}

/// Returns true for a non-empty run of digits with `_` separators that
/// starts and ends with a digit, where `is_digit` tells the digits.
fn is_digit_group(text: &str, is_digit: impl Fn(&char) -> bool) -> bool {
    let first = text.chars().next();
    let last = text.chars().last();

    first.is_some_and(|c| is_digit(&c)) && last.is_some_and(|c| is_digit(&c))
}

/// Returns true for a valid decimal or octal integer numeral.
///
/// `DecimalNumeral` is `0` or a non-zero digit followed by digits and `_`
/// separators. `OctalNumeral` is `0`, optional underscores and octal digits.
fn is_integer_numeral(text: &str) -> bool {
    if text == "0" {
        return true;
    }

    match text.strip_prefix('0') {
        Some(octal) => {
            let digits = octal.trim_start_matches('_');
            is_digit_group(digits, |c| ('0'..='7').contains(c))
        }
        None => is_digit_group(text, char::is_ascii_digit),
    }
}

/// Returns true for the whitespace characters of `Gremlin.g4`.
fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{000C}')
}

/// Returns true for a character that can start an identifier.
fn is_ident_start(c: char) -> bool {
    c == '_' || c == '$' || unicode_ident::is_xid_start(c)
}

/// Returns true for a character that can continue an identifier.
fn is_ident_continue(c: char) -> bool {
    c == '$' || unicode_ident::is_xid_continue(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the kinds and texts of the non-trivia tokens of `input`.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the token lengths add up to the input length, which fits in usize"
    )]
    fn lex(input: &str) -> Vec<(SyntaxKind, &str)> {
        let mut pos = 0;
        tokenize(input)
            .into_iter()
            .filter_map(|t| {
                let text = &input[pos..pos + t.len];
                pos += t.len;
                (!t.kind.is_trivia()).then_some((t.kind, text))
            })
            .collect()
    }

    /// Returns true if lexing `input` reports an error.
    fn has_error(input: &str) -> bool {
        tokenize(input).iter().any(|t| t.error.is_some())
    }

    #[test]
    fn range_is_not_a_float() {
        use SyntaxKind::{DOT_DOT, INTEGER};
        assert_eq!(
            lex("1..5"),
            [(INTEGER, "1"), (DOT_DOT, ".."), (INTEGER, "5")]
        );
    }

    #[test]
    fn signs_belong_to_numbers() {
        use SyntaxKind::{FLOAT, INTEGER};
        assert_eq!(lex("-1"), [(INTEGER, "-1")]);
        assert_eq!(lex("+1.5"), [(FLOAT, "+1.5")]);
        assert_eq!(lex("-Infinity"), [(FLOAT, "-Infinity")]);
        assert_eq!(lex("-.5"), [(FLOAT, "-.5")]);
    }

    #[test]
    fn number_suffixes() {
        use SyntaxKind::{FLOAT, INTEGER};
        for text in ["1b", "1s", "1n", "1i", "1L", "0x1Fl", "017", "1_000"] {
            assert_eq!(lex(text), [(INTEGER, text)], "{text}");
            assert!(!has_error(text), "{text}");
        }

        for text in ["1d", "1.5f", "1e3", "1.5e-3m", ".5", "01.5"] {
            assert_eq!(lex(text), [(FLOAT, text)], "{text}");
            assert!(!has_error(text), "{text}");
        }
    }

    #[test]
    fn invalid_numbers() {
        for text in ["09", "1_", "0x", "1.5_", "0x_1"] {
            assert!(has_error(text), "{text}");
        }
    }

    #[test]
    fn strings_and_chars() {
        use SyntaxKind::{CHAR, IDENT, STRING};
        assert_eq!(lex(r#""a\"b""#), [(STRING, r#""a\"b""#)]);
        assert_eq!(lex("'x's"), [(STRING, "'x's")]);
        assert_eq!(lex("'x'c"), [(CHAR, "'x'c")]);
        assert_eq!(lex(r"'\n'c"), [(CHAR, r"'\n'c")]);
        assert_eq!(lex("''c"), [(STRING, "''"), (IDENT, "c")]);
        assert_eq!(lex("''s"), [(STRING, "''s")]);
        assert!(!has_error(r"'\u0041 \101 \7 \uu0041'"));
        assert!(has_error(r"'\q'"));
        assert!(has_error("'abc"));
    }

    #[test]
    fn comments_and_whitespace() {
        let tokens = tokenize("g // c\n\u{000C}.V()");
        assert_eq!(tokens[2].kind, SyntaxKind::COMMENT);
        assert!(tokens.iter().all(|t| t.error.is_none()));
    }

    #[test]
    fn lengths_cover_the_input() {
        let input = "g.V('ä', 1..2, [a:1], {x})//x";
        let total: usize = tokenize(input).iter().map(|t| t.len).sum();
        assert_eq!(total, input.len());
    }
}
