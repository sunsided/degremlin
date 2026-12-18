// Node.js entry point.
//
// The browser build loads its WebAssembly module with `fetch()`, which Node
// cannot do for `file:` URLs. This file instantiates the module from disk at
// import time, so the API works without `await init()`. A later `init()` call
// does nothing, so code stays portable between runtimes.
import { readFileSync } from "node:fs";
import { initSync } from "./web/degremlin.js";

initSync({ module: readFileSync(new URL("./web/degremlin_bg.wasm", import.meta.url)) });

export * from "./web/degremlin.js";
export { default } from "./web/degremlin.js";
