//! Parses Gremlin queries and prints them in canonical form.
//!
//! The printer removes comments and extra whitespace, uses double quotes for
//! strings, and puts each statement on its own line.
//!
//! ```text
//! cargo run --example print -- "g.V( ).has( 'age' , gt(30) )  // adults
//! g.E().limit(1)"
//! ```

use degremlin::ast::ToGremlin;
use std::process::ExitCode;

fn main() -> ExitCode {
    let source = std::env::args()
        .nth(1)
        .unwrap_or_else(|| String::from("g.V( ).has( 'age' , gt(30) )  // adults\ng.E().limit(1)"));

    let (query, diagnostics) = degremlin::parse_all(&source);
    for error in &diagnostics {
        eprintln!("{}", error.render(&source));
    }

    match query {
        Some(query) => {
            println!("{}", query.to_gremlin());
            ExitCode::SUCCESS
        }
        None => ExitCode::FAILURE,
    }
}
