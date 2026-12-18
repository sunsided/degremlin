//! WebAssembly bindings for the [`degremlin`] Gremlin parser.
//!
//! The functions never throw for invalid Gremlin. Each call returns a plain
//! JavaScript object with an `ok` flag, so callers branch on it instead of
//! `try`/`catch`. Only programming errors, such as a non-string argument,
//! throw.
//!
//! Spans in the AST and CST are byte offsets into the UTF-8 source, as in the
//! Rust API. Diagnostics and steps also carry UTF-16 offsets, which
//! `String.prototype.slice` expects, and diagnostics carry 1-based line and
//! column positions.

#![forbid(unsafe_code)]

use degremlin::ast::ToGremlin;
use degremlin::hir::HirTraversal;
use degremlin::syntax::{SyntaxElement, SyntaxNode};
use degremlin::{GremlinError, Query};
use serde::Serialize;
use wasm_bindgen::prelude::*;

/// The TypeScript types of the values that the functions return.
#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &'static str = r#"
/** A half-open `[start, end)` range of offsets. */
export interface Span {
  start: number;
  end: number;
}

export interface Note {
  level: "info" | "help";
  message: string;
  /** Byte offsets into the UTF-8 source, if the note points at code. */
  span: Span | null;
}

export interface Diagnostic {
  /** The error code, such as `"E0201"`. */
  code: string;
  severity: "error" | "warning";
  /** One-line description of the problem. */
  message: string;
  /** Byte offsets into the UTF-8 source. */
  span: Span;
  /** UTF-16 offsets, usable with `source.slice(start, end)`. */
  range: Span;
  /** 1-based line of `span.start`. */
  line: number;
  /** 1-based column, in characters, of `span.start`. */
  column: number;
  notes: Note[];
  /** Multi-line report with a source excerpt. */
  rendered: string;
}

export type Result<T> =
  | ({ ok: true } & T)
  | { ok: false; errors: Diagnostic[] };

export interface ParseOutput {
  /** The typed AST, serialized from `degremlin::Query`. */
  ast: unknown;
}

export interface FormatOutput {
  /** The canonical text: one query per line. */
  gremlin: string;
}

export interface Step {
  name: string;
  /** Type of the traversers that enter the step, such as `"Vertex"`. */
  input: string;
  /** Type of the traversers that leave the step. */
  output: string;
  /** 0 for a step of a root traversal, 1 inside a nested traversal, and so on. */
  depth: number;
  /** UTF-16 offsets of the step call. */
  range: Span;
}

export interface AnalyzeOutput {
  /** Type errors and label warnings. They do not make `ok` false. */
  diagnostics: Diagnostic[];
  /** Every step in source order, nested traversals included. */
  steps: Step[];
}

export interface CstNode {
  kind: string;
  span: Span;
  children: CstElement[];
}

export interface CstToken {
  kind: string;
  span: Span;
  text: string;
}

export type CstElement = CstNode | CstToken;

export interface CstOutput {
  /** The lossless syntax tree. It is present also when `errors` is not empty. */
  tree: CstNode;
  errors: Diagnostic[];
}
"#;

/// A half-open range of offsets, in bytes or UTF-16 code units.
#[derive(Serialize)]
struct Span {
    /// The first offset in the range.
    start: usize,
    /// The offset after the range.
    end: usize,
}

impl From<degremlin::Span> for Span {
    fn from(span: degremlin::Span) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}

impl From<rowan::TextRange> for Span {
    fn from(range: rowan::TextRange) -> Self {
        Self {
            start: range.start().into(),
            end: range.end().into(),
        }
    }
}

/// A note of a [`Diagnostic`].
#[derive(Serialize)]
struct Note {
    /// `info` or `help`.
    level: String,
    /// The note text.
    message: String,
    /// Byte offsets of the code the note points at, if any.
    span: Option<Span>,
}

/// An error or warning, in the shape that the TypeScript `Diagnostic` gives.
#[derive(Serialize)]
struct Diagnostic {
    /// The error code, such as `E0201`.
    code: &'static str,
    /// `error` or `warning`.
    severity: String,
    /// The one-line message.
    message: String,
    /// Byte offsets into the UTF-8 source.
    span: Span,
    /// UTF-16 offsets into the source.
    range: Span,
    /// The 1-based line of the span start.
    line: usize,
    /// The 1-based column, in characters, of the span start.
    column: usize,
    /// The notes, in order.
    notes: Vec<Note>,
    /// The rustc-style report with a source excerpt.
    rendered: String,
}

impl Diagnostic {
    /// Converts `error` and computes its positions in `source`.
    fn new(error: &GremlinError, source: &str) -> Self {
        let span = error.span();
        let (line, column) = span.line_col(source);

        Self {
            code: error.kind().code(),
            severity: error.severity().to_string(),
            message: error.kind().to_string(),
            range: utf16_span(source, span),
            span: span.into(),
            line,
            column,
            notes: error
                .notes()
                .iter()
                .map(|note| Note {
                    level: note.level.to_string(),
                    message: note.message.to_string(),
                    span: note.span.map(Span::from),
                })
                .collect(),
            rendered: error.render(source),
        }
    }
}

