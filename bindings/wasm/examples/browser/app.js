import init, { analyze, cst, format, parse, version } from "degremlin";
import { EXAMPLES } from "./examples.js";

// The module must be instantiated before first use. `init()` fetches
// `degremlin_bg.wasm` from next to `degremlin.js`.
await init();

const source = document.querySelector("#source");
const highlight = document.querySelector("#highlight");
const diagnostics = document.querySelector("#diagnostics");
const output = document.querySelector("#output");
const tabs = document.querySelectorAll("[role=tab]");

document.querySelector("#version").textContent = `v${version()}`;

const picker = document.querySelector("#example");
picker.append(
  new Option("(edited)", "", false, false),
  ...EXAMPLES.map((example, i) => new Option(example.name, String(i))),
);
picker.options[0].hidden = true;
picker.addEventListener("change", () => {
  source.value = EXAMPLES[picker.value].query;
  source.setSelectionRange(0, 0);
  source.scrollTop = 0;
  update();
});
source.value = EXAMPLES[0].query;
picker.value = "0";

/** Words that the parser reads as keywords in their position. */
const KEYWORDS = new Set(["g", "__", "new", "true", "false", "null", "NaN", "Infinity"]);

/** Everything derived from the current source; `update()` rebuilds it. */
let state;
/** The selected tab; the page sets the first one in its markup. */
let view = document.querySelector("[role=tab][aria-selected=true]").dataset.view;
let showRawAst = false;
/** Source ranges to mark while the pointer is over the output pane. */
let hoverMarks = [];
/** Open or closed state of AST tree nodes by path, kept across edits. */
const astOpen = new Map();
/** AST tree nodes with a source span, to find the node at the caret. */
let astNodes = [];

for (const tab of tabs) {
  tab.addEventListener("click", () => {
    view = tab.dataset.view;
    tabs.forEach((t) => t.setAttribute("aria-selected", String(t === tab)));
    hoverMarks = [];
    renderView();
    paintEditor();
  });
}

source.addEventListener("input", update);
source.addEventListener("scroll", () => {
  highlight.scrollTop = source.scrollTop;
  highlight.scrollLeft = source.scrollLeft;
});
document.addEventListener("selectionchange", () => {
  if (document.activeElement === source && view === "ast") revealAstNode(source.selectionStart);
});

function update() {
  const text = source.value;
  if (picker.value && text !== EXAMPLES[picker.value].query) picker.value = "";

  // The CST is lossless: its tokens give the input back, so it drives the
  // highlighting also while the query is invalid.
  const tree = cst(text).tree;
  const analyzed = analyze(text);
  const parsed = parse(text);

  state = {
    text,
    tree,
    tokens: flattenTokens(tree),
    // Syntax errors when the input does not parse, else type and label findings.
    diagnostics: analyzed.ok ? analyzed.diagnostics : analyzed.errors,
    steps: analyzed.ok ? analyzed.steps : null,
    ast: parsed.ok ? parsed.ast : null,
    utf16: byteToUtf16(text),
  };

  hoverMarks = [];
  diagnostics.replaceChildren(...state.diagnostics.map(renderDiagnostic));
  renderView();
  paintEditor();
}

/** Flattens the CST into tokens with UTF-16 offsets and their ancestor nodes, innermost last. */
function flattenTokens(tree) {
  const tokens = [];
  let offset = 0;
  const walk = (node, ancestors) => {
    for (const child of node.children) {
      if ("children" in child) {
        walk(child, [...ancestors, child]);
      } else {
        const start = offset;
        offset += child.text.length;
        tokens.push({ kind: child.kind, text: child.text, start, end: offset, ancestors });
      }
    }
  };
  walk(tree, [tree]);
  return tokens;
}

/** Maps every UTF-8 byte offset of `text` to its UTF-16 offset. */
function byteToUtf16(text) {
  const map = [];
  let utf16 = 0;
  for (const char of text) {
    const code = char.codePointAt(0);
    const bytes = code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
    for (let i = 0; i < bytes; i++) map.push(utf16);
    utf16 += char.length;
  }
  map.push(utf16);
  return (byte) => map[Math.min(byte, map.length - 1)];
}

