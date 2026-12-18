//! Builds Gremlin traversals in Rust and prints them as query text.
//!
//! The example builds a recommendation query from function arguments, as an
//! application would, then shows the error for a step with wrong arguments.
//!
//! ```text
//! cargo run --example builder --features builder
//! ```

use std::process::ExitCode;

use degremlin::ast::ToGremlin;
use degremlin::builder::{__, GraphTraversal, Gremlin, Order, P, Scope, T, g, var};

/// Returns a traversal that finds the software that the friends of `person` created,
/// ranked by how many friends created it. Only friends older than `min_age` count.
fn recommendations(person: &str, min_age: i32, limit: i64) -> GraphTraversal {
    g().v(())
        .has(("person", "name", person))
        .out("knows")
        .has(("age", P::gt(min_age)))
        .out("created")
        .group_count(())
        .by("name")
        .order(Scope::LOCAL)
        .by((T::VALUE, Order::DESC))
        .limit((Scope::LOCAL, limit))
}

/// Returns a traversal that adds a person, with the name as a query parameter that
/// the server binds.
fn add_person() -> GraphTraversal {
    g().add_v("person")
        .property(("name", var("personName")))
        .property(("age", 29))
        .id()
}

/// Returns a traversal with a nested anonymous traversal: the people who created
/// software together with `person`.
fn collaborators(person: &str) -> GraphTraversal {
    g().v(())
        .has(("person", "name", person))
        .as_("me")
        .out("created")
        .in_("created")
        .where_(P::neq("me"))
        .dedup(())
        .project(("name", "projects"))
        .by("name")
        .by(__::out("created").count(()))
}

/// Builds `traversal`, then prints its text or its error.
fn show(title: &str, traversal: &GraphTraversal) -> bool {
    println!("{title}:");
    match traversal.build() {
        Ok(query) => {
            println!("  {}", query.to_gremlin());
            true
        }
        Err(err) => {
            eprintln!("{}", err.render(&traversal.to_gremlin()));
            false
        }
    }
}

fn main() -> ExitCode {
    let valid = [
        show("recommendations", &recommendations("marko", 30, 3)),
        show("add a person", &add_person()),
        show("collaborators", &collaborators("josh")),
    ];

    // `out` takes edge labels, not a predicate: build() reports the valid overloads.
    let invalid = show("wrong arguments", &g().v(()).out(P::gt(1)));

    if valid.iter().all(|ok| *ok) && !invalid {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
