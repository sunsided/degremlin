//! The hand-written, error-resilient Gremlin parser.
//!
//! The parser builds a lossless rowan CST from the tokens of the [`lexer`].
//! It never fails: on invalid input it returns a tree with `ERROR` nodes and
//! a list of diagnostics. The grammar rules are in [`grammar`].
//!
//! # Diagnostic guarantee
//!
//! [`Parse::errors`] is non-empty when the input is not a syntactically valid
//! query list. The CST alone does not check method names and argument types;
//! the AST builder ([`crate::ast`]) does that.

pub(crate) mod grammar;
pub(crate) mod lexer;

use std::sync::Arc;

use rowan::{Checkpoint, GreenNodeBuilder};

use crate::error::{ErrorKind, Expected, GremlinError, Note, Span};
use crate::syntax::ast::{AstNode, SourceFile};
use crate::syntax::{SyntaxKind, SyntaxNode};
use lexer::Token;

/// The result of parsing: a lossless CST and the syntax errors.
#[derive(Debug, Clone)]
pub struct Parse {
    /// The root of the CST. Its kind is always [`SyntaxKind::SOURCE_FILE`],
    /// and its text is the input.
    pub tree: SyntaxNode,
    /// The syntax errors, in the order the parser found them.
    pub errors: Vec<GremlinError>,
    /// The original source text.
    pub(crate) source: Arc<str>,
}

impl Parse {
    /// Returns the typed root of the CST.
    ///
    /// # Panics
    ///
    /// Never: the parser always builds a `SOURCE_FILE` root.
    #[must_use]
    pub fn source_file(&self) -> SourceFile {
        SourceFile::cast(self.tree.clone()).expect("the parser always builds a SOURCE_FILE root")
    }

    /// Returns the original source text.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Returns true if the input has no syntax errors.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Parses a Gremlin query list into a CST.
///
/// This always succeeds; syntax errors are in [`Parse::errors`]. Empty input
/// gives an [`ErrorKind::EmptyInput`] error.
#[must_use]
pub fn parse(input: &str) -> Parse {
    let mut parser = Parser::new(input);
    grammar::source_file(&mut parser);
    let source: Arc<str> = Arc::from(input);
    let mut errors = parser.errors;
    for err in &mut errors {
        err.attach_source(&source, None);
    }

    Parse {
        tree: SyntaxNode::new_root(parser.builder.finish()),
        errors,
        source,
    }
}

/// How deeply values may nest: lists, maps, sets, argument lists and the
/// traversals inside them. The parser, the AST builder and the HIR lowering
/// recurse once or a few times per level, so unbounded input could overflow
/// the stack. Within this limit, parsing and analysis fit a 2 MB stack.
pub(crate) const MAX_NESTING: usize = 64;

/// How many errors one parse records. Garbage input could otherwise grow
/// the error list with every token.
const MAX_ERRORS: usize = 64;

/// The parser state.
pub(crate) struct Parser<'a> {
    /// The complete input.
    input: &'a str,
    /// All tokens of the input, trivia included.
    tokens: Vec<Token>,
    /// The byte offset of each token in `tokens`.
    offsets: Vec<usize>,
    /// The index of the current token in `tokens`.
    pos: usize,
    /// The builder that collects the CST.
    builder: GreenNodeBuilder<'static>,
    /// The diagnostics found so far, at most [`MAX_ERRORS`].
    errors: Vec<GremlinError>,
    /// The current nesting depth of values (see [`MAX_NESTING`]).
    depth: usize,
    /// True after the input nested too deeply. The parser then skips the rest
    /// of the input and reports no further errors.
    halted: bool,
}

