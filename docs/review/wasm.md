---
title: WebAssembly bindings and playground
applyTo: "bindings/wasm/**,.github/workflows/wasm.yml,.github/workflows/pages.yml"
summary: Stable JS result shapes, UTF-16 ranges, no throws on input, matching TypeScript types, playground and npm package.
---

# WebAssembly bindings and playground

- The exported functions (`parse`, `format`, `analyze`, `cst`, `version`) do not throw for
  invalid Gremlin. They return `{ ok, ... }` objects. Only a serialization failure or a
  wrong argument type throws.
- The TypeScript section `TS_TYPES` in `bindings/wasm/src/lib.rs` describes every returned
  shape. A change to a serialized struct changes `TS_TYPES` in the same commit.
- AST and CST spans are UTF-8 byte offsets. Diagnostics and steps carry UTF-16 `range`s.
  Do not mix the two. Test new offsets with non-ASCII input (`tests/smoke.test.mjs`).
- A change to the shape of a result is a breaking change for npm users. Name it in the
  commit body with a `BREAKING CHANGE:` line.
- The playground (`examples/browser/`) uses only the public package API, through the import
  map. It needs no bundler and no build step other than `scripts/build.mjs`.
- `scripts/site.mjs` rewrites the import map for GitHub Pages. If `index.html` changes the
  import map, update the script too.
- `tests/smoke.test.mjs` runs the deepest accepted inputs on the default wasm stack. Keep it
  green when you add recursion to the parser or the analysis.
- The npm package files are `bindings/wasm/npm/package.json` (its `version` is a
  placeholder; `scripts/build.mjs` writes the crate version) and `npm/node.js` (the Node.js
  entry point). `bindings/wasm/README.md` is the npm README: use absolute URLs.
