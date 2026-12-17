//! Renders diagnostics in the style of rustc.

use std::fmt::Write as _;

use crate::error::GremlinError;

/// Renders `err` as an annotated diagnostic over `source`.
///
/// The output has the message with severity and code, the location, the
/// source line with a caret underline, and the notes:
///
/// ```text
/// error[E0201]: `out` expects Vertex traversers, found Edge
///   --> query:1:21
///    |
///  1 | g.V().outE('KNOWS').out('LIKES')
///    |                     ^^^
///    = help: insert `.inV()` before `.out(…)`
/// ```
#[must_use]
pub fn render_diagnostic(err: &GremlinError, source: &str) -> String {
    let mut out = String::new();
    let label = err.source_label().unwrap_or("query");
    let (line, col) = err.span.line_col(source);
    let (line_text, col_start, col_end) = err.span.snippet_line(source);
    let gutter = " ".repeat(line.to_string().len());

    // Writing to a `String` cannot fail.
    let _ = writeln!(out, "{}[{}]: {}", err.severity, err.kind.code(), err.kind);
    let _ = writeln!(out, "{gutter}--> {label}:{line}:{col}");
    let _ = writeln!(out, "{gutter} |");
    let _ = writeln!(out, "{line} | {line_text}");
    let _ = writeln!(out, "{gutter} | {}", underline(col_start, col_end));
    for note in &err.notes {
        let _ = writeln!(out, "{gutter} = {}: {}", note.level, note.message);
    }

    out
}

/// Returns `start` spaces and then at least one `^` up to `end`.
fn underline(start: usize, end: usize) -> String {
    let len = end.saturating_sub(start).max(1);
    format!("{}{}", " ".repeat(start), "^".repeat(len))
}
