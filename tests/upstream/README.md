# Apache TinkerPop test data

This directory holds files from [Apache TinkerPop](https://github.com/apache/tinkerpop),
release **4.0.0-beta.4** (commit `a705cb4d481e7cd9aa17e466075f0c85b6123a0c`):

| Path here | Upstream path |
|---|---|
| `Gremlin.g4` | `gremlin-language/src/main/antlr4/Gremlin.g4` |
| `features/` | `gremlin-test/src/main/resources/org/apache/tinkerpop/gremlin/test/features/` |
| `grammar/` | `gremlin-language/src/test/resources/*.txt` |

The files are unmodified. They are licensed under the Apache License 2.0 by the
Apache Software Foundation; see `LICENSE` and `NOTICE` in this directory. These
files are not covered by the crate's own licenses and are excluded from the
published crate.

`Gremlin.g4` is the reference grammar. `tests/grammar_coverage.rs` compares its
step lists with the step table of the crate. `tests/conformance.rs` parses every
Gremlin query of the feature files and checks the grammar test files.

`UPSTREAM.toml` records the pinned release. The `Upstream TinkerPop release`
workflow checks monthly whether a newer 4.x tag exists and fails if so. To adopt
one, copy the files above again from the new tag, update `UPSTREAM.toml`, and
re-bless the known failures with `CONFORMANCE_BLESS=1 cargo test --test conformance`.