/** Maps a token to a CSS class, from its kind, text and parent. */
function tokenClass(token) {
  const { kind } = token;
  if (kind === "COMMENT") return "comment";
  if (kind === "STRING" || kind === "CHAR") return "string";
  if (kind === "INTEGER" || kind === "FLOAT") return "number";
  if (kind !== "IDENT") return null;
  if (KEYWORDS.has(token.text)) return "keyword";
  return token.ancestors.at(-1).kind === "CALL" ? "step" : null;
}

/**
 * Paints the highlighted copy of the source behind the textarea, with
 * underlines for diagnostics and the hover marks. Diagnostics carry UTF-16
 * ranges, which match the token offsets.
 */
function paintEditor() {
  const { text, tokens } = state;
  const findings = state.diagnostics.map((d) => ({
    start: d.range.start,
    // A zero-width span, such as "unexpected end of input", still gets one cell.
    end: Math.max(d.range.end, d.range.start + 1),
    message: d.message,
    severity: d.severity,
  }));
  const overlaps = (m, t) => m.start < t.end && m.end > t.start;

  const nodes = tokens.map((token) => {
    const classes = [tokenClass(token)];
    const finding = findings.find((m) => overlaps(m, token));
    if (finding) classes.push(finding.severity);
    for (const mark of hoverMarks) if (overlaps(mark, token)) classes.push(mark.className);
    const className = classes.filter(Boolean).join(" ");
    if (!className) return token.text;

    const span = document.createElement("span");
    span.textContent = token.text;
    span.className = className;
    if (finding) span.title = finding.message;
    return span;
  });

  // A finding at the end of the input has no token to attach to.
  const atEnd = findings.find((m) => m.start >= text.length);
  if (atEnd) {
    const span = document.createElement("span");
    span.className = `${atEnd.severity} eof`;
    span.textContent = " ";
    nodes.push(span);
  }
  highlight.replaceChildren(...nodes, "\n");
}

/** Marks `marks` in the editor while the pointer is over `element`. */
function hoverable(element, marks) {
  element.addEventListener("mouseenter", () => {
    hoverMarks = marks;
    paintEditor();
  });
  element.addEventListener("mouseleave", () => {
    hoverMarks = [];
    paintEditor();
  });
  return element;
}

function select(range) {
  source.focus();
  source.setSelectionRange(range.start, range.end);
}

function renderDiagnostic(diagnostic) {
  const item = el("li", { className: diagnostic.severity });
  const position = el("button", { title: "Go to the problem" }, `${diagnostic.line}:${diagnostic.column}`);
  position.addEventListener("click", () => select(diagnostic.range));
  item.append(position, ` ${diagnostic.code}: ${diagnostic.message}`);
  for (const note of diagnostic.notes) {
    item.append(el("div", { className: `note ${note.level}` }, `${note.level}: ${note.message}`));
  }
  return item;
}

function renderView() {
  const render = { steps: renderSteps, ast: renderAst, cst: renderCstView, format: renderFormat }[view];
  output.replaceChildren(...render());
}

function el(tag, props = {}, ...children) {
  const element = Object.assign(document.createElement(tag), props);
  element.append(...children.filter((c) => c !== null && c !== undefined));
  return element;
}

function pre(text) {
  return el("pre", { className: "code" }, text);
}

function notice(text) {
  return el("p", { className: "notice" }, text);
}

/** Shows each step with the traverser types that enter and leave it. */
function renderSteps() {
  if (!state.steps) return [notice("Fix the syntax errors to see the step types.")];
  if (!state.steps.length) return [notice("No steps.")];

  const type = (name) => el("td", { className: name === "Unknown" ? "unknown" : "" }, name);
  const rows = state.steps.map((step) => {
    const name = el("td", { className: "name", title: "Select the step" }, `${"  ".repeat(step.depth)}${step.name}`);
    name.style.whiteSpace = "pre";
    name.addEventListener("click", () => select(step.range));
    return hoverable(el("tr", {}, name, type(step.input), type(step.output)), [{ ...step.range, className: "mark-hover" }]);
  });
  const head = el("tr", {}, el("th", {}, "step"), el("th", {}, "input"), el("th", {}, "output"));
  return [el("table", { className: "steps" }, el("thead", {}, head), el("tbody", {}, ...rows))];
}

