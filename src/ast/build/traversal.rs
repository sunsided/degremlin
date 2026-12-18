//! Conversion of queries and traversals.

use super::call::{self, Seg, segments};
use super::{Conv, Miss, invalid, memo, suggest};
use crate::ast::query::{
    RootTraversal, Statement, StatementKind, Step, Traversal, TraversalSource, TxAction,
};
use crate::ast::steps::{self, SOURCE_METHODS, SPAWN_METHODS, STEPS, TERMINAL_METHODS};
use crate::error::{GremlinError, MethodContext, Span};
use crate::syntax::ast::{self as cst, AstNode};

/// Converts one query.
///
/// # Errors
///
/// Returns the first problem of the query: an unknown method, arguments
/// that match no overload, or methods in an invalid order.
pub(super) fn statement(query: &cst::Query) -> Result<Statement, GremlinError> {
    let span = query.span();
    let (kind, rest) = if let Some(literal) = query.literal() {
        let segs: Vec<Seg> = query.literal_calls().map(|s| call::segment(&s)).collect();
        (empty_query(&literal)?, segs)
    } else {
        let chain = query
            .chain()
            .ok_or_else(|| invalid("expected a query", span))?;
        let segs = segments(&chain);
        let (kind, used) = root(&segs, span)?;
        (kind, segs.get(used..).unwrap_or_default().to_vec())
    };
    let to_string_calls = to_string_calls(&rest)?;

    Ok(Statement {
        kind,
        to_string_calls,
        span,
    })
}

/// Converts the literal of an empty query, which must be `""` or `''`.
fn empty_query(literal: &cst::Literal) -> Result<StatementKind, GremlinError> {
    let is_empty = literal
        .token()
        .is_some_and(|t| t.text() == "\"\"" || t.text() == "''");
    if is_empty {
        Ok(StatementKind::Empty)
    } else {
        Err(invalid(
            "a query must start with `g`, or be the empty query `\"\"`",
            literal.span(),
        ))
    }
}

/// Counts the `toString()` calls that end a query. Any other segment is an
/// error.
fn to_string_calls(rest: &[Seg]) -> Result<u32, GremlinError> {
    let mut count = 0_u32;
    for seg in rest {
        if !seg.is_empty_call("toString") {
            return Err(invalid(
                format!("unexpected `{}` after the end of the traversal", seg.name),
                seg.span,
            ));
        }

        count = count.saturating_add(1);
    }

    Ok(count)
}

/// Converts a query that starts with `g`. Returns the statement kind and
/// how many segments it used; the caller checks the rest.
fn root(segs: &[Seg], span: Span) -> Result<(StatementKind, usize), GremlinError> {
    let Some((first, after_g)) = segs.split_first().filter(|(g, _)| g.is_name("g")) else {
        let at = segs.first().map_or(span, |s| s.span);
        return Err(invalid(
            "a query must start with the traversal source `g`",
            at,
        ));
    };
    let (methods, method_count) = source_methods(after_g)?;
    let last_source_seg = after_g
        .get(..method_count)
        .and_then(<[Seg]>::last)
        .unwrap_or(first);
    let source = TraversalSource {
        methods,
        span: first.span.cover(last_source_seg.span),
    };
    // `used` counts `g` and its source methods; it is at most `segs.len()`.
    let used = method_count.saturating_add(1);
    let Some(next) = segs.get(used) else {
        return Ok((StatementKind::Source(source), used));
    };

    if next.is_empty_call("tx") {
        let action = tx_action(segs.get(used.saturating_add(1)), next.span)?;
        return Ok((
            StatementKind::Transaction { source, action },
            used.saturating_add(2),
        ));
    }

    let (traversal, used) = root_traversal(source, next, segs, used)?;
    Ok((StatementKind::Traversal(traversal), used))
}

/// Converts the source methods at the start of `segs`. Returns them and how
/// many segments they used.
fn source_methods(segs: &[Seg]) -> Result<(Vec<Step>, usize), GremlinError> {
    let mut methods = Vec::new();
    for seg in segs {
        match steps::find(SOURCE_METHODS, &seg.name) {
            Some(method) if seg.args.is_some() => methods.push(call::step(method, seg)?),
            _ => break,
        }
    }

    let used = methods.len();
    Ok((methods, used))
}

/// Converts the command after `tx()`.
fn tx_action(seg: Option<&Seg>, tx_span: Span) -> Result<TxAction, GremlinError> {
    let action = seg.and_then(|seg| {
        [TxAction::Begin, TxAction::Commit, TxAction::Rollback]
            .into_iter()
            .find(|a| seg.is_empty_call(a.as_str()))
    });

    action.ok_or_else(|| {
        let at = seg.map_or(tx_span, |s| s.span);
        invalid(
            "`tx()` must be followed by `begin()`, `commit()` or `rollback()`",
            at,
        )
    })
}

