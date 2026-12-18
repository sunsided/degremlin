//! The `math` step: an arithmetic expression over the current object and step labels.
//!
//! The expression language is the one of exp4j, which `TinkerPop` uses: numbers, the
//! variable `_` for the current object, step labels as variables, the operators
//! `+ - * / % ^`, unary minus, parentheses and the common functions such as `sqrt`.
//! The `by` modulators apply to the variables in the order of their first use. A
//! variable can also be a key of the current map. A traverser for which a `by`
//! modulator gives no value is removed.
//! The result is always a double.

use super::filter::Pop;
use super::map::round_robin;
use super::{Interp, Mods, Traverser, invalid};
use crate::ast::Step;
use crate::engine::EngineError;
use crate::engine::object::{Object, to_f64};

/// The deepest nesting of parentheses, functions and unary minus in an expression.
const MAX_DEPTH: u32 = 64;

/// The largest number of binary operators in an expression. With [`MAX_DEPTH`], it
/// bounds the depth of the expression tree, and so the recursion of [`evaluate`].
const MAX_OPERATORS: u32 = 256;

/// A parsed expression.
#[derive(Debug, Clone)]
enum Expr {
    /// A number.
    Number(f64),
    /// A variable: `_` or a step label.
    Variable(String),
    /// `-a`.
    Negate(Box<Expr>),
    /// `a op b`.
    Binary(char, Box<Expr>, Box<Expr>),
    /// `function(a)`.
    Call(String, Box<Expr>),
}

/// Runs `step` if it is a `math` step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Option<Result<Vec<Traverser>, EngineError>> {
    if step.name != "math" {
        return None;
    }

    Some(run(interp, step, mods, input))
}

/// Parses the expression of `step` and evaluates it for each traverser.
fn run(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: &[Traverser],
) -> Result<Vec<Traverser>, EngineError> {
    let text = interp.string_arg(step, 0)?;
    let expr = Parser::new(&text).parse()?;
    let mut variables = Vec::new();
    collect_variables(&expr, &mut variables);

    let mut output = Vec::with_capacity(input.len());
    'next: for traverser in input {
        let mut values = Vec::with_capacity(variables.len());
        for (i, name) in variables.iter().enumerate() {
            let object = match &traverser.object {
                _ if name == "_" => Some(traverser.object.clone()),
                Object::Map(entries) => entries
                    .iter()
                    .find(|(k, _)| k.as_str() == Some(name.as_str()))
                    .map(|(_, v)| v.clone())
                    .or_else(|| interp.select_label(traverser, name, Pop::Last)),
                _ => interp.select_label(traverser, name, Pop::Last),
            };
            let Some(object) = object else {
                return Err(invalid(format!("`math` has no value for `{name}`")));
            };
            let by = round_robin(&mods.by, i);
            let Some(value) = interp.by_value(by, &traverser.split(object))? else {
                continue 'next;
            };
            let number = value.number_value().ok_or_else(|| {
                invalid(format!(
                    "`math` expects a number for `{name}`, found {value}"
                ))
            })?;
            values.push((name.clone(), to_f64(number)));
        }

        output.push(traverser.split(Object::Double(evaluate(&expr, &values)?)));
    }

    Ok(output)
}

/// Adds the variables of `expr` to `names` in the order of their first use.
fn collect_variables(expr: &Expr, names: &mut Vec<String>) {
    match expr {
        Expr::Number(_) => {}
        Expr::Variable(name) => {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        Expr::Negate(inner) | Expr::Call(_, inner) => collect_variables(inner, names),
        Expr::Binary(_, a, b) => {
            collect_variables(a, names);
            collect_variables(b, names);
        }
    }
}

/// Returns the value of `expr` with the variable values `values`.
fn evaluate(expr: &Expr, values: &[(String, f64)]) -> Result<f64, EngineError> {
    Ok(match expr {
        Expr::Number(n) => *n,
        Expr::Variable(name) => values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v)
            .ok_or_else(|| invalid(format!("`math` has no value for `{name}`")))?,
        Expr::Negate(inner) => -evaluate(inner, values)?,
        Expr::Binary(op, a, b) => {
            let (a, b) = (evaluate(a, values)?, evaluate(b, values)?);
            match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' => a / b,
                '%' => a % b,
                _ => a.powf(b),
            }
        }
        Expr::Call(name, arg) => function(name, evaluate(arg, values)?)?,
    })
}

/// Applies the function `name` to `x`.
fn function(name: &str, x: f64) -> Result<f64, EngineError> {
    Ok(match name {
        "abs" => x.abs(),
        "acos" => x.acos(),
        "asin" => x.asin(),
        "atan" => x.atan(),
        "cbrt" => x.cbrt(),
        "ceil" => x.ceil(),
        "cos" => x.cos(),
        "cosh" => x.cosh(),
        "exp" => x.exp(),
        "floor" => x.floor(),
        "log" => x.ln(),
        "log10" => x.log10(),
        "log2" => x.log2(),
        "signum" => x.signum(),
        "sin" => x.sin(),
        "sinh" => x.sinh(),
        "sqrt" => x.sqrt(),
        "tan" => x.tan(),
        "tanh" => x.tanh(),
        other => return Err(invalid(format!("`math` has no function `{other}`"))),
    })
}

