//! Chain segments and overload matching.

use super::value::convert;
use super::{Conv, Miss, suggest};
use crate::ast::query::Step;
use crate::ast::steps::{self, Kind, Method, Param};
use crate::ast::value::Value;
use crate::error::{ErrorKind, GremlinError, MethodContext, Note, Span};
use crate::syntax::ast::{self as cst, token_span};

/// One segment of a CST chain, with its name text.
#[derive(Debug, Clone)]
pub(super) struct Seg {
    /// The word of the segment.
    pub name: String,
    /// The span of the word.
    pub name_span: Span,
    /// The span of the whole segment.
    pub span: Span,
    /// The arguments, or `None` if the segment is a name without
    /// parentheses.
    pub args: Option<Vec<cst::Arg>>,
}

impl Seg {
    /// Returns true if the segment is a name without arguments spelled
    /// `word`.
    pub fn is_name(&self, word: &str) -> bool {
        self.args.is_none() && self.name == word
    }

    /// Returns true if the segment is a call without arguments named `word`.
    pub fn is_empty_call(&self, word: &str) -> bool {
        self.name == word && self.args.as_ref().is_some_and(Vec::is_empty)
    }
}

/// Returns the segments of `chain`.
pub(super) fn segments(chain: &cst::Chain) -> Vec<Seg> {
    chain.segments().map(|s| segment(&s)).collect()
}

/// Converts one CST segment.
pub(super) fn segment(seg: &cst::Segment) -> Seg {
    let ident = seg.ident();
    let span = seg.syntax().text_range();
    let span = Span::new(span.start().into(), span.end().into());

    Seg {
        name: ident
            .as_ref()
            .map(|t| t.text().to_string())
            .unwrap_or_default(),
        name_span: ident.as_ref().map_or(span, token_span),
        span,
        args: seg.arg_list().map(|list| list.args().collect()),
    }
}

/// Converts a call segment to a [`Step`] of `method`, choosing the first
/// overload that accepts the arguments.
///
/// # Errors
///
/// Returns the most specific error when no overload accepts the arguments:
/// the error of the overload that got furthest, if it found a real problem,
/// or else [`ErrorKind::InvalidArguments`].
pub(super) fn step(method: &'static Method, seg: &Seg) -> Result<Step, GremlinError> {
    let (args, overload) = match_overloads(method.name, method.overloads, seg)?;

    Ok(Step {
        name: method.name,
        name_span: seg.name_span,
        args,
        overload,
        span: seg.span,
    })
}

/// Matches the arguments of `seg` against `overloads`. Returns the typed
/// arguments and the index of the overload that matched.
///
/// # Errors
///
/// See [`step`].
pub(super) fn match_overloads(
    name: &'static str,
    overloads: &[&[Param]],
    seg: &Seg,
) -> Result<(Vec<Value>, usize), GremlinError> {
    let no_args = Vec::new();
    let args = seg.args.as_ref().unwrap_or(&no_args);
    let mut best: Option<(usize, Miss)> = None;
    for (index, params) in overloads.iter().enumerate() {
        match match_overload(params, args) {
            Ok(values) => return Ok((values, index)),
            Err((matched, miss)) => {
                if is_better(best.as_ref(), matched, &miss) {
                    best = Some((matched, miss));
                }
            }
        }
    }

    if let Some((_, Miss::Error(err))) = best {
        return Err(*err);
    }

    if let Some(err) = args.iter().find_map(unknown_name_in) {
        return Err(err);
    }

    let signatures = steps::signatures(name, overloads);
    let listed = signatures.join(", ");
    let mut err = GremlinError::new(
        ErrorKind::InvalidArguments {
            method: name.to_string(),
            overloads: signatures,
        },
        seg.span,
    );
    if let Some(var) = args.iter().find_map(variable_name) {
        err.notes.push(Note::help(format!(
            "`{var}` is a variable; `{name}` accepts no variable in this position"
        )));
    }

    err.notes
        .push(Note::info(format!("the overloads are: {listed}")));

    Err(err)
}

