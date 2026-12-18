//! Benchmarks for parsing and analysis over the vendored `TinkerPop` corpus.
//!
//! Each benchmark runs one stage over every query of the feature files, so the
//! numbers show the cost of a realistic mix of traversals.

use criterion::{Criterion, Throughput};

#[path = "../tests/support/corpus.rs"]
mod corpus;

/// Loads every query of the vendored feature files.
fn queries() -> Vec<String> {
    let mut queries = Vec::new();
    for file in corpus::feature_files(&corpus::upstream_dir().join("features")) {
        let text = std::fs::read_to_string(&file).expect("the feature file is readable");
        queries.extend(corpus::docstrings(&text));
    }

    queries
}

/// Measures the lossless CST parser, the typed AST and the HIR analysis.
fn bench_stages(criterion: &mut Criterion) {
    let queries = queries();
    let bytes: usize = queries.iter().map(String::len).sum();
    let parsed: Vec<_> = queries
        .iter()
        .filter_map(|q| degremlin::parse(q).ok())
        .collect();

    let mut group = criterion.benchmark_group("corpus");
    group.throughput(Throughput::Bytes(
        u64::try_from(bytes).expect("the corpus size fits in u64"),
    ));
    group.bench_function("parse_cst", |b| {
        b.iter(|| {
            queries
                .iter()
                .map(|q| degremlin::parse_cst(q).errors.len())
                .sum::<usize>()
        });
    });
    group.bench_function("parse", |b| {
        b.iter(|| {
            queries
                .iter()
                .filter(|q| degremlin::parse(q).is_ok())
                .count()
        });
    });
    group.bench_function("analyze", |b| {
        b.iter(|| {
            parsed
                .iter()
                .map(|q| degremlin::hir::lower(q).diagnostics.len())
                .sum::<usize>()
        });
    });
    group.finish();
}

/// Runs every benchmark in this file with criterion's command-line flags.
fn main() {
    let mut criterion = Criterion::default().configure_from_args();

    bench_stages(&mut criterion);
    criterion.final_summary();
}
