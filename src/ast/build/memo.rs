//! Memoized conversion of nested traversals.
//!
//! The overload matcher tries the overloads of a call in order, and several
//! of them can convert the same argument, for example as a generic literal
//! and as a traversal. Without memoization, a traversal nested `d` levels
//! deep converts once per overload at each level, which is exponential in
//! `d`. With it, each traversal converts once, and each retry costs a clone.

use std::cell::RefCell;
use std::collections::HashMap;

use super::Conv;
use crate::ast::query::{RootTraversal, Traversal};
use crate::error::Span;

thread_local! {
    /// The nested traversals of the current [`Session`], by span. A span
    /// identifies one chain node of the CST.
    static NESTED: RefCell<HashMap<Span, Conv<Traversal>>> = RefCell::new(HashMap::new());

    /// The traversals from `g` used as values in the current [`Session`],
    /// by span.
    static TERMINATED: RefCell<HashMap<Span, Conv<RootTraversal>>> = RefCell::new(HashMap::new());
}

/// Scopes the memo tables to one call of [`super::build`]. The tables are
/// per thread, and `build` does not call itself, so one session per thread
/// is active at a time. The tables are empty before and after it.
pub(super) struct Session;

impl Session {
    /// Starts a session with empty tables.
    pub(super) fn start() -> Self {
        clear();
        Session
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        clear();
    }
}

/// Empties both tables.
fn clear() {
    NESTED.with_borrow_mut(HashMap::clear);
    TERMINATED.with_borrow_mut(HashMap::clear);
}

/// Returns the memoized conversion of the nested traversal at `span`, or
/// runs `convert` and memoizes its result.
pub(super) fn nested(span: Span, convert: impl FnOnce() -> Conv<Traversal>) -> Conv<Traversal> {
    if let Some(hit) = NESTED.with_borrow(|table| table.get(&span).cloned()) {
        return hit;
    }

    let result = convert();
    NESTED.with_borrow_mut(|table| table.insert(span, result.clone()));
    result
}

/// Returns the memoized conversion of the traversal from `g` at `span`, or
/// runs `convert` and memoizes its result.
pub(super) fn terminated(
    span: Span,
    convert: impl FnOnce() -> Conv<RootTraversal>,
) -> Conv<RootTraversal> {
    if let Some(hit) = TERMINATED.with_borrow(|table| table.get(&span).cloned()) {
        return hit;
    }

    let result = convert();
    TERMINATED.with_borrow_mut(|table| table.insert(span, result.clone()));
    result
}