/// Returns the name of `arg` if it is a single word that could be a
/// variable.
fn variable_name(arg: &cst::Arg) -> Option<String> {
    let cst::Arg::Value(cst::Value::Chain(chain)) = arg else {
        return None;
    };
    match segments(chain).as_slice() {
        [seg] if seg.args.is_none() && !crate::ast::keywords::is_keyword(&seg.name) => {
            Some(seg.name.clone())
        }
        _ => None,
    }
}

/// Returns true if a failed attempt that matched `matched` arguments and
/// then failed with `miss` explains the failure better than `best`. More
/// matched arguments win; on a tie, a specific error wins over a plain
/// mismatch.
fn is_better(best: Option<&(usize, Miss)>, matched: usize, miss: &Miss) -> bool {
    match best {
        None => true,
        Some((best_matched, best_miss)) => {
            matched > *best_matched
                || (matched == *best_matched
                    && matches!(miss, Miss::Error(_))
                    && matches!(best_miss, Miss::NoMatch))
        }
    }
}

/// Matches `args` against one overload. On failure returns how many
/// arguments converted before the failure, and why it failed.
fn match_overload(params: &[Param], args: &[cst::Arg]) -> Result<Vec<Value>, (usize, Miss)> {
    if !arity_fits(params, args.len()) {
        return Err((0, Miss::NoMatch));
    }

    let mut values = Vec::with_capacity(args.len());
    for (i, arg) in args.iter().enumerate() {
        let kind = param_kind(params, i);
        let cst::Arg::Value(node) = arg else {
            return Err((i, Miss::NoMatch));
        };
        match convert(kind, node) {
            Ok(value) => values.push(value),
            Err(miss) => return Err((i, miss)),
        }
    }

    Ok(values)
}

/// Returns true if `count` arguments fit `params`.
fn arity_fits(params: &[Param], count: usize) -> bool {
    match params.last() {
        // `Many` accepts zero arguments, so the count may be one short of the list.
        Some(Param::Many(_)) => count.saturating_add(1) >= params.len(),
        _ => count == params.len(),
    }
}

/// Returns the kind of the `index`-th argument. The caller has checked the
/// arity, so a later index falls on the repeated last parameter.
fn param_kind(params: &[Param], index: usize) -> Kind {
    match params.get(index).or_else(|| params.last()) {
        Some(Param::One(kind) | Param::Many(kind)) => *kind,
        // Unreachable after the arity check; `Lit` accepts the widest range
        // of values, so the result stays sensible.
        None => Kind::Lit,
    }
}

/// Converts a value that must be a single argument of `kind`, as in the
/// arguments of `and(…)` on a predicate.
pub(super) fn single_arg(kind: Kind, seg: &Seg) -> Conv<Value> {
    match seg.args.as_deref() {
        Some([cst::Arg::Value(node)]) => convert(kind, node),
        _ => Err(Miss::NoMatch),
    }
}

/// Returns an [`ErrorKind::UnknownMethod`] error for the first call in `arg`
/// whose name is no method, predicate, enum class or literal function. Used
/// to explain why no overload matched.
fn unknown_name_in(arg: &cst::Arg) -> Option<GremlinError> {
    let cst::Arg::Value(cst::Value::Chain(chain)) = arg else {
        return None;
    };
    let segs = segments(chain);
    let first = segs
        .iter()
        .find(|s| !matches!(s.name.as_str(), "__" | "g"))?;
    if first.args.is_none() || is_known_name(&first.name) {
        return None;
    }

    Some(suggest::unknown_method(
        &first.name,
        MethodContext::Step,
        first.name_span,
        steps::all_names(),
    ))
}

/// Returns true if `name` is any method or predicate, or a literal function
/// such as `datetime`.
fn is_known_name(name: &str) -> bool {
    steps::all_names().any(|n| n == name) || super::value::is_literal_function(name)
}
