# @sunsided/degremlin

[degremlin](https://github.com/sunsided/degremlin), a parser and static analyzer for Gremlin
(gremlin-lang) traversals, compiled to WebAssembly for Node.js and browsers. Try it in the
[playground](https://sunsided.github.io/degremlin/).

```sh
npm install @sunsided/degremlin
```

```js
import { analyze } from "@sunsided/degremlin";

const result = analyze("g.V().outE('knows').out('created')");
if (result.ok) {
  for (const d of result.diagnostics) console.log(d.rendered);
  for (const step of result.steps) console.log(step.name, step.input, "->", step.output);
}
```

In Node.js the module is ready after `import`. In a browser, call the default export once
first: `await init()` loads `degremlin_bg.wasm` from next to `degremlin.js`.

The module exports `parse`, `format`, `analyze`, `cst` and `version`. The functions return
plain objects with an `ok` flag and do not throw for invalid Gremlin. `web/degremlin.d.ts`
has the types. Spans in the AST and CST are UTF-8 byte offsets. Diagnostics and steps also
carry UTF-16 `range`s for `String.prototype.slice`.

## Development

```sh
node scripts/build.mjs           # build the npm package into pkg/
node --test tests/*.test.mjs     # run the Node.js tests
node scripts/site.mjs            # assemble the playground into site/
```

From the repository root, `task wasm:serve` builds and serves the playground at
<http://localhost:8000>, and `task wasm:pack` packs the npm package into `dist/`.

Licensed under EUPL-1.2 OR MIT OR Apache-2.0, at your option.
