//! Parses and analyzes a Gremlin query and prints its diagnostics.
//!
//! ```text
//! cargo run --example analyze -- "g.V().outE('KNOWS').out('LIKES')"
//! ```

use std::process::ExitCode;

fn main() -> ExitCode {
    let source = std::env::args()
        .nth(1)
        .unwrap_or_else(|| String::from("g.V().outE('KNOWS').out('LIKES')"));

    let query = match degremlin::parse(&source) {
        Ok(query) => query,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::FAILURE;
        }
    };

    let hir = degremlin::hir::lower(&query);
    for diagnostic in &hir.diagnostics {
        eprintln!("{}", diagnostic.render(&source));
    }

    for statement in &hir.statements {
        let Some(traversal) = &statement.traversal else {
            continue;
        };
        for step in &traversal.steps {
            println!("{:<12} {} -> {}", step.name, step.input, step.output);
        }
    }

    if hir
        .diagnostics
        .iter()
        .any(|d| d.severity() == degremlin::Severity::Error)
    {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
