//! The steps that run nested traversals: `union`, `choose`, `coalesce`, `optional`,
//! `local`, `sideEffect`, `branch` and `repeat`.
//!
//! `repeat` runs its body in rounds over all traversers in the loop:
//!
//! ```mermaid
//! flowchart TD
//!     enter[enter: push loop counter] --> before{until or times before?}
//!     before -- passes --> exit[exit: pop counter]
//!     before -- fails --> emitb[emit before: copy out]
//!     emitb --> body[run body, count loop]
//!     body --> after{until or times after?}
//!     after -- passes --> exit
//!     after -- fails --> emita[emit after: copy out] --> before
//! ```

use super::{Interp, Mods, Traverser, invalid};
use crate::ast::{EnumKind, Step, Traversal, Value, ValueKind};
use crate::engine::object::Object;
use crate::engine::{EngineError, EngineErrorKind};

/// Runs `step` if it is a branch step. Returns `None` if it is not one.
pub(super) fn eval(
    interp: &mut Interp<'_>,
    step: &Step,
    mods: &Mods<'_>,
    input: Vec<Traverser>,
) -> Option<Result<Vec<Traverser>, EngineError>> {
    let result = match step.name {
        "union" => interp.union(step, &input),
        "coalesce" => per_traverser(interp, &input, |i, t| i.coalesce(step, t)),
        "optional" => per_traverser(interp, &input, |i, t| {
            let results = i.run_arg(step, 0, t)?;
            Ok(if results.is_empty() {
                vec![t.clone()]
            } else {
                results
            })
        }),
        "local" => per_traverser(interp, &input, |i, t| i.run_arg(step, 0, t)),
        "sideEffect" => per_traverser(interp, &input, |i, t| {
            i.run_arg(step, 0, t)?;
            Ok(vec![t.clone()])
        }),
        "choose" | "branch" => interp.route(step, mods, input),
        "repeat" => interp.repeat(step, mods, input),
        _ => return None,
    };

    Some(result)
}

/// Returns the traversal argument `index` of `step`.
fn traversal_arg(step: &Step, index: usize) -> Result<&Traversal, EngineError> {
    step.args
        .get(index)
        .and_then(Value::as_traversal)
        .ok_or_else(|| {
            invalid(format!(
                "`{}` expects a traversal as argument {index}",
                step.name
            ))
        })
}

