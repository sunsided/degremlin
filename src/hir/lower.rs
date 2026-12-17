//! The AST → HIR lowering pass.

use std::collections::{BTreeSet, HashMap};

use super::labels;
use super::rules::{self, Output};
use super::types::TraverserType;
use super::{HirModulator, HirQuery, HirStatement, HirStep, HirTraversal, Interner};
use crate::ast::build::suggest_name;
use crate::ast::predicate::PredicateKind;
use crate::ast::query::{Query, RootTraversal, Statement, StatementKind, Step, Traversal};
use crate::ast::value::{MapKey, Value, ValueKind};
use crate::error::{ErrorKind, GremlinError, Note, Severity};

/// Lowers `query`.
pub(super) fn lower(query: &Query) -> HirQuery {
    let mut lowerer = Lowerer::default();
    let statements = query
        .statements
        .iter()
        .map(|s| lowerer.statement(s))
        .collect();
    let mut diagnostics = lowerer.diagnostics;
    diagnostics.sort_by_key(|d| (d.span.start, d.span.end));

    HirQuery {
        statements,
        labels: lowerer.labels,
        diagnostics,
    }
}

/// The state of the lowering pass.
#[derive(Default)]
struct Lowerer {
    /// The interned labels of all statements.
    labels: Interner,
    /// The diagnostics found so far.
    diagnostics: Vec<GremlinError>,
    /// The labels and side-effect keys that the current statement defines.
    defined: BTreeSet<String>,
    /// The joined type of every step labeled so far in the current statement.
    label_types: HashMap<String, TraverserType>,
}

/// A main step with the modulators that belong to it.
struct Unit<'a> {
    /// The step that processes traversers. `None` for modulators without a
    /// step before them, which then stand alone.
    main: Option<&'a Step>,
    /// The modulators of the step, in source order.
    modulators: Vec<&'a Step>,
}

impl Lowerer {
    /// Lowers one query.
    fn statement(&mut self, statement: &Statement) -> HirStatement {
        self.defined = labels::defined_keys(statement);
        self.label_types.clear();
        let (traversal, terminal) = match &statement.kind {
            StatementKind::Traversal(t) => {
                (Some(self.root(t)), t.terminal.as_ref().map(|s| s.name))
            }
            _ => (None, None),
        };

        HirStatement {
            traversal,
            terminal,
            span: statement.span,
        }
    }

    /// Lowers a traversal from `g`. Its spawn step receives no traversers,
    /// which the analysis treats as unknown.
    fn root(&mut self, traversal: &RootTraversal) -> HirTraversal {
        let steps: Vec<&Step> = std::iter::once(&traversal.start)
            .chain(&traversal.steps)
            .collect();
        let (steps, output) = self.chain(&steps, TraverserType::Unknown);

        HirTraversal {
            steps,
            input: TraverserType::Unknown,
            output,
            span: traversal.span,
        }
    }

    /// Lowers a nested traversal whose traversers have type `input`.
    fn nested(&mut self, traversal: &Traversal, input: TraverserType) -> HirTraversal {
        let steps: Vec<&Step> = traversal.steps.iter().collect();
        let (steps, output) = self.chain(&steps, input);

        HirTraversal {
            steps,
            input,
            output,
            span: traversal.span,
        }
    }

    /// Lowers a list of steps whose first step receives `input`. Returns the
    /// lowered steps and the output type of the last one.
    fn chain(&mut self, steps: &[&Step], input: TraverserType) -> (Vec<HirStep>, TraverserType) {
        let mut current = input;
        let mut out = Vec::new();
        for unit in group(steps) {
            let step = self.unit(&unit, current);
            current = if is_infix_connective(&step) {
                input
            } else {
                step.output
            };
            out.push(step);
        }

        (out, current)
    }

