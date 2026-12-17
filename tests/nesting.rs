//! Deep nesting is rejected with an error, never with a stack overflow.

/// Runs `f` on a thread with a 2 MiB stack, like a default spawned thread.
fn on_small_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(f)
        .expect("the test thread starts")
        .join()
        .expect("the test thread does not panic");
}

/// Returns `depth` nested `where(…)` calls around `out()`.
fn nested_traversals(depth: usize) -> String {
    format!("g.V().{}out(){}", "where(".repeat(depth), ")".repeat(depth))
}

#[test]
fn moderate_nesting_parses_and_analyzes() {
    on_small_stack(|| {
        let query = degremlin::parse(&nested_traversals(40)).unwrap();
        #[cfg(feature = "hir")]
        degremlin::analyze(&query).unwrap();
        drop(query);
        degremlin::parse(&format!("g.inject({}1{})", "[".repeat(50), "]".repeat(50))).unwrap();
    });
}

#[test]
fn deep_nesting_is_an_error() {
    on_small_stack(|| {
        for source in [
            nested_traversals(10_000),
            format!("g.inject({}1{})", "[".repeat(100_000), "]".repeat(100_000)),
            format!("g.inject({}1{})", "(".repeat(100_000), ")".repeat(100_000)),
            format!("g.inject({})", "[".repeat(100_000)),
        ] {
            let err = degremlin::parse(&source).unwrap_err();
            assert_eq!(err.kind().code(), "E0007", "{}", err.kind());
            let cst = degremlin::parse_cst(&source);
            assert_eq!(cst.tree.to_string(), source);
        }
    });
}

/// Returns a flat predicate chain with `length` links, such as
/// `gt(1).and(gt(1)).and(gt(1))`, inside `has`.
fn predicate_chain(link: &str, length: usize) -> String {
    format!("g.V().has('a', gt(1){})", link.repeat(length))
}

#[test]
fn long_predicate_chains_are_an_error() {
    on_small_stack(|| {
        for source in [
            predicate_chain(".and(gt(1))", 100_000),
            predicate_chain(".or(gt(1))", 100_000),
            predicate_chain(".negate()", 100_000),
        ] {
            let err = degremlin::parse(&source).unwrap_err();
            assert_eq!(err.kind().code(), "E0007", "{}", err.kind());
        }
    });
}

/// Returns predicate chains of the longest allowed length, nested as deep
/// as the parser allows: the deepest predicate tree that parses.
fn deepest_predicate(levels: usize) -> String {
    let links = ".negate()".repeat(63);
    let mut predicate = String::from("gt(1)");
    for _ in 0..levels {
        predicate = format!("gt(1){links}.and({predicate})");
    }

    format!("g.V().has('a', {predicate})")
}

#[test]
fn deepest_predicate_tree_fits_the_stack() {
    on_small_stack(|| {
        let mut levels = 1;
        while let Ok(query) = degremlin::parse(&deepest_predicate(levels)) {
            let printed = degremlin::ast::ToGremlin::to_gremlin(&query);
            assert!(printed.len() > levels);
            #[cfg(feature = "hir")]
            drop(degremlin::hir::lower(&query));
            levels += 1;
        }

        assert!(levels > 10, "only {levels} levels parse");
    });
}
