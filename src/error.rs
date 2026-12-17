//! Error types and diagnostics for Gremlin parsing and analysis.
//!
//! [`GremlinError`] is the one diagnostic type of the crate. It carries a
//! structured [`ErrorKind`], a byte [`Span`], a [`Severity`] and optional
//! [`Note`]s. [`Diagnostics`] collects several of them.
//!
//! # Example
//!
//! ```
//! use degremlin::{parse, ErrorKind};
//!
//! let err = parse("g.V().outt()").unwrap_err();
//! assert!(matches!(err.kind(), ErrorKind::UnknownMethod { .. }));
//! ```

#[cfg(feature = "miette")]
mod miette_impl;
mod render;

pub use render::render_diagnostic;

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

/// A span of byte offsets into the original input string.
///
/// `start` and `end` are zero-based byte offsets, not character offsets.
/// The span covers the half-open range `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Span {
    /// The byte offset of the first byte.
    pub start: usize,
    /// The byte offset just after the last byte.
    pub end: usize,
}

impl Span {
    /// Creates a span that covers bytes `[start, end)`.
    #[must_use]
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Returns the smallest span that covers `self` and `other`.
    #[must_use]
    pub fn cover(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }

    /// Returns the 1-based line and column of the span start in `source`.
    ///
    /// Columns count characters, not bytes.
    #[must_use]
    pub fn line_col(&self, source: &str) -> (usize, usize) {
        let mut line = 1;
        let mut col = 1;
        for (i, ch) in source.char_indices() {
            if i >= self.start {
                break;
            }

            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }

        (line, col)
    }

    /// Returns the source line that holds the span start, and the character
    /// columns (0-based, end exclusive) of the span on that line.
    ///
    /// A span that continues past the line end is cut at the line end.
    #[must_use]
    pub fn snippet_line(&self, source: &str) -> (String, usize, usize) {
        let start = floor_char_boundary(source, self.start);
        let line_start = source
            .get(..start)
            .and_then(|s| s.rfind('\n'))
            .map_or(0, |i| i + 1);
        let line_end = source
            .get(start..)
            .and_then(|s| s.find('\n'))
            .map_or(source.len(), |i| start + i);
        let line = source.get(line_start..line_end).unwrap_or_default();
        let col_start = source
            .get(line_start..start)
            .unwrap_or_default()
            .chars()
            .count();
        let end = floor_char_boundary(source, self.end.clamp(start, line_end));
        let col_end = col_start + source.get(start..end).unwrap_or_default().chars().count();

        (line.trim_end_matches('\r').to_string(), col_start, col_end)
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

/// Returns the largest char boundary of `source` at or before `index`.
fn floor_char_boundary(source: &str, index: usize) -> usize {
    let mut index = index.min(source.len());
    while !source.is_char_boundary(index) {
        index -= 1;
    }

    index
}

/// What the parser expected at the place of an error.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Expected {
    /// A punctuation token, such as `)`.
    Symbol(&'static str),
    /// A kind of syntax, such as "a value".
    Category(&'static str),
}

impl fmt::Display for Expected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Expected::Symbol(s) => write!(f, "`{s}`"),
            Expected::Category(s) => f.write_str(s),
        }
    }
}

/// The role of the method that an [`ErrorKind::UnknownMethod`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum MethodContext {
    /// A method of the traversal source `g`, such as `withSack`, or a spawn
    /// method such as `V`.
    Source,
    /// A step of a traversal, such as `out`.
    Step,
    /// A predicate, such as `gt`.
    Predicate,
}

impl fmt::Display for MethodContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            MethodContext::Source => "traversal source method",
            MethodContext::Step => "step",
            MethodContext::Predicate => "predicate",
        })
    }
}

/// The structured category of a [`GremlinError`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty or holds only whitespace and comments.
    EmptyInput,
    /// The parser found a token that the grammar does not allow here.
    UnexpectedToken {
        /// What the grammar allows here. Sorted, without duplicates.
        expected: Vec<Expected>,
        /// The text of the token found, or `<end of input>`.
        found: String,
    },
    /// A character that starts no token.
    UnknownCharacter {
        /// The character.
        ch: char,
    },
    /// A malformed number literal, such as `1__0` or `09`.
    InvalidNumber {
        /// The literal as written.
        text: String,
    },
    /// A string literal without its closing quote.
    UnterminatedString,
    /// An escape sequence that a string literal does not allow.
    InvalidEscape {
        /// The escape as written, such as `\q`.
        escape: String,
    },
    /// The input nests deeper than the parser allows.
    NestingTooDeep {
        /// The maximum nesting depth.
        limit: usize,
    },
    /// A method name that is not known in its position.
    UnknownMethod {
        /// The name as written.
        name: String,
        /// Where the name occurs.
        context: MethodContext,
    },
    /// A known method called with arguments that match none of its overloads.
    InvalidArguments {
        /// The method name.
        method: String,
        /// The overloads of the method, as signatures such as `out(String...)`.
        overloads: Vec<String>,
    },
    /// A reserved word in a position that needs a name, such as a variable.
    ReservedWord {
        /// The reserved word.
        word: String,
    },
    /// A construct that is syntactically valid but not allowed here.
    InvalidTraversal {
        /// What is wrong.
        message: Cow<'static, str>,
    },
    /// A step receives traversers of a type that it cannot process.
    TypeMismatch {
        /// The step name.
        step: &'static str,
        /// The traverser type the step needs.
        expected: &'static str,
        /// The traverser type the step receives.
        found: &'static str,
    },
    /// A label or side-effect key that no step of the query defines.
    UnresolvedLabel {
        /// The label.
        label: String,
    },
    /// An internal error. It indicates a bug in this crate.
    Internal {
        /// A description of the problem.
        message: Cow<'static, str>,
    },
}

