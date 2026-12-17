//! The CST holds every byte of its input, for any input.
//!
//! The conformance test checks the upstream corpus; this test checks
//! arbitrary and Gremlin-like strings.

use proptest::prelude::*;

/// Asserts that the CST text of `input` is `input`, and that the AST
/// builder does not panic on it.
fn check(input: &str) {
    let cst = degremlin::parse_cst(input);
    assert_eq!(cst.tree.to_string(), input);
    let query = degremlin::parse(input);
    #[cfg(feature = "hir")]
    if let Ok(query) = &query {
        let _hir = degremlin::hir::lower(query);
    }

    drop(query);
}

/// Returns a strategy for strings built from Gremlin tokens, which reach
/// deeper into the parser than random text.
fn gremlin_like() -> impl Strategy<Value = String> {
    let piece = prop::sample::select(vec![
        "g", "__", ".", "V", "out", "has", "(", ")", "[", "]", "{", "}", ":", ",", ";", "..",
        "'a'", "\"b\"", "1", "-2.5d", "0x1F", "T.id", "P.gt", "new", "x", " ", "\n", "// c\n",
        "where", "select", "as", "by", "repeat", "times", "inV", "outE", "count",
    ]);
    prop::collection::vec(piece, 0..40).prop_map(|pieces| pieces.concat())
}

proptest! {
    #[test]
    fn arbitrary_text(input in any::<String>()) {
        check(&input);
    }

    #[test]
    fn gremlin_like_text(input in gremlin_like()) {
        check(&input);
    }
}
