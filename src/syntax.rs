//! Syntactic vocabulary for the Gremlin lossless CST.
//!
//! This module defines [`SyntaxKind`], the token and node kind enum of the
//! rowan CST, and [`GremlinLang`], the rowan [`Language`] that maps between
//! `SyntaxKind` and rowan's raw `u16` IDs.
//!
//! The CST is generic on purpose. Gremlin has about 190 methods, and many
//! words (`not`, `and`, `id`, `values`, `from`, …) are a step, a predicate, an
//! enum constant or a map key, depending on their position. The parser does
//! not decide this. It builds chains of names and calls, and the AST builder
//! ([`crate::ast`]) gives them a meaning from the method signature table.
//!
//! The [`ast`] sub-module has typed wrappers over the raw rowan nodes.

pub mod ast;

use rowan::Language;

/// Declares the [`SyntaxKind`] enum and [`SyntaxKind::ALL`], the table of
/// its variants in declaration order, from one list.
///
/// The table maps a raw `u16` back to its kind without `unsafe`: variants
/// have no explicit discriminants, so variant `i` has discriminant `i` and is
/// at index `i` of the table.
macro_rules! syntax_kinds {
    ($(#[$attr:meta])* $vis:vis enum $name:ident { $($(#[$vattr:meta])* $kind:ident),* $(,)? }) => {
        $(#[$attr])*
        $vis enum $name {
            $($(#[$vattr])* $kind),*
        }

        impl $name {
            /// Every kind, indexed by its `u16` discriminant.
            const ALL: &'static [$name] = &[$($name::$kind),*];
        }
    };
}

syntax_kinds! {
/// All token and node kinds of the Gremlin CST.
///
/// Token kinds are the leaves (whitespace, punctuation, literals, words).
/// Node kinds are the inner nodes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u16)]
#[expect(non_camel_case_types, reason = "rowan kinds follow the rust-analyzer naming convention")]
pub enum SyntaxKind {
    /// Spaces, tabs, line breaks and form feeds.
    WHITESPACE,
    /// A `//` comment up to the end of the line.
    COMMENT,
    /// `(`.
    L_PAREN,
    /// `)`.
    R_PAREN,
    /// `{`.
    L_BRACE,
    /// `}`.
    R_BRACE,
    /// `[`.
    L_BRACKET,
    /// `]`.
    R_BRACKET,
    /// `;`.
    SEMICOLON,
    /// `,`.
    COMMA,
    /// `.`.
    DOT,
    /// `..` of a range literal.
    DOT_DOT,
    /// `:` of a map entry or a named argument.
    COLON,
    /// An integer literal with its sign and suffix, such as `-12L`.
    INTEGER,
    /// A floating-point literal with its sign and suffix, such as `1.5e3d`,
    /// `.5` or `-Infinity`.
    FLOAT,
    /// A string literal with its quotes and an optional `s` suffix.
    STRING,
    /// A character literal: one character in quotes with a `c` suffix.
    CHAR,
    /// A word: a method name, an enum constant, a variable or a keyword.
    IDENT,
    /// A token the lexer cannot read, or a node that wraps input the parser
    /// skipped.
    ERROR,
    /// The root node: the whole input.
    SOURCE_FILE,
    /// One query of the input.
    QUERY,
    /// Names and calls joined by dots: `g.V().out('x')`, `T.id`, `P.gt(1)`.
    CHAIN,
    /// A word without arguments inside a chain.
    NAME,
    /// A word with an argument list inside a chain.
    CALL,
    /// The parenthesized arguments of a call.
    ARG_LIST,
    /// A `key: value` argument of a strategy.
    NAMED_ARG,
    /// A number, string or character literal.
    LITERAL,
    /// A list literal: `[a, b]`.
    LIST,
    /// A set literal: `{a, b}`.
    SET,
    /// A map literal: `[k: v]` or `[:]`.
    MAP,
    /// One `key: value` entry of a map literal.
    MAP_ENTRY,
    /// A range literal: `1..5`.
    RANGE,
    /// A value in parentheses, used for map keys such as `(T.id)`.
    PAREN,
    /// A strategy created with `new`: `new ReadOnlyStrategy()`.
    NEW_EXPR,
}
}

impl SyntaxKind {
    /// Returns true for whitespace and comments.
    #[must_use]
    pub fn is_trivia(self) -> bool {
        matches!(self, SyntaxKind::WHITESPACE | SyntaxKind::COMMENT)
    }
}

impl From<SyntaxKind> for rowan::SyntaxKind {
    #[expect(
        clippy::as_conversions,
        reason = "SyntaxKind is repr(u16) without explicit discriminants, so the cast is exact"
    )]
    fn from(kind: SyntaxKind) -> Self {
        Self(kind as u16)
    }
}

/// The rowan [`Language`] of the Gremlin CST.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GremlinLang {}

impl Language for GremlinLang {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> Self::Kind {
        SyntaxKind::ALL
            .get(usize::from(raw.0))
            .copied()
            .unwrap_or(SyntaxKind::ERROR)
    }

    fn kind_to_raw(kind: Self::Kind) -> rowan::SyntaxKind {
        kind.into()
    }
}

/// A node of the Gremlin CST.
pub type SyntaxNode = rowan::SyntaxNode<GremlinLang>;
/// A token of the Gremlin CST.
pub type SyntaxToken = rowan::SyntaxToken<GremlinLang>;
/// A node or a token of the Gremlin CST.
pub type SyntaxElement = rowan::SyntaxElement<GremlinLang>;
/// An iterator over the child nodes of a node.
pub type SyntaxNodeChildren = rowan::SyntaxNodeChildren<GremlinLang>;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind survives the round trip through its raw value.
    #[test]
    fn raw_round_trip() {
        for &kind in SyntaxKind::ALL {
            assert_eq!(GremlinLang::kind_from_raw(kind.into()), kind);
        }
    }
}