/// Converts the spawn method `spawn_seg` at index `start` of `segs`, the
/// steps after it and the terminal method. Stops before a `toString()` call.
/// Returns the traversal and the index of the first unused segment.
fn root_traversal(
    source: TraversalSource,
    spawn_seg: &Seg,
    segs: &[Seg],
    start: usize,
) -> Result<(RootTraversal, usize), GremlinError> {
    let spawn = match steps::find(SPAWN_METHODS, &spawn_seg.name) {
        Some(method) if spawn_seg.args.is_some() => call::step(method, spawn_seg)?,
        _ => return Err(unknown_spawn(spawn_seg)),
    };
    let mut steps_out = Vec::new();
    let mut terminal = None;
    // `used` indexes `segs` and stays at most `segs.len()`.
    let mut used = start.saturating_add(1);
    while let Some(seg) = segs.get(used) {
        if seg.is_empty_call("toString") {
            break;
        }

        used = used.saturating_add(1);
        if let Some(method) = steps::find(TERMINAL_METHODS, &seg.name) {
            terminal = Some(call::step(method, seg)?);
            break;
        }

        steps_out.push(chained_step(seg)?);
    }

    let end = used
        .checked_sub(1)
        .and_then(|i| segs.get(i))
        .map_or(spawn_seg.span, |s| s.span);
    let full_span = source.span.cover(end);

    Ok((
        RootTraversal {
            source,
            start: spawn,
            steps: steps_out,
            terminal,
            span: full_span,
        },
        used,
    ))
}

/// Returns the error for a segment after the source that is no spawn
/// method.
fn unknown_spawn(seg: &Seg) -> GremlinError {
    let candidates = SPAWN_METHODS
        .iter()
        .chain(SOURCE_METHODS)
        .map(|m| m.name)
        .chain(["tx"]);

    suggest::unknown_method(&seg.name, MethodContext::Source, seg.name_span, candidates)
}

/// Converts one step of a traversal.
fn chained_step(seg: &Seg) -> Result<Step, GremlinError> {
    match steps::find(STEPS, &seg.name) {
        Some(method) if seg.args.is_some() => call::step(method, seg),
        Some(_) => Err(invalid(
            format!("the step `{}` needs parentheses", seg.name),
            seg.span,
        )),
        None if steps::find(TERMINAL_METHODS, &seg.name).is_some() => Err(invalid(
            format!(
                "`{}()` ends a traversal and cannot be used in a nested traversal",
                seg.name
            ),
            seg.span,
        )),
        None => Err(suggest::unknown_method(
            &seg.name,
            MethodContext::Step,
            seg.name_span,
            STEPS.iter().map(|m| m.name),
        )),
    }
}

/// Converts the segments of a nested traversal: `__.out()` or `out()`.
///
/// A chain whose first call is no step does not match. Once the first step
/// is known, every problem of the traversal is an error.
pub(super) fn nested_traversal(segs: &[Seg], span: Span) -> Conv<Traversal> {
    memo::nested(span, || convert_nested(segs, span))
}

/// Converts a nested traversal without memoization.
fn convert_nested(segs: &[Seg], span: Span) -> Conv<Traversal> {
    let (anonymous_root, steps_segs) = match segs {
        [root, rest @ ..] if root.is_name("__") => (true, rest),
        _ => (false, segs),
    };
    let first = steps_segs.first().ok_or(Miss::NoMatch)?;
    let first_is_step = first.args.is_some() && steps::find(STEPS, &first.name).is_some();
    if !first_is_step && !anonymous_root {
        return Err(Miss::NoMatch);
    }

    let steps = steps_segs
        .iter()
        .map(chained_step)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Traversal {
        anonymous_root,
        steps,
        span,
    })
}

/// Converts the segments of a complete traversal used as a value, such as
/// `g.V().count().next()`. It must end with a terminal method.
pub(super) fn terminated_traversal(segs: &[Seg], span: Span) -> Conv<RootTraversal> {
    memo::terminated(span, || convert_terminated(segs, span))
}

/// Converts a traversal from `g` used as a value without memoization.
fn convert_terminated(segs: &[Seg], span: Span) -> Conv<RootTraversal> {
    let (kind, used) = root(segs, span)?;
    let StatementKind::Traversal(traversal) = kind else {
        return Err(Miss::NoMatch);
    };

    if traversal.terminal.is_none() || used != segs.len() {
        return Err(invalid(
            "a traversal from `g` used as a value must end with a terminal method such as `next()`",
            span,
        )
        .into());
    }

    Ok(traversal)
}
