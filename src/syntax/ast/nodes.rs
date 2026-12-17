//! The typed CST node wrappers.

use super::{AstNode, child, child_token, children};
use crate::syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

/// Declares a newtype wrapper over a node of one [`SyntaxKind`].
macro_rules! ast_node {
    ($(#[$attr:meta])* $name:ident, $kind:ident) => {
        $(#[$attr])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub struct $name(SyntaxNode);

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                kind == SyntaxKind::$kind
            }

            fn cast(syntax: SyntaxNode) -> Option<Self> {
                Self::can_cast(syntax.kind()).then_some(Self(syntax))
            }

            fn syntax(&self) -> &SyntaxNode {
                &self.0
            }
        }
    };
}

ast_node!(
    /// The root of the CST: the whole input.
    SourceFile,
    SOURCE_FILE
);
ast_node!(
    /// One query of the input.
    Query,
    QUERY
);
ast_node!(
    /// Names and calls joined by dots, such as `g.V().out('x')` or `T.id`.
    Chain,
    CHAIN
);
ast_node!(
    /// A word without arguments inside a chain, such as `T` in `T.id`.
    Name,
    NAME
);
ast_node!(
    /// A word with arguments inside a chain, such as `out('x')`.
    Call,
    CALL
);
ast_node!(
    /// The parenthesized arguments of a call.
    ArgList,
    ARG_LIST
);
ast_node!(
    /// A `key: value` argument of a strategy.
    NamedArg,
    NAMED_ARG
);
ast_node!(
    /// A number, string or character literal.
    Literal,
    LITERAL
);
ast_node!(
    /// A list literal `[a, b]`.
    List,
    LIST
);
ast_node!(
    /// A set literal `{a, b}`.
    Set,
    SET
);
ast_node!(
    /// A map literal `[k: v]`, or the empty map `[:]`.
    Map,
    MAP
);
ast_node!(
    /// One `key: value` entry of a map literal.
    MapEntry,
    MAP_ENTRY
);
ast_node!(
    /// A range literal `start..end`.
    Range,
    RANGE
);
ast_node!(
    /// A value in parentheses, such as the map key `(T.id)`.
    Paren,
    PAREN
);
ast_node!(
    /// A strategy created with `new`: `new ReadOnlyStrategy()`.
    NewExpr,
    NEW_EXPR
);

impl SourceFile {
    /// Returns the queries of the input.
    pub fn queries(&self) -> impl Iterator<Item = Query> + use<> {
        children(&self.0)
    }
}

impl Query {
    /// Returns the chain of the query, unless it is an empty-string query.
    #[must_use]
    pub fn chain(&self) -> Option<Chain> {
        child(&self.0)
    }

    /// Returns the string literal of an empty-string query such as `""`.
    #[must_use]
    pub fn literal(&self) -> Option<Literal> {
        child(&self.0)
    }

    /// Returns the calls after the string literal of an empty-string query,
    /// such as `toString()` in `"".toString()`.
    pub fn literal_calls(&self) -> impl Iterator<Item = Segment> + use<> {
        self.0.children().filter_map(Segment::cast)
    }
}

/// One segment of a [`Chain`]: a [`Name`] or a [`Call`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Segment {
    /// A word without arguments.
    Name(Name),
    /// A word with arguments.
    Call(Call),
}

impl Segment {
    /// Views `syntax` as a segment, if it is a `NAME` or `CALL` node.
    #[must_use]
    pub fn cast(syntax: SyntaxNode) -> Option<Self> {
        match syntax.kind() {
            SyntaxKind::NAME => Name::cast(syntax).map(Segment::Name),
            SyntaxKind::CALL => Call::cast(syntax).map(Segment::Call),
            _ => None,
        }
    }

    /// Returns the underlying node.
    #[must_use]
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Segment::Name(n) => n.syntax(),
            Segment::Call(c) => c.syntax(),
        }
    }

    /// Returns the byte span of the node.
    #[must_use]
    pub fn span(&self) -> crate::error::Span {
        let range = self.syntax().text_range();
        crate::error::Span::new(range.start().into(), range.end().into())
    }

    /// Returns the word of the segment.
    #[must_use]
    pub fn ident(&self) -> Option<SyntaxToken> {
        child_token(self.syntax(), SyntaxKind::IDENT)
    }

    /// Returns the argument list, if the segment is a call.
    #[must_use]
    pub fn arg_list(&self) -> Option<ArgList> {
        match self {
            Segment::Name(_) => None,
            Segment::Call(c) => c.arg_list(),
        }
    }
}

impl Chain {
    /// Returns the segments of the chain, in order.
    pub fn segments(&self) -> impl Iterator<Item = Segment> + use<> {
        self.0.children().filter_map(Segment::cast)
    }
}

impl Name {
    /// Returns the word.
    #[must_use]
    pub fn ident(&self) -> Option<SyntaxToken> {
        child_token(&self.0, SyntaxKind::IDENT)
    }
}

impl Call {
    /// Returns the method name.
    #[must_use]
    pub fn ident(&self) -> Option<SyntaxToken> {
        child_token(&self.0, SyntaxKind::IDENT)
    }

    /// Returns the argument list.
    #[must_use]
    pub fn arg_list(&self) -> Option<ArgList> {
        child(&self.0)
    }
}

