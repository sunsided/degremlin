//! Spelling suggestions for unknown names.

use crate::error::{ErrorKind, GremlinError, MethodContext, Note, Span};

/// The largest edit distance that still counts as a likely typo.
const MAX_DISTANCE: usize = 2;

/// Returns the candidate closest to `name`, if it is a likely typo.
///
/// Ties go to the first candidate. A candidate equal to `name` is ignored.
#[must_use]
pub(crate) fn closest<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    candidates
        .into_iter()
        .filter(|c| *c != name)
        .map(|c| (distance(name, c), c))
        .filter(|(d, _)| *d <= MAX_DISTANCE)
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

/// Returns the Levenshtein distance between `a` and `b`, ignoring ASCII
/// case differences at half cost (rounded down).
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).map(|j| j * 2).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = (i + 1) * 2;
        for (j, cb) in b.iter().enumerate() {
            let substitution = if ca == cb {
                0
            } else if ca.eq_ignore_ascii_case(cb) {
                // A case slip is likelier than another letter.
                1
            } else {
                2
            };
            cur[j + 1] = (prev[j] + substitution)
                .min(prev[j + 1] + 2)
                .min(cur[j] + 2);
        }

        std::mem::swap(&mut prev, &mut cur);
    }

    prev[b.len()] / 2
}

/// Creates an [`ErrorKind::UnknownMethod`] error, with a suggestion from
/// `candidates` when one is close.
#[must_use]
pub(crate) fn unknown_method<'a>(
    name: &str,
    context: MethodContext,
    span: Span,
    candidates: impl IntoIterator<Item = &'a str>,
) -> GremlinError {
    let mut err = GremlinError::new(
        ErrorKind::UnknownMethod {
            name: name.to_string(),
            context,
        },
        span,
    );
    if let Some(best) = closest(name, candidates) {
        err.notes
            .push(Note::help(format!("did you mean `{best}`?")));
    }

    err
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions() {
        let names = ["out", "outE", "outV", "hasLabel"];
        assert_eq!(closest("outt", names), Some("out"));
        assert_eq!(closest("haslabel", names), Some("hasLabel"));
        assert_eq!(closest("xyzzy", names), None);
        assert_eq!(closest("preson", ["person"]), Some("person"));
    }
}
