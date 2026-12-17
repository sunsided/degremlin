//! Tests of the HIR: traverser types, modulator folding and diagnostics.

use degremlin::hir::{self, HirQuery, HirTraversal, TraverserType as T};
use degremlin::{ErrorKind, Severity};

/// Parses and lowers `source`. The HIR borrows the AST, so the AST is
/// leaked to live for the whole test.
fn lower(source: &str) -> HirQuery<'static> {
    let query = Box::leak(Box::new(
        degremlin::parse(source).expect("the test query is valid"),
    ));
    hir::lower(query)
}

/// Returns the root traversal of the first query of `source`.
fn root(source: &str) -> HirTraversal<'static> {
    lower(source)
        .statements
        .remove(0)
        .traversal
        .expect("the query has a traversal")
}

/// Returns the codes of the diagnostics of `source`.
fn codes(source: &str) -> Vec<&'static str> {
    lower(source)
        .diagnostics
        .iter()
        .map(|d| d.kind().code())
        .collect()
}

#[test]
fn types_follow_the_steps() {
    let traversal = root("g.V().outE().inV().values('name').count()");
    assert_eq!(
        traversal.step_types(),
        [T::Vertex, T::Edge, T::Vertex, T::Unknown, T::Long]
    );
}

#[test]
fn modulators_fold_into_their_step() {
    let traversal = root("g.V().as('a').order().by('age', desc).by('name').select('a')");
    let names: Vec<&str> = traversal.steps.iter().map(|s| s.name).collect();
    assert_eq!(names, ["V", "order", "select"]);
    assert_eq!(traversal.steps[0].labels.len(), 1);
    assert_eq!(traversal.steps[1].modulators.len(), 2);
    assert_eq!(traversal.output, T::Vertex);
}

#[test]
fn loop_modulators_before_repeat_fold_into_it() {
    let traversal = root("g.V().until(has('name', 'ripple')).repeat(out()).emit()");
    let repeat = &traversal.steps[1];
    assert_eq!(repeat.name, "repeat");
    let names: Vec<&str> = repeat.modulators.iter().map(|m| m.name).collect();
    assert_eq!(names, ["until", "emit"]);
}

#[test]
fn nested_traversals_receive_the_input_type() {
    let traversal = root("g.E().where(outV().has('age'))");
    let child = &traversal.steps[1].children[0];
    assert_eq!(child.input, T::Edge);
    assert_eq!(child.output, T::Vertex);
}

#[test]
fn branches_join() {
    assert_eq!(root("g.V().union(out(), in())").output, T::Vertex);
    assert_eq!(root("g.V().union(out(), outE())").output, T::Unknown);
    assert_eq!(root("g.V().coalesce(outE(), inE())").output, T::Edge);
}

#[test]
fn edge_into_vertex_step_is_an_error_with_help() {
    let analysis = lower("g.V().outE('KNOWS').out('LIKES')");
    let [err] = analysis.diagnostics.as_slice() else {
        panic!("expected one diagnostic, got {:?}", analysis.diagnostics);
    };
    assert_eq!(err.kind().code(), "E0201");
    assert_eq!(err.severity(), Severity::Error);
    assert!(matches!(err.kind(), ErrorKind::TypeMismatch { .. }));
    let help: Vec<&str> = err.notes().iter().map(|n| &*n.message).collect();
    assert_eq!(help, ["insert `.inV()` before `.out(…)`"]);
}

#[test]
fn map_keeps_the_child_type() {
    assert_eq!(codes("g.V().map(outE()).out()"), ["E0201"]);
}

#[test]
fn vertex_into_edge_step_is_an_error() {
    assert_eq!(codes("g.V().inV()"), ["E0201"]);
    assert_eq!(codes("g.V().out().outV()"), ["E0201"]);
    assert_eq!(codes("g.V().count().values('x')"), ["E0201"]);
}

#[test]
fn unknown_types_never_cause_errors() {
    for source in [
        "g.V().values('x').out()",
        "g.inject(1).out()",
        "g.V().select('a').out()",
        "g.V().union(out(), outE()).inV()",
        "g.V().where(outE('a').or().outE('b'))",
        "g.V().map(values('x')).out()",
        "g.E().as('e').select('e').by(inV()).out()",
        "g.V().fold().order(local).by(values('age'))",
        "g.V().fold().limit(local, 1).out()",
        "g.V().fold().range(local, 0, 1).out()",
        "g.V().fold().skip(local, 1).out()",
        "g.V().fold().sample(local, 1).out()",
        "g.V().fold().tail(local, 1).out()",
        "g.V().fold().dedup(local).out()",
        "g.V().as('a').outE().dedup('a').by(out().count())",
        "g.V().as('a').addV('x').property('k', select('a').out())",
        "g.V().fold().unfold().out()",
        "g.V().match(__.as('a').outE().as('e'), __.as('e').inV().as('b'))",
        "g.V().as('a').outE().where(__.as('a').out())",
    ] {
        assert!(!codes(source).contains(&"E0201"), "{source}");
    }
}

#[test]
fn select_reads_the_labeled_type() {
    assert_eq!(
        root("g.V().outE().as('e').inV().select('e')").output,
        T::Edge
    );
    assert_eq!(
        codes("g.V().outE().as('e').inV().select('e').out()"),
        ["E0201"]
    );
}

#[test]
fn misspelled_label_is_a_warning_with_a_suggestion() {
    let analysis = lower("g.V().as('person').out().select('preson')");
    let [warning] = analysis.diagnostics.as_slice() else {
        panic!("expected one diagnostic, got {:?}", analysis.diagnostics);
    };
    assert_eq!(warning.kind().code(), "E0202");
    assert_eq!(warning.severity(), Severity::Warning);
    let help: Vec<&str> = warning.notes().iter().map(|n| &*n.message).collect();
    assert_eq!(help, ["did you mean `person`?"]);
    assert!(degremlin::analyze(&degremlin::parse("g.V().as('a').select('b')").unwrap()).is_ok());
}

#[test]
fn side_effect_keys_resolve() {
    for source in [
        "g.V().aggregate('x').cap('x')",
        "g.V().group('m').by(label).cap('m')",
        "g.withSideEffect('a', []).V().select('a')",
        "g.V().as('a').out().as('b').where('a', eq('b'))",
        "g.V().valueMap().select('name')",
    ] {
        assert!(!codes(source).contains(&"E0201"), "{source}");
    }
}

#[test]
fn diagnostics_render_with_source() {
    let source = "g.V().outE('KNOWS').out('LIKES')";
    let query = degremlin::parse(source).unwrap();
    let err = degremlin::analyze(&query).unwrap_err();
    let text = err.render(source);
    assert!(text.contains("error[E0201]"), "{text}");
    assert!(text.contains("help: insert `.inV()`"), "{text}");
}