    /// Lowers one step with its modulators.
    fn unit(&mut self, unit: &Unit<'_>, input: TraverserType) -> HirStep {
        let Some(main) = unit.main.or_else(|| unit.modulators.first().copied()) else {
            return empty_step(input);
        };
        let modulators: Vec<&Step> = unit
            .modulators
            .iter()
            .copied()
            .filter(|m| !std::ptr::eq(*m, main))
            .collect();

        self.check_requirement(main, input);
        let children = self.children(&main.args, input);
        let lowered_modulators: Vec<HirModulator> = modulators
            .iter()
            .filter(|m| m.name != "as")
            .map(|m| self.modulator(main, m, input))
            .collect();
        let output = self.output(main, input, &children, &lowered_modulators);
        let step_labels = self.apply_labels(&modulators, output);
        for step in std::iter::once(main).chain(modulators.iter().copied()) {
            self.check_keys(step, input);
        }

        HirStep {
            name: main.name,
            args: main.args.clone(),
            input,
            output,
            labels: step_labels,
            modulators: lowered_modulators,
            children,
            name_span: main.name_span,
            span: main.span,
        }
    }

    /// Lowers a modulator of `main`, whose traversers have type `input`.
    fn modulator(&mut self, main: &Step, modulator: &Step, input: TraverserType) -> HirModulator {
        let child_input = if modulator.name == "by" && !by_sees_input(main) {
            TraverserType::Unknown
        } else {
            input
        };

        HirModulator {
            name: modulator.name,
            args: modulator.args.clone(),
            children: self.children(&modulator.args, child_input),
            span: modulator.span,
        }
    }

    /// Lowers the traversals nested anywhere in `args`. Anonymous traversals
    /// receive `input`; complete traversals from `g` start afresh.
    fn children(&mut self, args: &[Value], input: TraverserType) -> Vec<HirTraversal> {
        let mut out = Vec::new();
        for arg in args {
            self.collect_children(arg, input, &mut out);
        }

        out
    }

    /// Adds the lowered traversals inside `value` to `out`.
    fn collect_children(
        &mut self,
        value: &Value,
        input: TraverserType,
        out: &mut Vec<HirTraversal>,
    ) {
        match &value.kind {
            ValueKind::Traversal(t) => out.push(self.nested(t, input)),
            ValueKind::TerminatedTraversal(t) => out.push(self.root(t)),
            ValueKind::List(items) | ValueKind::Set(items) => {
                for item in items {
                    self.collect_children(item, input, out);
                }
            }
            ValueKind::Map(entries) => {
                for entry in entries {
                    if let MapKey::Value { value: key, .. } = &entry.key {
                        self.collect_children(key, input, out);
                    }

                    self.collect_children(&entry.value, input, out);
                }
            }
            ValueKind::CardinalityValue { value: inner, .. } => {
                self.collect_children(inner, input, out);
            }
            ValueKind::Predicate(p) => self.predicate_children(p, input, out),
            ValueKind::Strategy(s) => {
                for option in s.config.iter().flatten() {
                    self.collect_children(&option.value, TraverserType::Unknown, out);
                }
            }
            _ => {}
        }
    }

    /// Adds the lowered traversals inside a predicate to `out`.
    fn predicate_children(
        &mut self,
        predicate: &crate::ast::Predicate,
        input: TraverserType,
        out: &mut Vec<HirTraversal>,
    ) {
        match &predicate.kind {
            PredicateKind::Call { args, .. } => {
                for arg in args {
                    self.collect_children(arg, input, out);
                }
            }
            PredicateKind::And(left, right) | PredicateKind::Or(left, right) => {
                self.predicate_children(left, input, out);
                self.predicate_children(right, input, out);
            }
            PredicateKind::Negate(inner) => self.predicate_children(inner, input, out),
        }
    }

    /// Returns the output type of `main`.
    fn output(
        &self,
        main: &Step,
        input: TraverserType,
        children: &[HirTraversal],
        modulators: &[HirModulator],
    ) -> TraverserType {
        match rules::output(main, input) {
            Output::Fixed(t) => t,
            Output::Identity if has_local_scope(main) => TraverserType::Unknown,
            Output::Identity => input,
            Output::Children => branch_output(main, input, children, modulators),
            Output::InputOrChildren => TraverserType::join_all(
                std::iter::once(input).chain(children.iter().map(|c| c.output)),
            ),
            Output::Select if modulators.iter().any(|m| m.name == "by") => TraverserType::Unknown,
            Output::Select => self.select_output(main, input),
        }
    }

