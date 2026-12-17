//! Parses a Gremlin query into a lossless CST and prints the tree.
//!
//! The parser always builds a tree, also for invalid input. Syntax errors
//! show after the tree.
//!
//! ```text
//! cargo run --example parse -- "g.V().has('name', 'marko').out('knows')"
//! ```

use std::process::ExitCode;

fn main() -> ExitCode {
    let source = std::env::args()
        .nth(1)
        .unwrap_or_else(|| String::from("g.V().has('name', 'marko').out('knows')"));

    let parse = degremlin::parse_cst(&source);
    print!("{:#?}", parse.tree);

    for error in &parse.errors {
        eprintln!("{}", error.render(&source));
    }

    if parse.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
