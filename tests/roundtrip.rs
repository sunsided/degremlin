//! Printing round trips: `parse → print → parse` keeps the query.
//!
//! The conformance test runs the same check over the whole upstream corpus.

use degremlin::ast::ToGremlin;

/// Asserts that `source` prints as `expected`, and that the printed text
/// parses to an equal AST.
fn assert_prints(source: &str, expected: &str) {
    let query = degremlin::parse(source).unwrap();
    let printed = query.to_gremlin();
    assert_eq!(printed, expected);
    let reparsed = degremlin::parse(&printed).unwrap();
    assert_eq!(reparsed.to_gremlin(), printed);
}

#[test]
fn canonical_spacing_and_quotes() {
    assert_prints(
        "g.V( ).has( 'name' , 'marko' )",
        r#"g.V().has("name", "marko")"#,
    );
}

#[test]
fn literals() {
    assert_prints(
        "g.inject(1L, 2.5d, true, null, [a: 1, (T.id): 2], {1}, 1..3, 'x'c)",
        r#"g.inject(1L, 2.5d, true, null, [a: 1, (T.id): 2], {1}, 1..3, "x"c)"#,
    );
    assert_prints("g.inject([:], [])", "g.inject([:], [])");
    assert_prints(r#"g.inject("a\"b\n")"#, r#"g.inject("a\"b\n")"#);
}

#[test]
fn nested_traversals_predicates_and_strategies() {
    assert_prints(
        "g.withStrategies(new ReadOnlyStrategy()).V().where(__.out().count().is(P.gt(1).and(lt(5))))",
        "g.withStrategies(new ReadOnlyStrategy()).V().where(__.out().count().is(P.gt(1).and(lt(5))))",
    );
}

#[test]
fn several_queries() {
    assert_prints("g.V(); g.E()", "g.V()\ng.E()");
}