function renderAst() {
  const toggle = el("input", { type: "checkbox", checked: showRawAst });
  toggle.addEventListener("change", () => {
    showRawAst = toggle.checked;
    renderView();
  });
  const toolbar = el("label", { className: "toolbar" }, toggle, " raw JSON");

  if (!state.ast) return [toolbar, notice("Fix the syntax errors to see the AST.")];
  if (showRawAst) return [toolbar, pre(JSON.stringify(state.ast, null, 2))];

  astNodes = [];
  return [toolbar, el("div", { className: "ast" }, astNode("Query", state.ast, "", 0))];
}

const isObject = (value) => value !== null && typeof value === "object";

/**
 * Renders one AST value. Enum variants are externally tagged
 * (`{ "Chain": {...} }`), so a single capitalized key becomes the node name.
 */
function astNode(label, value, path, depth) {
  while (isObject(value) && !Array.isArray(value)) {
    const keys = Object.keys(value);
    if (keys.length !== 1 || !/^[A-Z]/.test(keys[0])) break;
    label = label ? `${label}: ${keys[0]}` : keys[0];
    value = value[keys[0]];
  }

  if (!isObject(value)) {
    return el("div", { className: "ast-leaf" }, el("span", { className: "ast-key" }, label), ` ${JSON.stringify(value)}`);
  }

  const entries = (Array.isArray(value) ? value.map((v, i) => [String(i), v]) : Object.entries(value)).filter(
    ([key, v]) => !key.endsWith("span") && v !== null && !(Array.isArray(v) && v.length === 0),
  );

  const summary = el("summary", {}, el("span", { className: "ast-key" }, label));
  if (Array.isArray(value)) summary.append(el("span", { className: "ast-meta" }, ` [${value.length}]`));
  if (value.span) summary.append(el("span", { className: "ast-meta" }, ` ${value.span.start}..${value.span.end}`));

  const details = el("details", {}, summary, ...entries.map(([key, v]) => astNode(key, v, `${path}/${key}`, depth + 1)));
  details.open = astOpen.get(path) ?? depth < 4;
  details.addEventListener("toggle", () => astOpen.set(path, details.open));
  return withSpan(details, value.span, summary);
}

/** Links a tree node to its source span: hover marks it, a click selects it. */
function withSpan(element, span, handle) {
  if (!span) return element;
  const range = { start: state.utf16(span.start), end: state.utf16(span.end) };
  astNodes.push({ element, handle, ...range });
  hoverable(handle, [{ ...range, className: "mark-hover" }]);
  // A click on the name selects the source; the rest of a summary still toggles.
  const target = handle.querySelector(".ast-key");
  target.classList.add("selectable");
  target.addEventListener("click", (event) => {
    event.preventDefault();
    select(range);
  });
  return element;
}

/** Opens and scrolls to the smallest tree node that contains `offset`. */
function revealAstNode(offset) {
  let best = null;
  for (const node of astNodes) {
    if (node.start <= offset && offset < node.end && (!best || node.end - node.start <= best.end - best.start)) best = node;
  }
  output.querySelector(".ast-current")?.classList.remove("ast-current");
  if (!best) return;
  for (let d = best.element.parentElement?.closest("details"); d; d = d.parentElement?.closest("details")) d.open = true;
  best.handle.classList.add("ast-current");
  best.handle.scrollIntoView({ block: "nearest" });
}

function renderCstView() {
  return [pre(renderCst(state.tree))];
}

function renderCst(node, depth = 0) {
  const indent = "  ".repeat(depth);
  const line = `${indent}${node.kind}@${node.span.start}..${node.span.end}`;
  if (!("children" in node)) return `${line} ${JSON.stringify(node.text)}`;
  return [line, ...node.children.map((child) => renderCst(child, depth + 1))].join("\n");
}

function renderFormat() {
  const result = format(state.text);
  return [result.ok ? pre(result.gremlin) : notice("Fix the syntax errors to format the query.")];
}

// Last, so every module-level declaration above is set.
update();
