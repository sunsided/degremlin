//! Tests for the [`miette::Diagnostic`] implementation.

use degremlin::{Note, NoteLevel, Span};
use miette::{Diagnostic, SourceSpan};

/// Returns the error that `g.V().outt()` gives, with `label` as its source name.
fn unknown_step_error(label: &str) -> degremlin::GremlinError {
    degremlin::parse_with_label("g.V().outt()", label).unwrap_err()
}

#[test]
fn source_has_the_label_as_name() {
    let err = unknown_step_error("people.gremlin");
    let source = err.source_code().expect("parse attaches the source");
    let contents = source.read_span(&SourceSpan::from(6..10), 0, 0).unwrap();

    assert_eq!(contents.name(), Some("people.gremlin"));
}

#[test]
fn notes_with_a_span_become_labels() {
    let mut err = unknown_step_error("query");
    err.notes.push(Note {
        span: Some(Span::new(0, 1)),
        message: "traversal starts here".into(),
        level: NoteLevel::Info,
    });

    let labels: Vec<_> = err.labels().unwrap().collect();

    assert_eq!(labels.len(), 2);
    assert_eq!(labels[1].label(), Some("traversal starts here"));
    assert_eq!(labels[1].offset(), 0);
}
