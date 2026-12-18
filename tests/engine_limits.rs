//! Tests of the engine limits, the read-only `run` and the ids of `MemoryGraph`,
//! which the feature files cannot show.

use degremlin::engine::{EngineErrorKind, Limits, MemoryGraph, Options, run, run_mut, run_with};

/// Returns the error kind of `query` on an empty graph with `options`.
fn error_kind(query: &str, options: &Options) -> Option<EngineErrorKind> {
    let graph = MemoryGraph::new();
    let query = degremlin::parse(query).expect("the query is valid Gremlin");
    run_with(&graph, &query, options).err().map(|e| e.kind)
}

#[test]
fn too_many_traversers_is_a_limit_error() {
    let options = Options::default().with_limits(Limits::default().with_max_traversers(3));
    assert_eq!(
        error_kind("g.inject(1, 2, 3, 4)", &options),
        Some(EngineErrorKind::LimitExceeded)
    );
}

#[test]
fn repeat_without_exit_is_a_limit_error() {
    assert_eq!(
        error_kind("g.inject(1).repeat(__.identity())", &Options::default()),
        Some(EngineErrorKind::LimitExceeded)
    );
}

#[test]
fn reducing_body_counts_loops() {
    let graph = MemoryGraph::new();
    let query = degremlin::parse("g.inject(1, 2).repeat(__.fold().unfold()).times(2)")
        .expect("the query is valid Gremlin");
    assert_eq!(run(&graph, &query).expect("the query runs").len(), 2);
}

#[test]
fn run_rejects_mutation() {
    assert_eq!(
        error_kind("g.addV('person')", &Options::default()),
        Some(EngineErrorKind::ReadOnly)
    );
}

#[test]
fn explicit_id_equal_by_value_is_a_duplicate() {
    let mut graph = MemoryGraph::new();
    let query = degremlin::parse("g.addV('a').property(T.id, 1).addV('b').property(T.id, 1L)")
        .expect("the query is valid Gremlin");
    let err = run_mut(&mut graph, &query).expect_err("the second id is taken");
    assert_eq!(err.kind, EngineErrorKind::Graph);
}