impl<'a> Parser<'a> {
    /// Creates a parser over `input`.
    fn new(input: &'a str) -> Self {
        let tokens = lexer::tokenize(input);
        let offsets = tokens
            .iter()
            .scan(0_usize, |offset, t| {
                let start = *offset;
                // The token lengths add up to the input length.
                *offset = start.saturating_add(t.len);
                Some(start)
            })
            .collect();

        Self {
            input,
            tokens,
            offsets,
            pos: 0,
            builder: GreenNodeBuilder::new(),
            errors: Vec::new(),
            depth: 0,
            halted: false,
        }
    }

    /// Returns the index of the first non-trivia token at or after `pos`.
    fn skip_trivia_from(&self, mut pos: usize) -> usize {
        while self.tokens.get(pos).is_some_and(|t| t.kind.is_trivia()) {
            pos = pos.saturating_add(1);
        }

        pos
    }

    /// Returns the kind of the `n`-th non-trivia token from the current one,
    /// or `None` at the end of input.
    pub(crate) fn nth(&self, n: usize) -> Option<SyntaxKind> {
        let mut pos = self.skip_trivia_from(self.pos);
        for _ in 0..n {
            pos = self.skip_trivia_from(pos.saturating_add(1));
        }

        self.tokens.get(pos).map(|t| t.kind)
    }

    /// Returns the kind of the current non-trivia token, or `None` at the
    /// end of input.
    pub(crate) fn current(&self) -> Option<SyntaxKind> {
        self.nth(0)
    }

    /// Returns true if the current non-trivia token is `kind`.
    pub(crate) fn at(&self, kind: SyntaxKind) -> bool {
        self.current() == Some(kind)
    }

    /// Returns true at the end of input.
    pub(crate) fn at_end(&self) -> bool {
        self.current().is_none()
    }

    /// Returns true if the current token is the identifier `word`.
    pub(crate) fn at_word(&self, word: &str) -> bool {
        self.at(SyntaxKind::IDENT) && self.current_text() == word
    }

