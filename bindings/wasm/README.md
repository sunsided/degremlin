# degremlin-wasm

WebAssembly bindings for [degremlin](../../README.md) and a browser playground.

The module exports `parse`, `format`, `analyze`, `cst` and `version`. The functions
return plain objects with an `ok` flag and do not throw for invalid Gremlin.
`degremlin.d.ts` in the build output has the types.

```text
node scripts/build.mjs           # build the module into pkg/web
node --test tests/*.test.mjs     # run the Node.js tests
node scripts/site.mjs            # assemble the playground into site/
```

From the repository root, `task wasm:serve` builds and serves the playground at
<http://localhost:8000>.
