// Runs the built module in Node. Build it first with `node scripts/build.mjs`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { analyze, cst, format, initSync, parse } from "../pkg/web/degremlin.js";

initSync({ module: readFileSync(new URL("../pkg/web/degremlin_bg.wasm", import.meta.url)) });

test("type errors are diagnostics of an ok result", () => {
  const result = analyze("g.V().outE('knows').out('likes')");
  assert.equal(result.ok, true);
  assert.equal(result.diagnostics[0].code, "E0201");
  assert.equal(result.diagnostics[0].severity, "error");
  assert.deepEqual(
    result.steps.map((s) => [s.name, s.output]),
    [["V", "Vertex"], ["outE", "Edge"], ["out", "Vertex"]],
  );
});

test("label typos are warnings", () => {
  const result = analyze("g.V().as('person').select('preson')");
  assert.equal(result.diagnostics[0].severity, "warning");
  assert.equal(result.diagnostics[0].notes[0].message, "did you mean `person`?");
});

test("syntax errors make the result fail, with UTF-16 ranges", () => {
  const source = "g.V('ä😀').outt()";
  const result = parse(source);
  assert.equal(result.ok, false);
  const { range } = result.errors[0];
  assert.equal(source.slice(range.start, range.end), "outt");
});

test("big numbers serialize", () => {
  for (const source of ["g.inject(9223372036854775807L)", "g.inject(1n)", "g.inject(1.5m)"]) {
    assert.equal(parse(source).ok, true, source);
  }
});

test("format prints canonical text", () => {
  assert.equal(format("g.V( ).has( 'age' , gt(30) ) // adults").gremlin, 'g.V().has("age", gt(30))');
});

test("the CST is lossless also for invalid input", () => {
  const source = "g.V(";
  const { tree, errors } = cst(source);
  assert.ok(errors.length > 0);
  assert.equal(tree.span.end, source.length);
});

test("the deepest accepted input fits the wasm stack", () => {
  const links = ".negate()".repeat(63);
  let predicate = "gt(1)";
  for (let i = 0; i < 62; i++) predicate = `gt(1)${links}.and(${predicate})`;
  const deepPredicate = `g.V().has('a', ${predicate})`;

  // The deepest nesting of traversals that still parses.
  let depth = 1;
  while (analyze(`g.V().${"where(".repeat(depth + 1)}out()${")".repeat(depth + 1)}`).ok) depth++;
  assert.ok(depth >= 40, `only ${depth} levels parse`);
  const deepTraversal = `g.V().${"where(".repeat(depth)}out()${")".repeat(depth)}`;

  for (const source of [deepPredicate, deepTraversal]) {
    assert.equal(analyze(source).ok, true);
    assert.equal(parse(source).ok, true);
    assert.equal(cst(source).errors.length, 0);
    assert.equal(format(source).ok, true);
  }
});
