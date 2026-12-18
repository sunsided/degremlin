//! Optional [`miette::Diagnostic`] implementation for [`GremlinError`].

use miette::{Diagnostic, LabeledSpan, MietteError, SourceCode, SourceSpan, SpanContents};

use crate::error::{GremlinError, NoteLevel, Origin, Severity, Span};

/// The source name that miette shows when the error has no label.
const DEFAULT_LABEL: &str = "query";

/// Gives miette the source text under its label, as [`miette::NamedSource`] does.
impl SourceCode for Origin {
    fn read_span<'a>(
        &'a self,
        span: &SourceSpan,
        context_lines_before: usize,
        context_lines_after: usize,
    ) -> Result<Box<dyn SpanContents<'a> + 'a>, MietteError> {
        let contents = self
            .text
            .read_span(span, context_lines_before, context_lines_after)?;
        let name = self.label.as_deref().unwrap_or(DEFAULT_LABEL);

        Ok(Box::new(miette::MietteSpanContents::new_named(
            name.to_owned(),
            contents.data(),
            *contents.span(),
            contents.line(),
            contents.column(),
            contents.line_count(),
        )))
    }
}

/// Converts a [`Span`] to a miette label with an optional message.
fn label(message: Option<String>, span: Span) -> LabeledSpan {
    LabeledSpan::new(message, span.start, span.end.saturating_sub(span.start))
}

impl Diagnostic for GremlinError {
    fn code<'a>(&'a self) -> Option<Box<dyn std::fmt::Display + 'a>> {
        Some(Box::new(self.kind.code()))
    }

    fn severity(&self) -> Option<miette::Severity> {
        Some(match self.severity {
            Severity::Warning => miette::Severity::Warning,
            Severity::Error => miette::Severity::Error,
        })
    }

    fn help<'a>(&'a self) -> Option<Box<dyn std::fmt::Display + 'a>> {
        let help: Vec<&str> = self
            .notes
            .iter()
            .filter(|n| n.level == NoteLevel::Help)
            .map(|n| n.message.as_ref())
            .collect();
        if help.is_empty() {
            None
        } else {
            Some(Box::new(help.join("\n")))
        }
    }

    fn source_code(&self) -> Option<&dyn SourceCode> {
        self.origin.as_deref().map(|origin| {
            let code: &dyn SourceCode = origin;
            code
        })
    }

    /// Labels the main span with the error message, and each note that has
    /// a span with the note message.
    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        let main = std::iter::once(label(Some(self.kind.to_string()), self.span));
        let notes = self
            .notes
            .iter()
            .filter_map(|n| n.span.map(|span| label(Some(n.message.to_string()), span)));

        Some(Box::new(main.chain(notes)))
    }
}
