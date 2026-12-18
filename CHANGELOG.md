# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.2](https://github.com/sunsided/degremlin/compare/v0.1.1...v0.1.2) - 2026-12-18

### Added

- Add an execution engine that runs traversals against a graph
- Add a builder example
- Add a query builder with a generated Gremlin trait

### Changed

- Reject an explicit id that equals a used id by value
- Mark the public engine types non-exhaustive
- Count repeat loops in the step and check every scenario expectation
- Check the raw texts of a built traversal before parsing it

### Fixed

- Fix the crates.io publish step writing its log into the checkout

## [0.1.1](https://github.com/sunsided/degremlin/releases/tag/v0.1.1) - 2026-12-18

### Changed

- Publish the npm package from the release workflow with trusted publishing and provenance. The
  crate has no code changes since 0.1.0.

## [0.1.0](https://github.com/sunsided/degremlin/releases/tag/v0.1.0) - 2026-12-18

### Added

- Add git hooks, review rules and contributing guide
- Add README badges and align the crate metadata
- Add Codecov configuration
- Add WebAssembly bindings and a browser playground
- Add parse and print examples
- Add gremlin-lang parser, typed AST and HIR analysis

### Changed

- Build the fuzz targets for the glibc target in CI
- Enforce the High-assurance lint profile across the workspace
- Automate releases with release-plz
- Publish the wasm bindings as an npm package
- Render mermaid diagrams in rustdoc and test README examples
- Lint the fuzz crate and add corpus benchmarks
- Describe the licenses with REUSE
- Tighten cargo-deny, Dependabot and typos settings
- Align the Taskfile and CI with the hardening baseline
- Name the source and label notes in miette reports

### Dependencies

- Bump taiki-e/install-action

### Fixed

- Fix exponential parse time and trim HIR copies

### Removed

- Remove unchecked arithmetic, indexing and casts on input paths

### Added

- Lexer and lossless rowan CST for gremlin-lang (TinkerPop 4.0.0-beta.4 grammar).
- Typed AST with a step signature table, a `ToGremlin` printer and visitors.
- Error recovery and multi-error parsing with `parse_all`.
- HIR with traverser type inference and step label resolution (`analyze`).
