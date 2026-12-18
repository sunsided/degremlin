//! The interpreter: statements, traversers and the dispatch of steps.
//!
//! A traversal runs one step at a time: each step takes all traversers and returns
//! the traversers for the next step. The modulators of a step, such as `by` and
//! `as`, are folded into it first, with the grouping of the HIR.
//!
//! ```mermaid
//! flowchart LR
//!     query --> statement --> source[source methods]
//!     source --> spawn[spawn step] --> units[step units]
//!     units --> step[step function] --> units
//!     units --> terminal[terminal method] --> results
//! ```

mod access;
mod barrier;
mod branch;
mod collection;
mod filter;
mod map;
mod math;
mod merge;
mod mutate;
mod number;
mod predicate;
mod source;
mod text;
mod value;

use super::graph::{Graph, GraphMut};
use super::object::{Object, Path};
use super::{EngineError, EngineErrorKind, Limits, Options};
use crate::ast::{
    Predicate, PredicateKind, Query, RootTraversal, Statement, StatementKind, Step, Traversal,
    Value, ValueKind,
};
use crate::hir::{Unit, group};

/// The graph that a run reads, and writes if the run may change it.
pub(crate) enum Store<'g> {
    /// A graph that the run must not change.
    Read(&'g dyn Graph),
    /// A graph that the mutation steps can change.
    Write(&'g mut dyn GraphMut),
}

impl Store<'_> {
    /// Returns the graph for reading.
    fn graph(&self) -> &dyn Graph {
        match self {
            Store::Read(graph) => *graph,
            Store::Write(graph) => &**graph,
        }
    }

    /// Returns the graph for writing.
    fn graph_mut(&mut self) -> Result<&mut dyn GraphMut, EngineError> {
        match self {
            Store::Read(_) => Err(EngineError::new(
                EngineErrorKind::ReadOnly,
                "the query changes the graph; use run_mut",
            )),
            Store::Write(graph) => Ok(&mut **graph),
        }
    }
}

/// A traverser: the current object, its path, its loop counters and its sack.
#[derive(Debug, Clone)]
pub(crate) struct Traverser {
    /// The current object.
    pub(crate) object: Object,
    /// The objects that the traverser visited, with their labels.
    pub(crate) path: Path,
    /// The loop counters of the `repeat` steps that the traverser is in, the innermost
    /// last.
    pub(crate) loops: Vec<u32>,
    /// The sack value, if the traversal has a sack.
    pub(crate) sack: Option<Object>,
}

impl Traverser {
    /// Returns a traverser at `object` that continues the path of `self`.
    pub(crate) fn split(&self, object: Object) -> Traverser {
        let mut path = self.path.clone();
        path.steps.push((object.clone(), Vec::new()));
        Traverser {
            object,
            path,
            loops: self.loops.clone(),
            sack: self.sack.clone(),
        }
    }

    /// Returns a new traverser at `object` with a path of one object. Reducing steps
    /// such as `count` make one.
    pub(crate) fn fresh(object: Object, sack: Option<Object>) -> Traverser {
        Traverser {
            path: Path {
                steps: vec![(object.clone(), Vec::new())],
            },
            object,
            loops: Vec::new(),
            sack,
        }
    }
}

