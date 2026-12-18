//! The check of the raw texts in a built traversal.
//!
//! The printer writes some texts as they are: method, predicate and enum names,
//! variables, strategy class names, option keys, naked map keys and number literals.
//! Such a text could contain other Gremlin, such as the variable `a).drop().V(b`, and
//! the printed traversal would then parse as a different query. The check makes sure
//! that each raw text is exactly one token of the expected kind.

use crate::ast::visit::{Visit, walk_predicate, walk_value};
use crate::ast::{MapKey, NumberKind, Predicate, PredicateKind, Step, Value, ValueKind};
use crate::error::{ErrorKind, GremlinError, Span};
use crate::parser::lexer;
use crate::syntax::SyntaxKind;

/// Returns an error for the first raw text in `steps` that is not one token of the
/// expected kind.
pub(super) fn check_steps(steps: &[Step]) -> Result<(), GremlinError> {
    let mut checker = Checker { error: None };
    for step in steps {
        checker.visit_step(step);
    }

    checker.error.map_or(Ok(()), Err)
}

/// A visitor that records the first raw text that fails the check.
struct Checker {
    /// The first error. Later errors are ignored.
    error: Option<GremlinError>,
}

impl Checker {
    /// Records an error if `text` is not one token of a kind in `kinds`.
    fn expect_token(&mut self, what: &str, text: &str, kinds: &[SyntaxKind]) {
        if self.error.is_some() || is_one_token(text, kinds) {
            return;
        }

        let message = format!("the {what} `{text}` is not one Gremlin token");
        self.error = Some(GremlinError::new(
            ErrorKind::InvalidTraversal {
                message: message.into(),
            },
            Span::default(),
        ));
    }

    /// Records an error if `text` is not one identifier.
    fn expect_ident(&mut self, what: &str, text: &str) {
        self.expect_token(what, text, &[SyntaxKind::IDENT]);
    }

    /// Checks the raw texts that belong to `value` itself.
    fn check_value(&mut self, value: &Value) {
        match &value.kind {
            ValueKind::Number(n) => match n.kind {
                NumberKind::Integer => {
                    self.expect_token("integer", &n.text, &[SyntaxKind::INTEGER]);
                }
                NumberKind::Float => self.expect_token("number", &n.text, &[SyntaxKind::FLOAT]),
                NumberKind::NaN => self.expect_ident("NaN", &n.text),
                NumberKind::Infinity => {
                    let unsigned = n.text.trim_start_matches(['+', '-']);
                    self.expect_ident("infinity", unsigned);
                }
            },
            ValueKind::Variable(name) => self.expect_ident("variable", name),
            ValueKind::Class(name) => self.expect_ident("class name", name),
            ValueKind::Enum(constant) => self.expect_ident("enum constant", constant.name),
            ValueKind::CardinalityValue { cardinality, .. } => {
                self.expect_ident("cardinality", cardinality.name);
            }
            ValueKind::Geometry { function, .. } => self.expect_ident("function", function),
            ValueKind::Strategy(strategy) => {
                self.expect_ident("strategy class", &strategy.class);
                for option in strategy.config.iter().flatten() {
                    self.expect_ident("strategy option", &option.key);
                }
            }
            ValueKind::Map(entries) => {
                for entry in entries {
                    if let MapKey::Name(name) = &entry.key {
                        self.expect_ident("map key", name);
                    }
                }
            }
            _ => {}
        }
    }
}

impl Visit for Checker {
    fn visit_step(&mut self, step: &Step) {
        self.expect_ident("method name", step.name);
        crate::ast::visit::walk_step(self, step);
    }

    fn visit_value(&mut self, value: &Value) {
        self.check_value(value);
        walk_value(self, value);
    }

    fn visit_predicate(&mut self, predicate: &Predicate) {
        if let PredicateKind::Call { name, .. } = &predicate.kind {
            self.expect_ident("predicate name", name);
        }

        walk_predicate(self, predicate);
    }
}

/// Returns true if `text` lexes as exactly one token without a lexical error, and the
/// token is of a kind in `kinds`.
fn is_one_token(text: &str, kinds: &[SyntaxKind]) -> bool {
    match lexer::tokenize(text).as_slice() {
        [token] => token.error.is_none() && kinds.contains(&token.kind),
        _ => false,
    }
}
