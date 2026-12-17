# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Lexer and lossless rowan CST for gremlin-lang (TinkerPop 4.0.0-beta.4 grammar).
- Typed AST with a step signature table, a `ToGremlin` printer and visitors.
- Error recovery and multi-error parsing with `parse_all`.
- HIR with traverser type inference and step label resolution (`analyze`).