/// Converts the byte offset `offset` into a UTF-16 offset in `source`.
///
/// An offset inside a character counts as the start of that character. An
/// offset past the end counts as the end.
fn utf16_offset(source: &str, offset: usize) -> usize {
    source
        .char_indices()
        .take_while(|&(index, c)| index.saturating_add(c.len_utf8()) <= offset)
        .map(|(_, c)| c.len_utf16())
        .sum()
}

/// Converts a byte span into a UTF-16 span in `source`.
fn utf16_span(source: &str, span: degremlin::Span) -> Span {
    Span {
        start: utf16_offset(source, span.start),
        end: utf16_offset(source, span.end),
    }
}

/// Converts every error into a [`Diagnostic`].
fn diagnostics<'a>(
    errors: impl IntoIterator<Item = &'a GremlinError>,
    source: &str,
) -> Vec<Diagnostic> {
    errors
        .into_iter()
        .map(|error| Diagnostic::new(error, source))
        .collect()
}

/// A result in the shape that the TypeScript `Result<T>` gives.
#[derive(Serialize)]
#[serde(untagged)]
enum Outcome<T> {
    /// The call worked; the fields of `value` sit next to `ok`.
    Ok {
        /// Always `true`.
        ok: bool,
        /// The output of the call.
        #[serde(flatten)]
        value: T,
    },
    /// The input has errors.
    Err {
        /// Always `false`.
        ok: bool,
        /// The errors, in source order.
        errors: Vec<Diagnostic>,
    },
}

impl<T> Outcome<T> {
    /// Returns a successful outcome.
    fn ok(value: T) -> Self {
        Outcome::Ok { ok: true, value }
    }

    /// Returns a failed outcome.
    fn err(errors: Vec<Diagnostic>) -> Self {
        Outcome::Err { ok: false, errors }
    }
}

/// Serializes `value` for JavaScript.
///
/// If serialization fails, the caller gets an `{ ok: false, errors }` object,
/// not an exception.
fn to_js<T: Serialize>(value: &T) -> Result<JsValue, JsError> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();

    value.serialize(&serializer).or_else(|error| {
        let message = format!("cannot convert the result to JavaScript: {error}");
        let diagnostic = Diagnostic {
            code: "E0000",
            severity: String::from("error"),
            rendered: message.clone(),
            message,
            span: Span { start: 0, end: 0 },
            range: Span { start: 0, end: 0 },
            line: 1,
            column: 1,
            notes: Vec::new(),
        };

        Ok(Outcome::<()>::err(vec![diagnostic]).serialize(&serializer)?)
    })
}

/// Parses `source` with error recovery: on failure, every syntax error.
fn parse_recovering(source: &str) -> Result<Query, Vec<Diagnostic>> {
    match degremlin::parse_all(source) {
        (Some(query), errors) if errors.is_empty() => Ok(query),
        (_, errors) => Err(diagnostics(&errors, source)),
    }
}

/// Parses Gremlin into the typed AST.
///
/// A failed result lists every syntax error, not only the first one.
///
/// # Errors
///
/// Throws only if the result cannot become a JavaScript value.
#[wasm_bindgen(unchecked_return_type = "Result<ParseOutput>")]
pub fn parse(source: &str) -> Result<JsValue, JsError> {
    /// The output of [`parse`].
    #[derive(Serialize)]
    struct ParseOutput {
        /// The typed AST.
        ast: Query,
    }

    to_js(&match parse_recovering(source) {
        Ok(ast) => Outcome::ok(ParseOutput { ast }),
        Err(errors) => Outcome::err(errors),
    })
}

/// Prints a query list in canonical form: one query per line, normal
/// whitespace, double-quoted strings. Comments do not stay.
///
/// # Errors
///
/// Throws only if the result cannot become a JavaScript value.
#[wasm_bindgen(unchecked_return_type = "Result<FormatOutput>")]
pub fn format(source: &str) -> Result<JsValue, JsError> {
    /// The output of [`format`].
    #[derive(Serialize)]
    struct FormatOutput {
        /// The canonical text.
        gremlin: String,
    }

    to_js(&match parse_recovering(source) {
        Ok(query) => Outcome::ok(FormatOutput {
            gremlin: query.to_gremlin(),
        }),
        Err(errors) => Outcome::err(errors),
    })
}

/// A step and its traverser types, in the shape of the TypeScript `Step`.
#[derive(Serialize)]
struct Step {
    /// The step name.
    name: &'static str,
    /// The type of the traversers that enter the step.
    input: String,
    /// The type of the traversers that leave the step.
    output: String,
    /// The number of nested traversals around the step.
    depth: usize,
    /// The UTF-16 offsets of the step call.
    range: Span,
}

