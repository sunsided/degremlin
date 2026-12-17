#!/usr/bin/env node
// Builds the WebAssembly module into `bindings/wasm/pkg/web/`.
//
//   node scripts/build.mjs           # release build
//   node scripts/build.mjs --dev     # no optimization, with debug symbols
//
// Requires `wasm-pack` and the `wasm32-unknown-unknown` Rust target.
import { execFileSync } from "node:child_process";
import { rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const crateDir = join(dirname(fileURLToPath(import.meta.url)), "..");
const pkgDir = join(crateDir, "pkg");
const webDir = join(pkgDir, "web");
const profile = process.argv.includes("--dev") ? "--dev" : "--release";

rmSync(pkgDir, { recursive: true, force: true });
execFileSync(
  "wasm-pack",
  ["build", profile, "--target", "web", "--out-dir", webDir, "--out-name", "degremlin", "--no-pack", "--", "--locked"],
  { cwd: crateDir, stdio: "inherit" },
);

console.log(`built ${webDir}`);