    /// Returns the output type of `select`: the type of the labeled step
    /// for one key read from an element, a map for several keys, and
    /// unknown otherwise.
    fn select_output(&self, select: &Step, input: TraverserType) -> TraverserType {
        let keys: Vec<&str> = select.args.iter().filter_map(Value::as_str).collect();
        let pop_all = select
            .args
            .iter()
            .any(|a| a.as_enum().is_some_and(|e| e.name == "all"));
        match keys.as_slice() {
            [_, _, ..] => TraverserType::Map,
            [_] if pop_all => TraverserType::List,
            [key] if input.is_element_like() || input == TraverserType::Path => self
                .label_types
                .get(*key)
                .copied()
                .unwrap_or(TraverserType::Unknown),
            _ => TraverserType::Unknown,
        }
    }

    /// Records the labels of the `as` modulators, which label traversers of
    /// type `output`. Returns their ids.
    fn apply_labels(&mut self, modulators: &[&Step], output: TraverserType) -> Vec<super::LabelId> {
        let names: Vec<String> = modulators
            .iter()
            .filter(|m| m.name == "as")
            .flat_map(|m| m.args.iter().filter_map(Value::as_str))
            .map(str::to_string)
            .collect();
        let mut ids = Vec::with_capacity(names.len());
        for name in names {
            let joined = self
                .label_types
                .get(&name)
                .map_or(output, |t| t.join(output));
            self.label_types.insert(name.clone(), joined);
            ids.push(self.labels.intern(&name));
        }

        ids
    }

    /// Reports an error if `step` cannot process traversers of `input`.
    fn check_requirement(&mut self, step: &Step, input: TraverserType) {
        let requirement = rules::requirement(step);
        if requirement.accepts(input) {
            return;
        }

        let mut err = GremlinError::new(
            ErrorKind::TypeMismatch {
                step: step.name,
                expected: requirement.describe(),
                found: input.as_str(),
            },
            step.name_span,
        );
        if let Some(fix) = rules::conversion_hint(step, input) {
            err.notes.push(Note::help(format!(
                "insert `.{fix}()` before `.{}(…)`",
                step.name
            )));
        }

        self.diagnostics.push(err);
    }

    /// Warns about keys of `step` that no step of the statement defines.
    fn check_keys(&mut self, step: &Step, input: TraverserType) {
        let map_input = matches!(
            input,
            TraverserType::Map | TraverserType::Unknown | TraverserType::List
        );
        if map_input && labels::may_read_map_keys(step) {
            return;
        }

        for key in labels::referenced_keys(step) {
            let Some(name) = key.as_str() else { continue };
            if self.defined.contains(name) {
                continue;
            }

            let mut warning = GremlinError::new(
                ErrorKind::UnresolvedLabel {
                    label: name.to_string(),
                },
                key.span,
            )
            .with_severity(Severity::Warning);
            if let Some(best) = suggest_name(name, self.defined.iter().map(String::as_str)) {
                warning
                    .notes
                    .push(Note::help(format!("did you mean `{best}`?")));
            }

            self.diagnostics.push(warning);
        }
    }
}