impl ErrorKind {
    /// Returns the stable diagnostic code of the kind, such as `E0201`.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            ErrorKind::EmptyInput => "E0001",
            ErrorKind::UnexpectedToken { .. } => "E0002",
            ErrorKind::UnknownCharacter { .. } => "E0003",
            ErrorKind::InvalidNumber { .. } => "E0004",
            ErrorKind::UnterminatedString => "E0005",
            ErrorKind::InvalidEscape { .. } => "E0006",
            ErrorKind::NestingTooDeep { .. } => "E0007",
            ErrorKind::UnknownMethod { .. } => "E0101",
            ErrorKind::InvalidArguments { .. } => "E0102",
            ErrorKind::ReservedWord { .. } => "E0103",
            ErrorKind::InvalidTraversal { .. } => "E0104",
            ErrorKind::TypeMismatch { .. } => "E0201",
            ErrorKind::UnresolvedLabel { .. } => "E0202",
            ErrorKind::Internal { .. } => "E9999",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorKind::EmptyInput => f.write_str("empty input"),
            ErrorKind::UnexpectedToken { expected, found } => {
                write!(f, "unexpected {found}")?;
                write_expected(f, expected)
            }
            ErrorKind::UnknownCharacter { ch } => write!(f, "unknown character {ch:?}"),
            ErrorKind::InvalidNumber { text } => write!(f, "invalid number literal `{text}`"),
            ErrorKind::UnterminatedString => f.write_str("unterminated string literal"),
            ErrorKind::InvalidEscape { escape } => write!(f, "invalid escape sequence `{escape}`"),
            ErrorKind::NestingTooDeep { limit } => {
                write!(f, "the query nests deeper than {limit} levels")
            }
            ErrorKind::UnknownMethod { name, context } => write!(f, "unknown {context} `{name}`"),
            ErrorKind::InvalidArguments { method, .. } => {
                write!(f, "no overload of `{method}` accepts these arguments")
            }
            ErrorKind::ReservedWord { word } => {
                write!(
                    f,
                    "`{word}` is a reserved word and cannot be used as a name"
                )
            }
            ErrorKind::InvalidTraversal { message } | ErrorKind::Internal { message } => {
                f.write_str(message)
            }
            ErrorKind::TypeMismatch {
                step,
                expected,
                found,
            } => write!(f, "`{step}` expects {expected} traversers, found {found}"),
            ErrorKind::UnresolvedLabel { label } => {
                write!(f, "no step defines the label or side-effect key `{label}`")
            }
        }
    }
}

/// Writes the `expected …` tail of an [`ErrorKind::UnexpectedToken`].
fn write_expected(f: &mut fmt::Formatter<'_>, expected: &[Expected]) -> fmt::Result {
    for (i, item) in expected.iter().enumerate() {
        let sep = match i {
            0 => ", expected ",
            _ if i + 1 == expected.len() => " or ",
            _ => ", ",
        };
        write!(f, "{sep}{item}")?;
    }

    Ok(())
}

/// How severe a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Severity {
    /// The query may still be valid, but probably does not do what the
    /// author wants.
    Warning,
    /// The query is invalid.
    Error,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Warning => "warning",
            Severity::Error => "error",
        })
    }
}

/// The role of a [`Note`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum NoteLevel {
    /// Context or background.
    Info,
    /// A suggested fix.
    Help,
}

impl fmt::Display for NoteLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NoteLevel::Info => "info",
            NoteLevel::Help => "help",
        })
    }
}

/// A note attached to a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Note {
    /// The source span the note points at, if any.
    pub span: Option<Span>,
    /// The message.
    pub message: Cow<'static, str>,
    /// The role of the note.
    pub level: NoteLevel,
}

