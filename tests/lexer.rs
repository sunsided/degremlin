//! Lexer traps: inputs where a naive tokenizer splits or joins tokens
//! wrongly.

use degremlin::syntax::SyntaxKind::{self, *};

/// Returns the non-trivia tokens of `input` with their text.
fn tokens(input: &str) -> Vec<(SyntaxKind, String)> {
    degremlin::parse_cst(input)
        .tree
        .descendants_with_tokens()
        .filter_map(rowan::NodeOrToken::into_token)
        .filter(|t| !t.kind().is_trivia())
        .map(|t| (t.kind(), t.text().to_string()))
        .collect()
}

/// Returns the kinds of the non-trivia tokens of `input`.
fn kinds(input: &str) -> Vec<SyntaxKind> {
    tokens(input).into_iter().map(|(k, _)| k).collect()
}

/// Returns the token of a single-token input.
fn single(input: &str) -> (SyntaxKind, String) {
    let tokens = tokens(input);
    assert_eq!(tokens.len(), 1, "{input}: {tokens:?}");
    tokens.into_iter().next().unwrap()
}

#[test]
fn range_is_not_two_floats() {
    assert_eq!(kinds("1..5"), [INTEGER, DOT_DOT, INTEGER]);
}

#[test]
fn signs_belong_to_numbers() {
    assert_eq!(single("-1"), (INTEGER, "-1".into()));
    assert_eq!(single("+1.5"), (FLOAT, "+1.5".into()));
    assert_eq!(single("-Infinity"), (FLOAT, "-Infinity".into()));
}

#[test]
fn number_suffixes() {
    for int in [
        "1b", "1S", "1n", "1I", "1l", "0x1F", "0xffL", "017", "1_000",
    ] {
        assert_eq!(single(int).0, INTEGER, "{int}");
    }

    for float in ["1f", "1.5D", "1.5m", "1e10", "1.2E-3", ".5", "1.0M"] {
        assert_eq!(single(float).0, FLOAT, "{float}");
    }
}

#[test]
fn invalid_numbers_are_errors() {
    for bad in ["08", "0xG", "1.5_", "1e"] {
        assert!(!degremlin::parse_cst(bad).is_ok(), "{bad}");
    }
}

#[test]
fn string_and_char_suffixes() {
    assert_eq!(single("'x's").0, STRING);
    assert_eq!(single("\"x\"s").0, STRING);
    assert_eq!(single("'x'c").0, CHAR);
}

#[test]
fn escapes() {
    for ok in [r"'\u0041'", r"'\123'", r"'\t\n\'\\'", "'a\\\nb'"] {
        assert!(degremlin::parse_cst(ok).is_ok(), "{ok}");
    }

    for bad in [r"'\q'", r"'\u00G1'", "'open"] {
        assert!(!degremlin::parse_cst(bad).is_ok(), "{bad}");
    }
}

#[test]
fn bracket_forms_differ() {
    let shape = |input: &str| {
        degremlin::parse_cst(&format!("g.inject({input})"))
            .tree
            .descendants()
            .map(|n| n.kind())
            .find(|k| matches!(k, LIST | MAP | SET))
    };
    assert_eq!(shape("[:]"), Some(MAP));
    assert_eq!(shape("[k: v]"), Some(MAP));
    assert_eq!(shape("[a]"), Some(LIST));
    assert_eq!(shape("{a}"), Some(SET));
}

#[test]
fn queries_without_semicolons() {
    let query = degremlin::parse("g.V() g.E()\ng.V();").unwrap();
    assert_eq!(query.statements.len(), 3);
}

#[test]
fn empty_string_is_an_empty_query() {
    assert!(degremlin::parse("\"\"").is_ok());
}

#[test]
fn to_string_after_a_query() {
    assert!(degremlin::parse("g.V().count().toString()").is_ok());
}

#[test]
fn only_line_comments() {
    assert!(degremlin::parse("g.V() // all vertices").is_ok());
    assert!(degremlin::parse("g.V() /* no */").is_err());
}

#[test]
fn form_feed_is_whitespace() {
    assert!(degremlin::parse("g.V()\u{000C}.count()").is_ok());
}
