//! Error kinds, spans and notes of rejected queries.

use degremlin::{ErrorKind, Span};

/// Returns the error of `source`, which must not parse.
fn error(source: &str) -> degremlin::GremlinError {
    degremlin::parse(source).expect_err(source)
}

/// Returns the code of the error of `source`.
fn code(source: &str) -> &'static str {
    error(source).kind().code()
}

#[test]
fn over_acceptance_is_rejected() {
    for source in [
        "g.V(count)",
        "g.V().",
        "g.V().out(",
        "g.inject([1, 2)",
        "g.V().next().out()",
        "g.inject([k:])",
        "g.inject(1..)",
        "g.tx().error()",
        "g.V().as('a',)",
        "h.V()",
        "out()",
        "g.V();;",
    ] {
        assert!(degremlin::parse(source).is_err(), "{source}");
    }
}

#[test]
fn codes() {
    assert_eq!(code(""), "E0001");
    assert_eq!(code("g.V("), "E0002");
    assert_eq!(code("g.V(#)"), "E0003");
    assert_eq!(code("g.V(08)"), "E0004");
    assert_eq!(code("g.V('x)"), "E0005");
    assert_eq!(code(r"g.V('\q')"), "E0006");
    assert_eq!(code("g.V().outt()"), "E0101");
    assert_eq!(code("g.V().has(1)"), "E0102");
    assert_eq!(code("g.V().next().out()"), "E0104");
}

#[test]
fn unknown_step_has_span_and_suggestion() {
    let err = error("g.V().outt()");
    assert_eq!(err.kind().code(), "E0101");
    assert_eq!(err.span(), Span::new(6, 10));
    let notes: Vec<&str> = err.notes().iter().map(|n| &*n.message).collect();
    assert!(notes.contains(&"did you mean `out`?"), "{notes:?}");
}

#[test]
fn wrong_arguments_list_the_overloads() {
    let err = error("g.V().has(1)");
    let ErrorKind::InvalidArguments { method, overloads } = err.kind() else {
        panic!("{:?}", err.kind());
    };
    assert_eq!(method, "has");
    assert!(overloads.len() > 3);
}

#[test]
fn reserved_word_as_variable() {
    assert_eq!(code("g.V().has('a', count)"), "E0103");
}

#[test]
fn rendered_error_points_at_the_span() {
    let text = error("g.V().outt()").to_string();
    assert!(text.contains("--> query:1:7"), "{text}");
    assert!(text.contains("      ^^^^"), "{text}");
}

#[test]
fn parse_all_reports_every_query() {
    let (query, diagnostics) = degremlin::parse_all("g.V().outt(); g.V(); g.E().inn()");
    assert!(query.is_none());
    assert_eq!(diagnostics.len(), 2);
}

#[test]
fn labels_name_the_source() {
    let err = degremlin::parse_with_label("g.V(", "my.gremlin").unwrap_err();
    assert_eq!(err.source_label(), Some("my.gremlin"));
    assert!(err.to_string().contains("--> my.gremlin:1:5"));
}