/// Groups `steps` into main steps with their modulators.
///
/// A modulator belongs to the step before it. `emit`, `until` and `times`
/// may also come before the `repeat` they modify: they belong to the next
/// `repeat` when no `repeat` comes before them.
fn group<'a>(steps: &[&'a Step]) -> Vec<Unit<'a>> {
    let mut units: Vec<Unit<'a>> = Vec::new();
    let mut deferred: Vec<&'a Step> = Vec::new();
    for (i, &step) in steps.iter().enumerate() {
        if !rules::is_modulator(step) {
            units.push(Unit {
                main: Some(step),
                modulators: std::mem::take(&mut deferred),
            });
            continue;
        }

        let after_repeat = units
            .last()
            .and_then(|u| u.main)
            .is_some_and(|m| m.name == "repeat");
        if rules::is_loop_modulator(step.name)
            && !after_repeat
            && next_main_is_repeat(&steps[i + 1..])
        {
            deferred.push(step);
            continue;
        }

        match units.last_mut() {
            Some(unit) => unit.modulators.push(step),
            None => units.push(Unit {
                main: None,
                modulators: vec![step],
            }),
        }
    }

    if !deferred.is_empty() {
        units.push(Unit {
            main: None,
            modulators: deferred,
        });
    }

    units
}

/// Returns true for the infix `and()` and `or()` of `where(a.and().b)`. The
/// steps after it start again from the input of the traversal.
fn is_infix_connective(step: &HirStep) -> bool {
    matches!(step.name, "and" | "or") && step.args.is_empty()
}

/// Returns true if the first step of `rest` that is no modulator is
/// `repeat`.
fn next_main_is_repeat(rest: &[&Step]) -> bool {
    rest.iter()
        .find(|s| !rules::is_modulator(s))
        .is_some_and(|s| s.name == "repeat")
}

/// Returns true if the `by` modulators of `main` see the traversers that
/// enter `main`. For other steps, such as `path` or `select`, `by` sees the
/// objects that the step collects, whose type is unknown. So does `by` of a
/// step with local scope, which sees the elements of a collection, and `by`
/// of `dedup('a')`, which sees the labeled objects.
fn by_sees_input(main: &Step) -> bool {
    let reads_labels = main.name == "dedup" && main.args.iter().any(|a| a.as_str().is_some());
    let reads_input = matches!(
        main.name,
        "order" | "group" | "groupCount" | "project" | "dedup" | "sample" | "aggregate"
    );

    reads_input && !reads_labels && !has_local_scope(main)
}

/// Returns true if `step` has the argument `local` (`Scope.local`): it then
/// works on the elements of each collection traverser, such as
/// `limit(local, 1)`, and its output type is unknown.
fn has_local_scope(step: &Step) -> bool {
    step.args
        .iter()
        .any(|a| a.as_enum().is_some_and(|e| e.name == "local"))
}

/// Returns the output type of a branching step: the join of its branches.
fn branch_output(
    main: &Step,
    input: TraverserType,
    children: &[HirTraversal],
    modulators: &[HirModulator],
) -> TraverserType {
    let option_outputs = modulators
        .iter()
        .filter(|m| m.name == "option")
        .filter_map(|m| m.children.last())
        .map(|c| c.output);
    let types: Vec<TraverserType> = match main.name {
        "choose" => choose_branches(main, input, children)
            .into_iter()
            .chain(option_outputs)
            .collect(),
        "branch" => option_outputs.collect(),
        _ => children.iter().map(|c| c.output).collect(),
    };

    TraverserType::join_all(types)
}

/// Returns the output types of the branches of `choose`, without its
/// condition. A missing false branch passes the input through.
fn choose_branches(
    choose: &Step,
    input: TraverserType,
    children: &[HirTraversal],
) -> Vec<TraverserType> {
    let condition_is_traversal = choose
        .args
        .first()
        .is_some_and(|a| a.as_traversal().is_some());
    let branches: Vec<TraverserType> = children
        .iter()
        .skip(usize::from(condition_is_traversal))
        .map(|c| c.output)
        .collect();
    match branches.len() {
        0 => Vec::new(),
        1 => vec![branches[0], input],
        _ => branches,
    }
}

/// Returns a placeholder step for an empty unit, which `group` never makes.
fn empty_step(input: TraverserType) -> HirStep {
    HirStep {
        name: "identity",
        args: Vec::new(),
        input,
        output: input,
        labels: Vec::new(),
        modulators: Vec::new(),
        children: Vec::new(),
        name_span: crate::error::Span::default(),
        span: crate::error::Span::default(),
    }
}