impl Note {
    /// Creates a [`NoteLevel::Help`] note without a span.
    #[must_use]
    pub fn help(message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            span: None,
            message: message.into(),
            level: NoteLevel::Help,
        }
    }

    /// Creates a [`NoteLevel::Info`] note without a span.
    #[must_use]
    pub fn info(message: impl Into<Cow<'static, str>>) -> Self {
        Self {
            span: None,
            message: message.into(),
            level: NoteLevel::Info,
        }
    }
}

/// A diagnostic: a parse error, an invalid traversal, or an analysis finding.
///
/// The source text is stored with the error when it is known, so that the
/// [`Display`](fmt::Display) impl can show the offending line.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct GremlinError {
    /// The structured category.
    pub kind: ErrorKind,
    /// The byte span of the offending construct.
    pub span: Span,
    /// How severe the diagnostic is.
    pub severity: Severity,
    /// Notes with context and suggested fixes.
    pub notes: Vec<Note>,
    /// The source text and its label, if known. One shared pointer keeps
    /// the error small, as `Result<_, GremlinError>` is on every path.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub(crate) origin: Option<Arc<Origin>>,
}

/// The input that a diagnostic belongs to.
#[derive(Debug)]
pub(crate) struct Origin {
    /// The source text.
    pub(crate) text: Arc<str>,
    /// A label for the source, such as a file name.
    pub(crate) label: Option<Arc<str>>,
}

impl GremlinError {
    /// Creates an error of severity [`Severity::Error`] without notes.
    #[must_use]
    pub fn new(kind: ErrorKind, span: Span) -> Self {
        Self {
            kind,
            span,
            severity: Severity::Error,
            notes: Vec::new(),
            origin: None,
        }
    }

    /// Returns the error with `note` added.
    #[must_use]
    pub fn with_note(mut self, note: Note) -> Self {
        self.notes.push(note);
        self
    }

    /// Returns the error with the given severity.
    #[must_use]
    pub fn with_severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }

    /// Returns the structured category.
    #[must_use]
    pub fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    /// Returns the byte span.
    #[must_use]
    pub fn span(&self) -> Span {
        self.span
    }

    /// Returns the severity.
    #[must_use]
    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// Returns the notes.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// Returns the source label, if any.
    #[must_use]
    pub fn source_label(&self) -> Option<&str> {
        self.origin.as_ref().and_then(|o| o.label.as_deref())
    }

    /// Renders the diagnostic in the style of rustc, with the line of
    /// `source` that holds the span.
    ///
    /// # Example
    ///
    /// ```
    /// let err = degremlin::parse("g.V(").unwrap_err();
    /// assert!(err.render("g.V(").starts_with("error[E0002]"));
    /// ```
    #[must_use]
    pub fn render(&self, source: &str) -> String {
        render_diagnostic(self, source)
    }

    /// Attaches `source` and `label`. A source that the error has already
    /// stays; a label is added if the error has none.
    pub(crate) fn attach_source(&mut self, source: &Arc<str>, label: Option<&Arc<str>>) {
        let has_label = self.origin.as_ref().is_some_and(|o| o.label.is_some());
        if self.origin.is_none() || (!has_label && label.is_some()) {
            let text = self.origin.as_ref().map_or(source, |o| &o.text);
            self.origin = Some(Arc::new(Origin {
                text: Arc::clone(text),
                label: label.cloned(),
            }));
        }
    }
}

impl fmt::Display for GremlinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.origin {
            Some(origin) => f.write_str(&render_diagnostic(self, &origin.text)),
            None => write!(f, "{}[{}]: {}", self.severity, self.kind.code(), self.kind),
        }
    }
}

impl std::error::Error for GremlinError {}

/// A collection of diagnostics, in source order.
#[derive(Debug, Clone, Default)]
pub struct Diagnostics {
    /// The diagnostics.
    pub errors: Vec<GremlinError>,
}

impl Diagnostics {
    /// Returns true if there are no diagnostics.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// Returns the number of diagnostics.
    #[must_use]
    pub fn len(&self) -> usize {
        self.errors.len()
    }

    /// Iterates over the diagnostics.
    pub fn iter(&self) -> std::slice::Iter<'_, GremlinError> {
        self.errors.iter()
    }

    /// Returns true if any diagnostic has [`Severity::Error`].
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.errors.iter().any(|e| e.severity == Severity::Error)
    }
}

impl IntoIterator for Diagnostics {
    type Item = GremlinError;
    type IntoIter = std::vec::IntoIter<GremlinError>;

    fn into_iter(self) -> Self::IntoIter {
        self.errors.into_iter()
    }
}

impl<'a> IntoIterator for &'a Diagnostics {
    type Item = &'a GremlinError;
    type IntoIter = std::slice::Iter<'a, GremlinError>;

    fn into_iter(self) -> Self::IntoIter {
        self.errors.iter()
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, err) in self.errors.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }

            write!(f, "{err}")?;
        }

        Ok(())
    }
}

/// A `Result` whose error is a [`GremlinError`].
pub type Result<T> = std::result::Result<T, GremlinError>;