    /// Returns the text of the current non-trivia token.
    pub(crate) fn current_text(&self) -> &'a str {
        let span = self.current_span();
        &self.input[span.start..span.end]
    }

    /// Returns the span of the current non-trivia token. At the end of input
    /// this is the empty span at the end.
    pub(crate) fn current_span(&self) -> Span {
        let pos = self.skip_trivia_from(self.pos);
        match (self.tokens.get(pos), self.offsets.get(pos)) {
            (Some(t), Some(&start)) => Span::new(start, start.saturating_add(t.len)),
            _ => Span::new(self.input.len(), self.input.len()),
        }
    }

    /// Adds the trivia before the current token to the tree.
    fn eat_trivia(&mut self) {
        while self
            .tokens
            .get(self.pos)
            .is_some_and(|t| t.kind.is_trivia())
        {
            self.add_token();
        }
    }

    /// Adds the token at `pos` to the tree and reports its lexical error.
    /// Does nothing at the end of input.
    fn add_token(&mut self) {
        let (Some(token), Some(&start)) = (
            self.tokens.get(self.pos).cloned(),
            self.offsets.get(self.pos),
        ) else {
            return;
        };
        let span = Span::new(start, start.saturating_add(token.len));
        self.builder
            .token(token.kind.into(), &self.input[span.start..span.end]);
        if let Some(kind) = token.error {
            self.push_error(GremlinError::new(kind, span));
        }

        self.pos = self.pos.saturating_add(1);
    }

    /// Adds the current non-trivia token, with the trivia before it, to the
    /// tree. Does nothing at the end of input.
    pub(crate) fn bump(&mut self) {
        self.eat_trivia();
        if self.pos < self.tokens.len() {
            self.add_token();
        }
    }

    /// Consumes the current token if it is `kind`.
    pub(crate) fn eat(&mut self, kind: SyntaxKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// Consumes a token of `kind`, or reports that it is missing.
    pub(crate) fn expect(&mut self, kind: SyntaxKind, symbol: &'static str) -> bool {
        if self.eat(kind) {
            return true;
        }

        self.error_expected(&[Expected::Symbol(symbol)]);
        false
    }

    /// Reports that the current token is not one of `expected`.
    ///
    /// A lexer error of the current token, such as an unknown character,
    /// explains the problem better, so the parser reports it instead.
    pub(crate) fn error_expected(&mut self, expected: &[Expected]) {
        let span = self.current_span();
        let pos = self.skip_trivia_from(self.pos);
        if let Some(lexer_error) = self.tokens.get_mut(pos).and_then(|t| t.error.take()) {
            self.push_error(GremlinError::new(lexer_error, span));
            return;
        }

        let found = if span.start == span.end {
            String::from("<end of input>")
        } else {
            format!("`{}`", self.current_text())
        };
        let mut expected = expected.to_vec();
        expected.sort();
        expected.dedup();
        self.push_error(GremlinError::new(
            ErrorKind::UnexpectedToken { expected, found },
            span,
        ));
    }

    /// Records `err`, up to [`MAX_ERRORS`]. Records nothing once halted.
    fn push_error(&mut self, mut err: GremlinError) {
        if self.halted || self.errors.len() >= MAX_ERRORS {
            return;
        }

        if self.errors.len().saturating_add(1) == MAX_ERRORS {
            err.notes
                .push(Note::info("too many errors; later errors are not reported"));
        }

        self.errors.push(err);
    }

    /// Starts the root node. Unlike [`Self::start_node`], it takes the
    /// leading trivia of the input inside, as the root must hold every token.
    pub(crate) fn start_root(&mut self, kind: SyntaxKind) {
        self.builder.start_node(kind.into());
    }

    /// Starts a node of `kind`. Leading trivia stays outside of the node.
    pub(crate) fn start_node(&mut self, kind: SyntaxKind) {
        self.eat_trivia();
        self.builder.start_node(kind.into());
    }

    /// Finishes the innermost node.
    pub(crate) fn finish_node(&mut self) {
        self.builder.finish_node();
    }

    /// Returns a checkpoint before the current token, for wrapping a node
    /// that the parser recognizes only after its first child.
    pub(crate) fn checkpoint(&mut self) -> Checkpoint {
        self.eat_trivia();
        self.builder.checkpoint()
    }

    /// Starts a node of `kind` at `checkpoint`.
    pub(crate) fn start_node_at(&mut self, checkpoint: Checkpoint, kind: SyntaxKind) {
        self.builder.start_node_at(checkpoint, kind.into());
    }

    /// Wraps the current token in an `ERROR` node and consumes it.
    pub(crate) fn bump_error(&mut self) {
        self.start_node(SyntaxKind::ERROR);
        self.bump();
        self.finish_node();
    }

    /// Enters one level of nesting. Past [`MAX_NESTING`] this reports
    /// [`ErrorKind::NestingTooDeep`], skips the rest of the input and returns
    /// false; the caller must not descend. Otherwise the caller must call
    /// [`Self::leave`].
    #[must_use = "descend only when `enter` returns true, then call `leave`"]
    pub(crate) fn enter(&mut self) -> bool {
        if self.halted {
            return false;
        }

        if self.depth >= MAX_NESTING {
            self.halt();
            return false;
        }

        self.depth = self.depth.saturating_add(1);
        true
    }

    /// Leaves one level of nesting entered with [`Self::enter`].
    pub(crate) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Reports the nesting error and puts the rest of the input in an
    /// `ERROR` node.
    fn halt(&mut self) {
        let span = self.current_span();
        self.push_error(GremlinError::new(
            ErrorKind::NestingTooDeep { limit: MAX_NESTING },
            Span::new(span.start, self.input.len()),
        ));
        self.halted = true;
        self.start_node(SyntaxKind::ERROR);
        while self.pos < self.tokens.len() {
            self.add_token();
        }

        self.finish_node();
    }

    /// Adds the trailing trivia of the input to the tree.
    pub(crate) fn finish_trivia(&mut self) {
        self.eat_trivia();
    }
}