impl ArgList {
    /// Returns the arguments, in order.
    pub fn args(&self) -> impl Iterator<Item = Arg> + use<> {
        self.0.children().filter_map(Arg::cast)
    }
}

/// One argument of a call: a value or a named argument.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Arg {
    /// A positional argument.
    Value(Value),
    /// A `key: value` argument.
    Named(NamedArg),
}

impl Arg {
    /// Views `syntax` as an argument.
    #[must_use]
    pub fn cast(syntax: SyntaxNode) -> Option<Self> {
        if syntax.kind() == SyntaxKind::NAMED_ARG {
            return NamedArg::cast(syntax).map(Arg::Named);
        }

        Value::cast(syntax).map(Arg::Value)
    }

    /// Returns the underlying node.
    #[must_use]
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Arg::Value(v) => v.syntax(),
            Arg::Named(n) => n.syntax(),
        }
    }

    /// Returns the byte span of the node.
    #[must_use]
    pub fn span(&self) -> crate::error::Span {
        let range = self.syntax().text_range();
        crate::error::Span::new(range.start().into(), range.end().into())
    }
}

impl NamedArg {
    /// Returns the key.
    #[must_use]
    pub fn key(&self) -> Option<SyntaxToken> {
        child_token(&self.0, SyntaxKind::IDENT)
    }

    /// Returns the value.
    #[must_use]
    pub fn value(&self) -> Option<Value> {
        self.0.children().find_map(Value::cast)
    }
}

/// A value node of the CST.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    /// A number, string or character literal.
    Literal(Literal),
    /// A list literal.
    List(List),
    /// A set literal.
    Set(Set),
    /// A map literal.
    Map(Map),
    /// A range literal.
    Range(Range),
    /// A value in parentheses.
    Paren(Paren),
    /// A strategy created with `new`.
    New(NewExpr),
    /// Names and calls joined by dots.
    Chain(Chain),
}

impl Value {
    /// Views `syntax` as a value, if it is a value node.
    #[must_use]
    pub fn cast(syntax: SyntaxNode) -> Option<Self> {
        Some(match syntax.kind() {
            SyntaxKind::LITERAL => Value::Literal(Literal(syntax)),
            SyntaxKind::LIST => Value::List(List(syntax)),
            SyntaxKind::SET => Value::Set(Set(syntax)),
            SyntaxKind::MAP => Value::Map(Map(syntax)),
            SyntaxKind::RANGE => Value::Range(Range(syntax)),
            SyntaxKind::PAREN => Value::Paren(Paren(syntax)),
            SyntaxKind::NEW_EXPR => Value::New(NewExpr(syntax)),
            SyntaxKind::CHAIN => Value::Chain(Chain(syntax)),
            _ => return None,
        })
    }

    /// Returns the underlying node.
    #[must_use]
    pub fn syntax(&self) -> &SyntaxNode {
        match self {
            Value::Literal(n) => n.syntax(),
            Value::List(n) => n.syntax(),
            Value::Set(n) => n.syntax(),
            Value::Map(n) => n.syntax(),
            Value::Range(n) => n.syntax(),
            Value::Paren(n) => n.syntax(),
            Value::New(n) => n.syntax(),
            Value::Chain(n) => n.syntax(),
        }
    }

    /// Returns the byte span of the node.
    #[must_use]
    pub fn span(&self) -> crate::error::Span {
        let range = self.syntax().text_range();
        crate::error::Span::new(range.start().into(), range.end().into())
    }
}

impl Literal {
    /// Returns the literal token.
    #[must_use]
    pub fn token(&self) -> Option<SyntaxToken> {
        self.0
            .children_with_tokens()
            .filter_map(rowan::NodeOrToken::into_token)
            .find(|t| !t.kind().is_trivia())
    }
}

impl List {
    /// Returns the items.
    pub fn items(&self) -> impl Iterator<Item = Value> + use<> {
        self.0.children().filter_map(Value::cast)
    }
}

impl Set {
    /// Returns the items.
    pub fn items(&self) -> impl Iterator<Item = Value> + use<> {
        self.0.children().filter_map(Value::cast)
    }
}

impl Map {
    /// Returns the entries. The empty map `[:]` has none.
    pub fn entries(&self) -> impl Iterator<Item = MapEntry> + use<> {
        children(&self.0)
    }
}

impl MapEntry {
    /// Returns the key.
    #[must_use]
    pub fn key(&self) -> Option<Value> {
        self.0.children().find_map(Value::cast)
    }

    /// Returns the value.
    #[must_use]
    pub fn value(&self) -> Option<Value> {
        self.0.children().filter_map(Value::cast).nth(1)
    }
}

impl Range {
    /// Returns the start of the range.
    #[must_use]
    pub fn start(&self) -> Option<Value> {
        self.0.children().find_map(Value::cast)
    }

    /// Returns the end of the range.
    #[must_use]
    pub fn end(&self) -> Option<Value> {
        self.0.children().filter_map(Value::cast).nth(1)
    }
}

impl Paren {
    /// Returns the value in the parentheses.
    #[must_use]
    pub fn value(&self) -> Option<Value> {
        self.0.children().find_map(Value::cast)
    }
}

impl NewExpr {
    /// Returns the strategy chain after `new`.
    #[must_use]
    pub fn chain(&self) -> Option<Chain> {
        child(&self.0)
    }
}
