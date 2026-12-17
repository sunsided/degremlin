//! Optional [`miette::Diagnostic`] implementation for [`GremlinError`].

use miette::{Diagnostic, LabeledSpan, SourceCode};

use crate::error::{GremlinError, NoteLevel, Severity};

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
        self.origin.as_ref().map(|o| &o.text as &dyn SourceCode)
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        let len = self.span.end.saturating_sub(self.span.start);
        Some(Box::new(std::iter::once(LabeledSpan::new(
            Some(self.kind.to_string()),
            self.span.start,
            len,
        ))))
    }
}
