//! Typed wrappers over the raw rowan CST.
//!
//! Each wrapper is a newtype over a [`SyntaxNode`] of one kind, in the style
//! of rust-analyzer. Accessors return the semantically meaningful children,
//! so that callers do not need to match raw [`SyntaxKind`]s.
//!
//! # Stability
//!
//! This API is **unstable** and may change as the CST matures.

mod nodes;

pub use nodes::*;

use crate::error::Span;
use crate::syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

/// A typed view of a CST node.
pub trait AstNode: Sized {
    /// Returns true if a node of `kind` can be viewed as `Self`.
    fn can_cast(kind: SyntaxKind) -> bool;

    /// Views `syntax` as `Self`, if its kind matches.
    fn cast(syntax: SyntaxNode) -> Option<Self>;

    /// Returns the underlying node.
    fn syntax(&self) -> &SyntaxNode;

    /// Returns the byte span of the node, trivia inside the node included.
    fn span(&self) -> Span {
        let range = self.syntax().text_range();
        Span::new(range.start().into(), range.end().into())
    }
}

/// Returns the byte span of `token`.
#[must_use]
pub fn token_span(token: &SyntaxToken) -> Span {
    let range = token.text_range();
    Span::new(range.start().into(), range.end().into())
}

/// Returns the first child node of `parent` that casts to `N`.
fn child<N: AstNode>(parent: &SyntaxNode) -> Option<N> {
    parent.children().find_map(N::cast)
}

/// Returns all child nodes of `parent` that cast to `N`.
fn children<N: AstNode>(parent: &SyntaxNode) -> impl Iterator<Item = N> + use<N> {
    parent.children().filter_map(N::cast)
}

/// Returns the first child token of `parent` of `kind`.
fn child_token(parent: &SyntaxNode, kind: SyntaxKind) -> Option<SyntaxToken> {
    parent
        .children_with_tokens()
        .filter_map(rowan::NodeOrToken::into_token)
        .find(|t| t.kind() == kind)
}