/// Runs `f` on each traverser of `input` and joins the results.
fn per_traverser(
    interp: &mut Interp<'_>,
    input: &[Traverser],
    mut f: impl FnMut(&mut Interp<'_>, &Traverser) -> Result<Vec<Traverser>, EngineError>,
) -> Result<Vec<Traverser>, EngineError> {
    let mut output = Vec::new();
    for traverser in input {
        output.extend(f(interp, traverser)?);
        interp.check_count(output.len())?;
    }

    Ok(output)
}

/// The test of an `until` or `emit` modulator, or of a `choose` condition.
enum Condition<'a> {
    /// Always true: `emit()`.
    Always,
    /// The traversal gives a result.
    Traversal(&'a Traversal),
    /// The object satisfies the predicate.
    Predicate(&'a Value),
    /// The loop counter reached the count: `times(n)`.
    Times(u32),
}

impl Interp<'_> {
    /// Runs the traversal argument `index` of `step` on `traverser`.
    fn run_arg(
        &mut self,
        step: &Step,
        index: usize,
        traverser: &Traverser,
    ) -> Result<Vec<Traverser>, EngineError> {
        let traversal = traversal_arg(step, index)?;
        self.eval_child(traversal, vec![traverser.clone()])
    }

    /// Runs `union`: each branch on all traversers, the results in branch order.
    fn union(&mut self, step: &Step, input: &[Traverser]) -> Result<Vec<Traverser>, EngineError> {
        let mut output = Vec::new();
        for index in 0..step.args.len() {
            let traversal = traversal_arg(step, index)?;
            output.extend(self.eval_child(traversal, input.to_vec())?);
            self.check_count(output.len())?;
        }

        Ok(output)
    }

    /// Runs `coalesce`: the results of the first branch that gives results.
    fn coalesce(
        &mut self,
        step: &Step,
        traverser: &Traverser,
    ) -> Result<Vec<Traverser>, EngineError> {
        for index in 0..step.args.len() {
            let results = self.run_arg(step, index, traverser)?;
            if !results.is_empty() {
                return Ok(results);
            }
        }

        Ok(Vec::new())
    }

    /// Runs `choose` and `branch`. Each traverser goes to zero or more branch bodies.
    /// Each body then runs once on all of its traversers, so a barrier in a body sees
    /// all of them.
    fn route(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let mut bodies: Vec<(&Traversal, Vec<Traverser>)> = Vec::new();
        let mut output = Vec::new();
        for traverser in input {
            let targets = if step.name == "choose" && step.args.len() > 1 {
                self.choose_target(step, &traverser)?.into_iter().collect()
            } else {
                self.option_targets(step, mods, &traverser)?
            };
            match targets.as_slice() {
                [] if step.name == "choose" => output.push(traverser),
                _ => {
                    for body in targets {
                        match bodies.iter_mut().find(|(b, _)| std::ptr::eq(*b, body)) {
                            Some((_, group)) => group.push(traverser.clone()),
                            None => bodies.push((body, vec![traverser.clone()])),
                        }
                    }
                }
            }
        }

        for (body, group) in bodies {
            output.extend(self.eval_child(body, group)?);
            self.check_count(output.len())?;
        }

        Ok(output)
    }

    /// Returns the branch of `choose(condition, then, else)` for `traverser`, or
    /// `None` to pass it through.
    fn choose_target<'s>(
        &mut self,
        step: &'s Step,
        traverser: &Traverser,
    ) -> Result<Option<&'s Traversal>, EngineError> {
        let condition = match step.args.first().map(|a| &a.kind) {
            Some(ValueKind::Traversal(t)) => Condition::Traversal(t),
            Some(ValueKind::Predicate(_)) => match step.args.first() {
                Some(value) => Condition::Predicate(value),
                None => Condition::Always,
            },
            _ => return Err(invalid("`choose` expects a traversal or a predicate")),
        };

        let branch = if self.test(&condition, traverser)? {
            1
        } else {
            2
        };
        match step.args.get(branch) {
            Some(value) => value
                .as_traversal()
                .map(Some)
                .ok_or_else(|| invalid("`choose` expects traversal branches")),
            None => Ok(None),
        }
    }

    /// Returns the bodies of the `option` modulators of `choose(t)` or `branch(t)`
    /// that match `traverser`: the first match for `choose`, all matches for
    /// `branch`. `Pick.none` applies if no option matches, and `Pick.unproductive` if
    /// `t` gives no result.
    fn option_targets<'s>(
        &mut self,
        step: &Step,
        mods: &Mods<'s>,
        traverser: &Traverser,
    ) -> Result<Vec<&'s Traversal>, EngineError> {
        let choice = match step.args.first() {
            Some(Value {
                kind: ValueKind::Traversal(t),
                ..
            }) => self
                .eval_child(t, vec![traverser.clone()])?
                .into_iter()
                .next()
                .map(|t| t.object),
            Some(arg) => self.project_value(arg, traverser)?,
            None => return Err(invalid(format!("`{}` needs an argument", step.name))),
        };

        let all = step.name == "branch";
        let mut targets = Vec::new();
        let mut none = None;
        let mut unproductive = None;
        for option in &mods.options {
            let (Some(key), Some(body)) = (
                option.args.first(),
                option.args.get(1).and_then(Value::as_traversal),
            ) else {
                continue;
            };
            let pick = key
                .as_enum()
                .filter(|e| e.kind == EnumKind::Pick)
                .map(|e| e.name);
            let hit = match (pick, &choice) {
                (Some("none"), _) => {
                    none = Some(body);
                    false
                }
                (Some("unproductive"), _) => {
                    unproductive = Some(body);
                    false
                }
                (Some("any"), Some(_)) => true,
                (Some(_), _) | (None, None) => false,
                (None, Some(choice)) => self.option_matches(key, choice, traverser)?,
            };
            if hit && (all || targets.is_empty()) {
                targets.push(body);
            }
        }

        if targets.is_empty() {
            let fallback = if choice.is_some() { none } else { unproductive };
            targets.extend(fallback);
        }

        Ok(targets)
    }

    /// Returns true if the option key `key` matches the choice `choice`.
    fn option_matches(
        &mut self,
        key: &Value,
        choice: &Object,
        traverser: &Traverser,
    ) -> Result<bool, EngineError> {
        match &key.kind {
            ValueKind::Predicate(_) => Ok(self.predicate_or_eq(key)?.test(choice) == Some(true)),
            ValueKind::Traversal(t) => Ok(!self.eval_child(t, vec![traverser.clone()])?.is_empty()),
            _ => Ok(self.value(key)?.compares_equal(choice)),
        }
    }

    /// Returns true if `traverser` passes `condition`.
    fn test(
        &mut self,
        condition: &Condition<'_>,
        traverser: &Traverser,
    ) -> Result<bool, EngineError> {
        match condition {
            Condition::Always => Ok(true),
            Condition::Traversal(t) => self.where_traversal(t, traverser),
            Condition::Predicate(value) => {
                Ok(self.predicate_or_eq(value)?.test(&traverser.object) == Some(true))
            }
            Condition::Times(n) => Ok(traverser.loops.last().is_some_and(|count| count >= n)),
        }
    }

    /// Returns the condition of an `until`, `emit` or `times` modulator.
    fn condition<'s>(&self, modulator: &'s Step) -> Result<Condition<'s>, EngineError> {
        if modulator.name == "times" {
            let count = match modulator.args.first() {
                Some(arg) => u32::try_from(self.integer(arg)?.max(0)).unwrap_or(u32::MAX),
                None => 0,
            };
            return Ok(Condition::Times(count));
        }

        Ok(match modulator.args.first() {
            None => Condition::Always,
            Some(Value {
                kind: ValueKind::Traversal(t),
                ..
            }) => Condition::Traversal(t),
            Some(value) => Condition::Predicate(value),
        })
    }

    /// Runs `repeat(body)` with its `times`, `until` and `emit` modulators.
    ///
    /// The rounds run on all traversers at once, so the step sets the loop counters
    /// itself after each round. A reducing step in the body, such as `fold`, makes new
    /// traversers without counters, so the counters cannot come from the body.
    fn repeat(
        &mut self,
        step: &Step,
        mods: &Mods<'_>,
        input: Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let spec = self.loop_spec(step, mods)?;
        let outer = input.first().map(|t| t.loops.clone()).unwrap_or_default();
        let counters = |round: u32| outer.iter().copied().chain([round]).collect::<Vec<u32>>();
        let mut frontier: Vec<Traverser> = input
            .into_iter()
            .map(|mut t| {
                t.loops = counters(0);
                t
            })
            .collect();
        let mut output = Vec::new();
        let mut round = 0_u32;
        while !frontier.is_empty() {
            let entering = self.gate(&spec, frontier, true, &mut output)?;
            if round >= self.max_loops() {
                return Err(EngineError::new(
                    EngineErrorKind::LimitExceeded,
                    format!("`repeat` runs more than {} loops", self.max_loops()),
                ));
            }

            round = round.saturating_add(1);
            let mut results = self.eval_child(spec.body, entering)?;
            for traverser in &mut results {
                traverser.loops = counters(round);
            }

            frontier = self.gate(&spec, results, false, &mut output)?;
            self.check_count(output.len().saturating_add(frontier.len()))?;
        }

        Ok(output)
    }

    /// Returns the body and the modulator conditions of a `repeat` step.
    fn loop_spec<'s>(&self, step: &'s Step, mods: &Mods<'s>) -> Result<LoopSpec<'s>, EngineError> {
        let body = step
            .args
            .iter()
            .find_map(Value::as_traversal)
            .ok_or_else(|| invalid("`repeat` expects a traversal"))?;
        if body.steps.iter().any(|s| s.name == "inject") {
            return Err(invalid("`inject` cannot be a step of a `repeat` body"));
        }

        let (exit, exit_before) = match (mods.until, mods.times) {
            (Some((until, before)), _) => (Some(self.condition(until)?), before),
            (None, Some(times)) => (
                Some(self.condition(times)?),
                times.span.start < step.span.start,
            ),
            (None, None) => (None, false),
        };
        let emitting = match mods.emit {
            Some((modulator, first)) => Some((self.condition(modulator)?, first)),
            None => None,
        };

        Ok(LoopSpec {
            body,
            exit,
            exit_before,
            emit: emitting,
        })
    }

    /// Applies the exit and emit conditions of `spec` that run `before` the body, or
    /// after it. Leaving and emitted traversers go to `output`. Returns the traversers
    /// that stay in the loop.
    fn gate(
        &mut self,
        spec: &LoopSpec<'_>,
        traversers: Vec<Traverser>,
        before: bool,
        output: &mut Vec<Traverser>,
    ) -> Result<Vec<Traverser>, EngineError> {
        let mut staying = Vec::with_capacity(traversers.len());
        for traverser in traversers {
            if spec.exit_before == before
                && let Some(exit) = &spec.exit
                && self.test(exit, &traverser)?
            {
                output.push(leave(traverser));
                continue;
            }

            if let Some((emit, emit_before)) = &spec.emit
                && *emit_before == before
                && self.test(emit, &traverser)?
            {
                output.push(leave(traverser.clone()));
            }
            staying.push(traverser);
        }

        Ok(staying)
    }
}

/// The body and the modulator conditions of one `repeat` step.
struct LoopSpec<'s> {
    /// The traversal that each round runs.
    body: &'s Traversal,
    /// The exit condition of `until` or `times`, if any.
    exit: Option<Condition<'s>>,
    /// True if the exit condition comes before `repeat`, so that it runs before each
    /// round.
    exit_before: bool,
    /// The `emit` condition, and true if it runs before each round.
    emit: Option<(Condition<'s>, bool)>,
}

/// Returns `traverser` with the loop counter of the innermost `repeat` removed.
fn leave(mut traverser: Traverser) -> Traverser {
    traverser.loops.pop();
    traverser
}