/// The modulators of one step, sorted by kind.
#[derive(Debug, Default)]
pub(crate) struct Mods<'a> {
    /// The labels of the `as` modulators.
    pub(crate) labels: Vec<String>,
    /// The `by` modulators, in order.
    pub(crate) by: Vec<&'a Step>,
    /// The `with` modulators, in order.
    pub(crate) with: Vec<&'a Step>,
    /// The `option` modulators, in order.
    pub(crate) options: Vec<&'a Step>,
    /// The `from` modulator.
    pub(crate) from: Option<&'a Step>,
    /// The `to` modulator.
    pub(crate) to: Option<&'a Step>,
    /// The `times` modulator.
    pub(crate) times: Option<&'a Step>,
    /// The `until` modulator, and true if it comes before its `repeat`.
    pub(crate) until: Option<(&'a Step, bool)>,
    /// The `emit` modulator, and true if it comes before its `repeat`.
    pub(crate) emit: Option<(&'a Step, bool)>,
}

impl<'a> Mods<'a> {
    /// Sorts the modulators of `unit`.
    ///
    /// # Errors
    ///
    /// Returns an error for `times`, `until` or `emit` on a step other than `repeat`.
    fn checked(unit: &Unit<'a>) -> Result<Mods<'a>, EngineError> {
        let mods = Self::new(unit);
        let loop_mods = mods.times.is_some() || mods.until.is_some() || mods.emit.is_some();
        if loop_mods && unit.main.name != "repeat" {
            return Err(invalid(format!(
                "`{}` has a `times`, `until` or `emit` modulator without `repeat`",
                unit.main.name
            )));
        }

        if matches!(unit.main.name, "times" | "until" | "emit") {
            return Err(invalid(format!(
                "`{}` needs a `repeat` step",
                unit.main.name
            )));
        }

        Ok(mods)
    }

    /// Sorts the modulators of `unit`.
    fn new(unit: &Unit<'a>) -> Mods<'a> {
        let mut mods = Mods::default();
        let before = |m: &Step| m.span.start < unit.main.span.start;
        for &m in &unit.modulators {
            match m.name {
                "as" => mods
                    .labels
                    .extend(m.args.iter().filter_map(|a| a.as_str()).map(str::to_string)),
                "by" => mods.by.push(m),
                "with" => mods.with.push(m),
                "option" => mods.options.push(m),
                "from" => mods.from = Some(m),
                "to" => mods.to = Some(m),
                "times" => mods.times = Some(m),
                "until" => mods.until = Some((m, before(m))),
                "emit" => mods.emit = Some((m, before(m))),
                _ => {}
            }
        }

        mods
    }
}

/// The state of one run.
pub(crate) struct Interp<'g> {
    /// The graph.
    pub(crate) store: Store<'g>,
    /// The values of the query variables.
    params: Vec<(String, Object)>,
    /// The bounds on the work.
    limits: Limits,
    /// The side effects, such as the lists of `aggregate`, by key.
    pub(crate) side_effects: Vec<(String, Object)>,
    /// The initial sack value of `withSack`, if any.
    sack: Option<Object>,
    /// The operators of the side effects of `withSideEffect(key, value, operator)`,
    /// by key: the name of an `Operator` constant.
    reducers: Vec<(String, &'static str)>,
    /// True if `ReadOnlyStrategy` forbids changes to the graph.
    read_only: bool,
    /// True if `ProductiveByStrategy` makes a `by` without a value give null.
    productive_by: bool,
}

impl<'g> Interp<'g> {
    /// Returns the state for a run against `store` with `options`.
    pub(crate) fn new(store: Store<'g>, options: &Options) -> Self {
        Self {
            store,
            params: options.params.clone(),
            limits: options.limits,
            side_effects: Vec::new(),
            sack: None,
            reducers: Vec::new(),
            read_only: false,
            productive_by: false,
        }
    }

    /// Runs each statement of `query` and returns the results of the last one.
    pub(crate) fn run_query(mut self, query: &Query) -> Result<Vec<Object>, EngineError> {
        let mut results = Vec::new();
        for statement in &query.statements {
            results = self.run_statement(statement)?;
        }

        Ok(results)
    }

    /// Runs one statement.
    fn run_statement(&mut self, statement: &Statement) -> Result<Vec<Object>, EngineError> {
        self.side_effects.clear();
        self.sack = None;
        self.reducers.clear();
        self.read_only = false;
        self.productive_by = false;
        match &statement.kind {
            StatementKind::Empty | StatementKind::Transaction { .. } => Ok(Vec::new()),
            StatementKind::Source(source) => {
                self.apply_source_methods(&source.methods)?;
                Ok(Vec::new())
            }
            StatementKind::Traversal(root) => self.run_root(root),
        }
    }

    /// Runs a traversal from `g`, with its terminal method.
    fn run_root(&mut self, root: &RootTraversal) -> Result<Vec<Object>, EngineError> {
        self.apply_source_methods(&root.source.methods)?;
        let steps: Vec<&Step> = std::iter::once(&root.start).chain(&root.steps).collect();
        let seed = Traverser {
            object: Object::Null,
            path: Path::default(),
            loops: Vec::new(),
            sack: self.sack.clone(),
        };
        let traversers = self.eval_steps(&steps, vec![seed], true)?;
        let objects: Vec<Object> = traversers.into_iter().map(|t| t.object).collect();

        terminate(root.terminal.as_ref(), objects, self)
    }

    /// Runs the steps of a nested traversal on `input`.
    pub(crate) fn eval_child(
        &mut self,
        traversal: &Traversal,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let steps: Vec<&Step> = traversal.steps.iter().collect();
        self.eval_steps(&steps, input, false)
    }

    /// Runs `steps` on `input`. `at_root` is true for the steps of a traversal from
    /// `g`, whose first step is a spawn method.
    ///
    /// The infix connectives `a.and().b` and `a.or().b` make the steps a filter:
    /// `or(and(…), …)`, with `and` binding tighter than `or`. At the root, the spawn
    /// step and its `as` labels stay outside the filter.
    fn eval_steps(
        &mut self,
        steps: &[&Step],
        input: Vec<Traverser>,
        at_root: bool,
    ) -> Result<Vec<Traverser>, EngineError> {
        let mut start = usize::from(at_root);
        while steps.get(start).is_some_and(|s| s.name == "as") {
            start = start.saturating_add(1);
        }

        let (prefix, rest) = steps.split_at(start.min(steps.len()));
        let is_infix = |s: &&Step| matches!(s.name, "and" | "or") && s.args.is_empty();
        if !rest.iter().any(is_infix) {
            return self.eval_units(steps, input, at_root);
        }

        let input = self.eval_units(prefix, input, at_root)?;
        let alternatives: Vec<Vec<Traversal>> = rest
            .split(|s| s.name == "or" && s.args.is_empty())
            .map(|alternative| {
                alternative
                    .split(|s| s.name == "and" && s.args.is_empty())
                    .map(|steps| Traversal {
                        anonymous_root: true,
                        steps: steps.iter().map(|s| (*s).clone()).collect(),
                        span: steps.first().map(|s| s.span).unwrap_or_default(),
                    })
                    .collect()
            })
            .collect();

        let mut output = Vec::with_capacity(input.len());
        for traverser in input {
            let mut keep = false;
            for alternative in &alternatives {
                let mut all = true;
                for traversal in alternative {
                    if !self.where_traversal(traversal, &traverser)? {
                        all = false;
                        break;
                    }
                }

                if all {
                    keep = true;
                    break;
                }
            }

            if keep {
                output.push(traverser);
            }
        }

        Ok(output)
    }

    /// Runs `steps` on `input` one unit at a time. See [`Self::eval_steps`].
    fn eval_units(
        &mut self,
        steps: &[&Step],
        mut input: Vec<Traverser>,
        at_root: bool,
    ) -> Result<Vec<Traverser>, EngineError> {
        let units = group(steps);
        let mut index = 0;
        while let Some(unit) = units.get(index) {
            let mods = Mods::checked(unit)?;
            let spawn = at_root && index == 0;
            let id_unit = units.get(index.saturating_add(1)).filter(|next| {
                matches!(unit.main.name, "addV" | "addE") && mutate::is_id_property(next.main)
            });
            input = if let Some(next) = id_unit {
                let id = next.main.args.get(1);
                let added = self.add_elements(unit.main, &mods, input, id)?;
                index = index.saturating_add(1);
                label_all(label_all(added, &mods.labels), &Mods::new(next).labels)
            } else {
                let output = self.eval_step(unit.main, &mods, input, spawn)?;
                label_all(output, &mods.labels)
            };
            self.check_count(input.len())?;
            index = index.saturating_add(1);
        }

        Ok(input)
    }

    /// Runs one step with its modulators.
    fn eval_step(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
        spawn: bool,
    ) -> Result<Vec<Traverser>, EngineError> {
        if spawn && step.name == "inject" {
            let seed = input.into_iter().next();
            let sack = seed.and_then(|t| t.sack);
            return self.inject_values(step, Vec::new(), sack.as_ref());
        }

        match step.name {
            "discard" => return Ok(Vec::new()),
            "fail" => {
                let message = match step.args.first() {
                    Some(arg) => self.value(arg)?.to_string(),
                    None => "the traversal reached `fail`".to_string(),
                };
                return if input.is_empty() {
                    Ok(input)
                } else {
                    Err(invalid(message))
                };
            }
            _ => {}
        }

        if resolves_traversals(step) {
            return self.eval_resolved(step, mods, input);
        }

        if let Some(result) = filter::eval(self, step, mods, &input) {
            return result.map(|keep| retain(input, &keep));
        }

        if let Some(result) = map::eval(self, step, mods, &input) {
            return result;
        }

        if let Some(result) = branch::eval(self, step, mods, input.clone()) {
            return result;
        }

        if let Some(result) = barrier::eval(self, step, mods, input.clone()) {
            return result;
        }

        if let Some(result) = text::eval(self, step, mods, &input) {
            return result;
        }

        if let Some(result) = collection::eval(self, step, &input) {
            return result;
        }

        if let Some(result) = math::eval(self, step, mods, &input) {
            return result;
        }

        if let Some(result) = merge::eval(self, step, mods, &input) {
            return result;
        }

        if let Some(result) = mutate::eval(self, step, mods, input) {
            return result;
        }

        Err(unsupported(format!("the step `{}`", step.name)))
    }

    /// Runs `step` once per traverser, with each traversal in a literal position
    /// replaced by its first result for that traverser.
    ///
    /// `TinkerPop` 4 allows a traversal where a step or a predicate expects a value, as
    /// in `has("age", P.gt(__.constant(29)))`. The results bind to hidden variables.
    /// For `V` and `E`, a traversal gives all of its results as ids. A traverser for
    /// which a traversal gives no result is removed.
    fn eval_resolved(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let mut output = Vec::new();
        for traverser in input {
            let mark = self.params.len();
            let all = matches!(step.name, "V" | "E");
            let mut args = Vec::with_capacity(step.args.len());
            for arg in &step.args {
                match self.resolve_value(arg, &traverser, all) {
                    Ok(Some(value)) => args.push(value),
                    Ok(None) => break,
                    Err(err) => {
                        self.params.truncate(mark);
                        return Err(err);
                    }
                }
            }
            if args.len() < step.args.len() {
                self.params.truncate(mark);
                continue;
            }

            let resolved = Step {
                args,
                ..step.clone()
            };
            let result = self.eval_step(&resolved, mods, vec![traverser], false);
            self.params.truncate(mark);
            output.extend(result?);
            self.check_count(output.len())?;
        }

        Ok(output)
    }

    /// Returns `value` with each traversal in it replaced by a hidden variable that
    /// holds the first result of the traversal for `traverser`, or the list of all
    /// results if `all` is true. Returns `None` if a traversal gives no result.
    fn resolve_value(
        &mut self,
        value: &Value,
        traverser: &Traverser,
        all: bool,
    ) -> Result<Option<Value>, EngineError> {
        let kind = match &value.kind {
            ValueKind::Traversal(t) => {
                let mut results: Vec<Object> = self
                    .eval_child(t, vec![traverser.clone()])?
                    .into_iter()
                    .map(|t| t.object)
                    .collect();
                let result = match (all, results.is_empty()) {
                    (_, true) => return Ok(None),
                    (true, false) => Object::List(results),
                    (false, false) => results.swap_remove(0),
                };
                let name = format!("\u{0}resolved{}", self.params.len());
                self.params.push((name.clone(), result));
                ValueKind::Variable(name)
            }
            ValueKind::List(items) => match self.resolve_values(items, traverser)? {
                Some(items) => ValueKind::List(items),
                None => return Ok(None),
            },
            ValueKind::Set(items) => match self.resolve_values(items, traverser)? {
                Some(items) => ValueKind::Set(items),
                None => return Ok(None),
            },
            ValueKind::Predicate(p) => match self.resolve_predicate(p, traverser)? {
                Some(p) => ValueKind::Predicate(p),
                None => return Ok(None),
            },
            other => other.clone(),
        };

        Ok(Some(Value {
            kind,
            span: value.span,
        }))
    }

    /// Returns `values` with their traversals resolved, or `None` if a traversal gives
    /// no result. See [`Self::resolve_value`].
    fn resolve_values(
        &mut self,
        values: &[Value],
        traverser: &Traverser,
    ) -> Result<Option<Vec<Value>>, EngineError> {
        let mut resolved = Vec::with_capacity(values.len());
        for value in values {
            match self.resolve_value(value, traverser, false)? {
                Some(value) => resolved.push(value),
                None => return Ok(None),
            }
        }

        Ok(Some(resolved))
    }

    /// Returns `predicate` with the traversals in its arguments resolved, or `None` if
    /// a traversal gives no result.
    fn resolve_predicate(
        &mut self,
        predicate: &Predicate,
        traverser: &Traverser,
    ) -> Result<Option<Predicate>, EngineError> {
        let pair = |this: &mut Self,
                    a: &Predicate,
                    b: &Predicate|
         -> Result<Option<PredicatePair>, EngineError> {
            match (
                this.resolve_predicate(a, traverser)?,
                this.resolve_predicate(b, traverser)?,
            ) {
                (Some(a), Some(b)) => Ok(Some((Box::new(a), Box::new(b)))),
                _ => Ok(None),
            }
        };
        let kind = match &predicate.kind {
            PredicateKind::Call {
                name,
                namespace,
                qualified,
                args,
            } => match self.resolve_values(args, traverser)? {
                Some(args) => PredicateKind::Call {
                    name,
                    namespace: *namespace,
                    qualified: *qualified,
                    args,
                },
                None => return Ok(None),
            },
            PredicateKind::And(a, b) => match pair(self, a, b)? {
                Some((a, b)) => PredicateKind::And(a, b),
                None => return Ok(None),
            },
            PredicateKind::Or(a, b) => match pair(self, a, b)? {
                Some((a, b)) => PredicateKind::Or(a, b),
                None => return Ok(None),
            },
            PredicateKind::Negate(inner) => match self.resolve_predicate(inner, traverser)? {
                Some(inner) => PredicateKind::Negate(Box::new(inner)),
                None => return Ok(None),
            },
        };

        Ok(Some(Predicate {
            kind,
            span: predicate.span,
        }))
    }

    /// Returns the traversers of `input`, followed by one traverser per argument of
    /// `inject`.
    pub(crate) fn inject_values(
        &mut self,
        step: &Step,
        mut input: Vec<Traverser>,
        sack: Option<&Object>,
    ) -> Result<Vec<Traverser>, EngineError> {
        input.retain(|t| !t.path.steps.is_empty());
        for arg in &step.args {
            let object = self.value(arg)?;
            input.push(Traverser::fresh(object, sack.cloned()));
        }

        Ok(input)
    }

    /// Returns an error if `count` traversers exceed the limit.
    pub(crate) fn check_count(&self, count: usize) -> Result<(), EngineError> {
        if count > self.limits.max_traversers {
            return Err(EngineError::new(
                EngineErrorKind::LimitExceeded,
                format!(
                    "a step produces more than {} traversers",
                    self.limits.max_traversers
                ),
            ));
        }

        Ok(())
    }

    /// Returns the largest number of `repeat` iterations.
    pub(crate) fn max_loops(&self) -> u32 {
        self.limits.max_loops
    }

    /// Returns the value of the variable `name`.
    pub(crate) fn param(&self, name: &str) -> Result<Object, EngineError> {
        self.params
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| invalid(format!("the variable `{name}` has no value")))
    }

    /// Returns the graph for reading.
    pub(crate) fn graph(&self) -> &dyn Graph {
        self.store.graph()
    }

    /// Returns the graph for writing.
    pub(crate) fn graph_mut(&mut self) -> Result<&mut dyn GraphMut, EngineError> {
        if self.read_only {
            return Err(EngineError::new(
                EngineErrorKind::ReadOnly,
                "`ReadOnlyStrategy` forbids changes to the graph",
            ));
        }

        self.store.graph_mut()
    }

    /// Returns the side effect `key`, if it exists.
    pub(crate) fn side_effect(&self, key: &str) -> Option<&Object> {
        self.side_effects
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// Returns the side effect `key`, created with `init` if it does not exist.
    pub(crate) fn side_effect_mut(
        &mut self,
        key: &str,
        init: impl FnOnce() -> Object,
    ) -> Result<&mut Object, EngineError> {
        if self.side_effect(key).is_none() {
            self.side_effects.push((key.to_string(), init()));
        }

        self.side_effects
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .ok_or_else(|| invalid(format!("the side effect `{key}` does not exist")))
    }
}

/// The two resolved operands of `and` or `or` in [`Interp::resolve_predicate`].
type PredicatePair = (Box<Predicate>, Box<Predicate>);

/// Returns true if `step` takes values in the positions where it has a traversal, so
/// that [`Interp::eval_resolved`] must run it.
fn resolves_traversals(step: &Step) -> bool {
    /// Returns true if `value` holds a traversal in a value position.
    fn holds_traversal(value: &Value) -> bool {
        match &value.kind {
            ValueKind::Traversal(_) => true,
            ValueKind::List(items) | ValueKind::Set(items) => items.iter().any(holds_traversal),
            ValueKind::Predicate(p) => predicate_holds_traversal(p),
            _ => false,
        }
    }

    /// Returns true if an argument of `predicate` holds a traversal.
    fn predicate_holds_traversal(predicate: &Predicate) -> bool {
        match &predicate.kind {
            PredicateKind::Call { args, .. } => args.iter().any(holds_traversal),
            PredicateKind::And(a, b) | PredicateKind::Or(a, b) => {
                predicate_holds_traversal(a) || predicate_holds_traversal(b)
            }
            PredicateKind::Negate(inner) => predicate_holds_traversal(inner),
        }
    }

    let literal_step = matches!(
        step.name,
        "has" | "hasLabel" | "hasId" | "hasKey" | "hasValue" | "is" | "V" | "E"
    );
    let predicate_arg = step.args.iter().any(|a| match &a.kind {
        ValueKind::Predicate(p) => predicate_holds_traversal(p),
        _ => false,
    });

    predicate_arg || (literal_step && step.args.iter().any(holds_traversal))
}

/// Adds `labels` to the last path object of each traverser of `traversers`.
fn label_all(mut traversers: Vec<Traverser>, labels: &[String]) -> Vec<Traverser> {
    if !labels.is_empty() {
        for traverser in &mut traversers {
            add_labels(traverser, labels);
        }
    }

    traversers
}

/// Adds `labels` to the last object of the path of `traverser`.
fn add_labels(traverser: &mut Traverser, labels: &[String]) {
    if traverser.path.steps.is_empty() {
        traverser
            .path
            .steps
            .push((traverser.object.clone(), Vec::new()));
    }

    if let Some((_, existing)) = traverser.path.steps.last_mut() {
        for label in labels {
            if !existing.contains(label) {
                existing.push(label.clone());
            }
        }
    }
}

/// Returns the traversers of `input` whose entry in `keep` is true.
fn retain(input: Vec<Traverser>, keep: &[bool]) -> Vec<Traverser> {
    input
        .into_iter()
        .zip(keep)
        .filter_map(|(t, &k)| k.then_some(t))
        .collect()
}

/// Applies the terminal method to the results.
fn terminate(
    terminal: Option<&Step>,
    mut objects: Vec<Object>,
    interp: &mut Interp<'_>,
) -> Result<Vec<Object>, EngineError> {
    let Some(step) = terminal else {
        return Ok(objects);
    };

    match step.name {
        "toList" | "toBulkSet" => Ok(objects),
        "iterate" => Ok(Vec::new()),
        "hasNext" => Ok(vec![Object::Bool(!objects.is_empty())]),
        "next" | "tryNext" => {
            let count = match step.args.first() {
                Some(arg) => usize::try_from(interp.integer(arg)?).unwrap_or(0),
                None => 1,
            };
            objects.truncate(count);
            Ok(objects)
        }
        "toSet" => {
            let mut set: Vec<Object> = Vec::new();
            for object in objects {
                if !set.contains(&object) {
                    set.push(object);
                }
            }

            Ok(set)
        }
        name => Err(unsupported(format!("the terminal method `{name}`"))),
    }
}

/// Returns an [`EngineErrorKind::Unsupported`] error about `what`.
pub(crate) fn unsupported(what: impl Into<String>) -> EngineError {
    EngineError::new(
        EngineErrorKind::Unsupported,
        format!("the engine does not run {}", what.into()),
    )
}

/// Returns an [`EngineErrorKind::Invalid`] error with `message`.
pub(crate) fn invalid(message: impl Into<String>) -> EngineError {
    EngineError::new(EngineErrorKind::Invalid, message)
}
