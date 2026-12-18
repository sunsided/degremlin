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
///
/// The table holds doubled costs, so a case slip can cost 1 and every other
/// edit 2. It keeps one row of `b.len() + 1` cells and builds the next row
/// from it. Saturating additions keep the costs exact up to `usize::MAX / 2`
/// characters.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).map(|j| j.saturating_mul(2)).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut left = i.saturating_add(1).saturating_mul(2);
        let mut cur = Vec::with_capacity(prev.len());
        cur.push(left);
        for ((cb, diagonal), up) in b.iter().zip(&prev).zip(prev.iter().skip(1)) {
            left = diagonal
                .saturating_add(substitution_cost(ca, *cb))
                .min(up.saturating_add(2))
                .min(left.saturating_add(2));
            cur.push(left);
        }

        prev = cur;
    }

    prev.last().map_or(0, |doubled| doubled / 2)
}

/// Returns the doubled cost to replace `a` by `b`: 0 for the same character,
/// 1 for a case slip, which is likelier than another letter, and 2 otherwise.
fn substitution_cost(a: char, b: char) -> usize {
    if a == b {
        0
    } else if a.eq_ignore_ascii_case(&b) {
        1
    } else {
        2
    }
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
