# degremlin

[![crates.io](https://img.shields.io/crates/v/degremlin.svg)](https://crates.io/crates/degremlin)
[![docs.rs](https://img.shields.io/docsrs/degremlin)](https://docs.rs/degremlin)
[![CI](https://github.com/sunsided/degremlin/actions/workflows/ci.yml/badge.svg)](https://github.com/sunsided/degremlin/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/sunsided/degremlin/graph/badge.svg)](https://codecov.io/gh/sunsided/degremlin)
[![MSRV](https://img.shields.io/crates/msrv/degremlin)](https://crates.io/crates/degremlin)
[![License](https://img.shields.io/crates/l/degremlin)](https://github.com/sunsided/degremlin#license)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)
[![Playground](https://img.shields.io/badge/playground-live-blue)](https://sunsided.github.io/degremlin/)

<!-- START doctoc generated TOC please keep comment here to allow auto update -->
<!-- DON'T EDIT THIS SECTION, INSTEAD RE-RUN doctoc TO UPDATE -->

- [Quick start](#quick-start)
  - [Query builder](#query-builder)
  - [Execution engine](#execution-engine)
- [Playground](#playground)
- [Layers](#layers)
- [Conformance](#conformance)
- [Features](#features)
- [Safety](#safety)
- [MSRV](#msrv)
- [Contributing](#contributing)
- [License](#license)

<!-- END doctoc -->

A Rust parser and static analyzer for **gremlin-lang**, the language of the Apache TinkerPop™
`Gremlin.g4` grammar (TinkerPop 4).

This project is independent and is not affiliated with, endorsed by, or sponsored by the
Apache Software Foundation. Apache TinkerPop, TinkerPop and Gremlin are trademarks of the
Apache Software Foundation.

`degremlin` reads the Gremlin queries that the ANTLR grammar defines, with one deliberate
difference: it rejects a trailing comma after variadic arguments, such as `as('a',)`, which the
ANTLR grammar accepts by accident. It reads no Gremlin-Groovy, so no lambdas, no closures and
no Groovy syntax. It builds a lossless
[rowan](https://github.com/rust-analyzer/rowan) syntax tree, a typed AST, and an HIR that
infers the traverser type after each step and resolves step labels.

## Quick start

```toml
[dependencies]
degremlin = "0.1"
```

```rust
let query = degremlin::parse("g.V().hasLabel('person').out('knows').values('name')").unwrap();
let hir = degremlin::analyze(&query).unwrap();
assert!(hir.diagnostics.is_empty());
```

A traverser type mismatch is an error with a fix:

```text
$ cargo run --example analyze -- "g.V().outE('KNOWS').out('LIKES')"
error[E0201]: `out` expects Vertex traversers, found Edge
 --> query:1:21
  |
1 | g.V().outE('KNOWS').out('LIKES')
  |                     ^^^
  = help: insert `.inV()` before `.out(…)`
```

A misspelled label is a warning, because Gremlin resolves keys at run time:

```text
warning[E0202]: no step defines the label or side-effect key `preson`
 --> query:1:33
  |
1 | g.V().as('person').out().select('preson')
  |                                 ^^^^^^^^
  = help: did you mean `person`?
```

More examples:

```text
cargo run --example parse -- "g.V().out('knows')"    # print the lossless CST
cargo run --example print -- "g.V( ).has( 'age' , gt(30) )"  # print canonical text
```

### Query builder

With the `builder` feature, write the traversal in Rust. `build()` prints it and parses the
text, so the parser checks the arguments and selects each overload:

```rust
use degremlin::ast::ToGremlin;
use degremlin::builder::{__, Gremlin, P, g};

let traversal = g()
    .v(())
    .has(("age", P::gt(30)))
    .out("created")
    .where_(__::in_("created").count(()).is(P::gt(1)))
    .values("name");
assert_eq!(
    traversal.to_gremlin(),
    r#"g.V().has("age", P.gt(30)).out("created").where(__.in("created").count().is(P.gt(1))).values("name")"#
);
let query = traversal.build().expect("the traversal is valid Gremlin");
assert_eq!(query.statements.len(), 1);
```

### Execution engine

With the `engine` feature, run a query against a graph store. Implement the `engine::Graph`
trait for the store, and `engine::GraphMut` for the steps that change the graph.
`engine::MemoryGraph` is a store in memory:

```rust
use degremlin::engine::{MemoryGraph, Object, run, run_mut};

let mut graph = MemoryGraph::new();
let setup = degremlin::parse(
    "g.addV('person').property('name', 'marko').as('m').\
       addV('person').property('name', 'vadas').\
       addE('knows').from('m')",
).expect("the setup is valid Gremlin");
run_mut(&mut graph, &setup).expect("the setup runs");

let query = degremlin::parse("g.V().has('name', 'marko').out('knows').values('name')")
    .expect("the query is valid Gremlin");
let names = run(&graph, &query).expect("the query runs");
assert_eq!(names, [Object::String("vadas".into())]);
```

The engine evaluates one step at a time over all traversers, with bounds on the traversers and
on the `repeat` loops. It does not run `match`, OLAP steps such as `pageRank`, `io`, provider
steps such as `call`, `SubgraphStrategy` or `PartitionStrategy`, dates or meta-properties;
these return an `Unsupported` error.

[`examples/petgraph.rs`](https://github.com/sunsided/degremlin/blob/main/examples/petgraph.rs)
implements the traits for a petgraph `StableGraph` and runs traversals from the query builder:

```text
cargo run --example petgraph --features engine,builder
```

## Playground

The [playground](https://sunsided.github.io/degremlin/) runs the parser in the browser. It
highlights the query, shows its diagnostics, the traverser type of each step, the AST, the
CST and the canonical text.

[`bindings/wasm`](https://github.com/sunsided/degremlin/tree/main/bindings/wasm) builds it,
and also the npm package `@sunsided/degremlin` for Node.js and browsers. To run the
playground locally, install `wasm-pack` and the `wasm32-unknown-unknown` target:

```text
task wasm:serve   # then open http://localhost:8000
```

## Layers

```mermaid
flowchart LR
    src[query text] --> lex[lexer] --> cst[lossless CST]
    cst --> ast[typed AST]
    ast --> print[ToGremlin printer]
    ast --> hir[HIR: types, labels, diagnostics]
    ast --> engine[engine: run against a graph]
```

- **Lexer and CST** (`parse_cst`): every byte of the input is in the tree, errors included.
  The parser recovers at `;` and at the start of the next query.
- **Typed AST** (`parse`, `parse_all`): steps, predicates, enums, strategies and literals. A
  step table generated from `Gremlin.g4` selects the overload of each call, so wrong arguments
  give a list of the valid overloads. Unknown steps get spelling suggestions.
- **Printer** (`ast::ToGremlin`): prints any AST back as canonical Gremlin.
- **Visitors** (`ast::Visit`, `ast::VisitMut`).
- **Builder** (`builder::g`; feature `builder`): write traversals as Rust method calls. The
  `Gremlin` trait has one method per step, generated from the same step table.
- **HIR** (`analyze`, `hir::lower`; feature `hir`, on by default): modulators such as `by` and
  `as` folded into their step, the traverser type before and after each step, nested traversals
  typed from their parent step, and label resolution.
- **Engine** (`engine::run`, `engine::run_mut`; feature `engine`): an interpreter that runs
  the AST against any store that implements `engine::Graph`.

## Conformance

The tests use the Gremlin queries of the TinkerPop 4.0.0-beta.4 `gremlin-test` feature files
and the grammar test files of `gremlin-language` (vendored in `tests/upstream/`, Apache-2.0).
Every query parses, its CST is lossless, printing and parsing again gives the same AST, and the
analysis reports no error. The invalid queries and values of the grammar tests are rejected.

```sh
task test:conformance
```

The engine runs the scenarios of the feature files on the modern graph and on the empty graph,
and compares the results with the expected results. The scenarios that it fails are listed in
`tests/engine_known_failures.txt`. The list can only get shorter.

## Features

| Feature | Default | Description |
|---|---|---|
| `hir` | yes | The HIR and `analyze`. |
| `builder` | no | The query builder: the `Gremlin` trait, `g()`, `__`, `P` and the enum constants. |
| `engine` | no | The execution engine: `run`, the `Graph` and `GraphMut` traits, and `MemoryGraph`. Enables `hir`. |
| `serde` | no | `Serialize` for the AST, the HIR and the errors. |
| `miette` | no | `miette::Diagnostic` for `GremlinError`. |

## Safety

The crate has `#![forbid(unsafe_code)]`. Nesting is limited to 64 levels, so untrusted input
cannot overflow the stack. Parsing and analysis fit a 2 MiB thread stack. The parser reports at
most 64 errors.

## MSRV

The minimum supported Rust version is 1.94. CI checks it. A raise of the MSRV comes in a
minor release and is noted in the changelog.

## Contributing

See [CONTRIBUTING.md](https://github.com/sunsided/degremlin/blob/main/CONTRIBUTING.md).

## License

Licensed under any of

- European Union Public Licence 1.2 ([LICENSE-EUPL](https://github.com/sunsided/degremlin/blob/main/LICENSE-EUPL)),
- MIT license ([LICENSE-MIT](https://github.com/sunsided/degremlin/blob/main/LICENSE-MIT)),
- Apache License 2.0 ([LICENSE-APACHE](https://github.com/sunsided/degremlin/blob/main/LICENSE-APACHE)),

at your option. The code in [`examples/`](https://github.com/sunsided/degremlin/tree/main/examples)
is public domain under [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/), so you can
copy it into anything. The vendored Apache TinkerPop files in `tests/upstream/` stay under the
Apache License 2.0. [`REUSE.toml`](https://github.com/sunsided/degremlin/blob/main/REUSE.toml)
maps every path to its license.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this work by you shall be licensed as above, without any additional terms or conditions.