/// A recursive-descent parser for expressions, with a bound on the nesting depth.
struct Parser<'a> {
    /// The characters of the expression.
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    /// The current nesting depth.
    depth: u32,
    /// The number of binary operators so far.
    operators: u32,
}

impl<'a> Parser<'a> {
    /// Returns a parser for `text`.
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.chars().peekable(),
            depth: 0,
            operators: 0,
        }
    }

    /// Parses the whole expression.
    fn parse(mut self) -> Result<Expr, EngineError> {
        let expr = self.sum()?;
        self.skip_space();
        match self.chars.next() {
            None => Ok(expr),
            Some(c) => Err(invalid(format!("`math` does not expect `{c}`"))),
        }
    }

    /// Skips whitespace.
    fn skip_space(&mut self) {
        while self.chars.next_if(|c| c.is_whitespace()).is_some() {}
    }

    /// Returns the next character after whitespace if it is one of `ops`, and takes it.
    fn operator(&mut self, ops: &str) -> Option<char> {
        self.skip_space();
        self.chars.next_if(|c| ops.contains(*c))
    }

    /// Counts one binary operator.
    fn count_operator(&mut self) -> Result<(), EngineError> {
        self.operators = self.operators.saturating_add(1);
        if self.operators > MAX_OPERATORS {
            return Err(invalid("the `math` expression has too many operators"));
        }

        Ok(())
    }

    /// Parses `a + b` and `a - b`.
    fn sum(&mut self) -> Result<Expr, EngineError> {
        let mut left = self.product()?;
        while let Some(op) = self.operator("+-") {
            self.count_operator()?;
            left = Expr::Binary(op, Box::new(left), Box::new(self.product()?));
        }

        Ok(left)
    }

    /// Parses `a * b`, `a / b` and `a % b`.
    fn product(&mut self) -> Result<Expr, EngineError> {
        let mut left = self.unary()?;
        while let Some(op) = self.operator("*/%") {
            self.count_operator()?;
            left = Expr::Binary(op, Box::new(left), Box::new(self.unary()?));
        }

        Ok(left)
    }

    /// Parses unary minus and plus.
    fn unary(&mut self) -> Result<Expr, EngineError> {
        match self.operator("-+") {
            Some(op) => {
                let inner = self.nested(Self::unary)?;
                Ok(if op == '-' {
                    Expr::Negate(Box::new(inner))
                } else {
                    inner
                })
            }
            None => self.power(),
        }
    }

    /// Parses `a ^ b`, which groups to the right.
    fn power(&mut self) -> Result<Expr, EngineError> {
        let base = self.atom()?;
        if self.operator("^").is_some() {
            self.count_operator()?;
            let exponent = self.nested(Self::unary)?;
            return Ok(Expr::Binary('^', Box::new(base), Box::new(exponent)));
        }

        Ok(base)
    }

    /// Runs `parse` one nesting level deeper.
    fn nested(
        &mut self,
        parse: fn(&mut Self) -> Result<Expr, EngineError>,
    ) -> Result<Expr, EngineError> {
        if self.depth >= MAX_DEPTH {
            return Err(invalid("the `math` expression is nested too deeply"));
        }

        self.depth = self.depth.saturating_add(1);
        let result = parse(self);
        self.depth = self.depth.saturating_sub(1);
        result
    }

    /// Parses a number, a variable, a function call or a parenthesized expression.
    fn atom(&mut self) -> Result<Expr, EngineError> {
        self.skip_space();
        match self.chars.peek().copied() {
            Some('(') => {
                self.chars.next();
                let inner = self.nested(Self::sum)?;
                self.close()?;
                Ok(inner)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_alphabetic() || c == '_' => {
                let mut name = String::new();
                while let Some(c) = self.chars.next_if(|c| c.is_alphanumeric() || *c == '_') {
                    name.push(c);
                }

                self.skip_space();
                if self.chars.next_if_eq(&'(').is_some() {
                    let arg = self.nested(Self::sum)?;
                    self.close()?;
                    return Ok(Expr::Call(name, Box::new(arg)));
                }

                if function(&name, 0.0).is_ok() {
                    let arg = self.nested(Self::unary)?;
                    return Ok(Expr::Call(name, Box::new(arg)));
                }

                Ok(Expr::Variable(name))
            }
            Some(c) => Err(invalid(format!("`math` does not expect `{c}`"))),
            None => Err(invalid("the `math` expression ends too early")),
        }
    }

    /// Takes a closing parenthesis.
    fn close(&mut self) -> Result<(), EngineError> {
        self.skip_space();
        self.chars
            .next_if_eq(&')')
            .map(|_| ())
            .ok_or_else(|| invalid("the `math` expression has no closing parenthesis"))
    }

    /// Parses a number such as `1`, `2.5` or `1e3`.
    fn number(&mut self) -> Result<Expr, EngineError> {
        let mut text = String::new();
        while let Some(c) = self.chars.next_if(|c| c.is_ascii_digit() || *c == '.') {
            text.push(c);
        }

        if let Some(e) = self.chars.next_if(|c| *c == 'e' || *c == 'E') {
            text.push(e);
            if let Some(sign) = self.chars.next_if(|c| *c == '-' || *c == '+') {
                text.push(sign);
            }
            while let Some(c) = self.chars.next_if(char::is_ascii_digit) {
                text.push(c);
            }
        }

        text.parse()
            .map(Expr::Number)
            .map_err(|_| invalid(format!("`math` cannot read the number `{text}`")))
    }
}