/// Appends the steps of `traversal` and of its nested traversals to `steps`,
/// in source order.
///
/// The recursion depth is at most the parser's nesting limit, because each
/// nested traversal is one level of nesting in the source.
fn collect_steps(traversal: &HirTraversal<'_>, depth: usize, source: &str, steps: &mut Vec<Step>) {
    for step in &traversal.steps {
        steps.push(Step {
            name: step.name,
            input: step.input.to_string(),
            output: step.output.to_string(),
            depth,
            range: utf16_span(source, step.span),
        });

        let modulator_children = step.modulators.iter().flat_map(|m| &m.children);
        for child in step.children.iter().chain(modulator_children) {
            collect_steps(child, depth.saturating_add(1), source, steps);
        }
    }
}

/// Analyzes a query list: infers traverser types and checks labels.
///
/// The result is `ok` when the input parses. Type errors and label warnings
/// are then in `diagnostics`.
///
/// # Errors
///
/// Throws only if the result cannot become a JavaScript value.
#[wasm_bindgen(unchecked_return_type = "Result<AnalyzeOutput>")]
pub fn analyze(source: &str) -> Result<JsValue, JsError> {
    /// The output of [`analyze`].
    #[derive(Serialize)]
    struct AnalyzeOutput {
        /// Type errors and label warnings.
        diagnostics: Vec<Diagnostic>,
        /// Every step, in source order.
        steps: Vec<Step>,
    }

    let query = match parse_recovering(source) {
        Ok(query) => query,
        Err(errors) => return to_js(&Outcome::<()>::err(errors)),
    };
    let hir = degremlin::hir::lower(&query);

    let mut steps = Vec::new();
    for traversal in hir.statements.iter().filter_map(|s| s.traversal.as_ref()) {
        collect_steps(traversal, 0, source, &mut steps);
    }

    to_js(&Outcome::ok(AnalyzeOutput {
        diagnostics: diagnostics(&hir.diagnostics, source),
        steps,
    }))
}

/// A CST node or token, in the shape of the TypeScript `CstElement`.
#[derive(Serialize)]
#[serde(untagged)]
enum CstElement {
    /// An inner node.
    Node {
        /// The syntax kind, such as `CALL`.
        kind: String,
        /// Byte offsets of the node.
        span: Span,
        /// The child nodes and tokens, in source order.
        children: Vec<CstElement>,
    },
    /// A token.
    Token {
        /// The syntax kind, such as `IDENT`.
        kind: String,
        /// Byte offsets of the token.
        span: Span,
        /// The token text.
        text: String,
    },
}

/// Converts a CST node and its subtree.
///
/// The recursion depth is bounded: the parser stops at its nesting limit.
fn cst_node(node: &SyntaxNode) -> CstElement {
    CstElement::Node {
        kind: format!("{:?}", node.kind()),
        span: node.text_range().into(),
        children: node
            .children_with_tokens()
            .map(|child| match child {
                SyntaxElement::Node(node) => cst_node(&node),
                SyntaxElement::Token(token) => CstElement::Token {
                    kind: format!("{:?}", token.kind()),
                    span: token.text_range().into(),
                    text: token.text().to_string(),
                },
            })
            .collect(),
    }
}

/// Parses Gremlin into the lossless CST, with every token, whitespace and
/// comments included.
///
/// This always returns a tree. `errors` lists the syntax errors.
///
/// # Errors
///
/// Throws only if the result cannot become a JavaScript value.
#[wasm_bindgen(unchecked_return_type = "CstOutput")]
pub fn cst(source: &str) -> Result<JsValue, JsError> {
    /// The output of [`cst`].
    #[derive(Serialize)]
    struct CstOutput {
        /// The root node.
        tree: CstElement,
        /// The syntax errors.
        errors: Vec<Diagnostic>,
    }

    let parse = degremlin::parse_cst(source);
    to_js(&CstOutput {
        tree: cst_node(&parse.tree),
        errors: diagnostics(&parse.errors, source),
    })
}

/// Returns the version of the bindings. It is the same as the version of the
/// degremlin crate.
#[wasm_bindgen]
#[must_use]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Unit tests for the offset conversion.
#[cfg(test)]
mod tests {
    use super::utf16_offset;

    /// Checks offsets before, inside and after multi-byte characters.
    #[test]
    fn utf16_offsets_count_code_units() {
        let source = "g.V('ä😀')";

        assert_eq!(utf16_offset(source, 5), 5);
        assert_eq!(utf16_offset(source, 6), 5);
        assert_eq!(utf16_offset(source, 7), 6);
        assert_eq!(utf16_offset(source, 11), 8);
        assert_eq!(utf16_offset(source, 99), 10);
    }
}
