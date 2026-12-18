//! The source methods of `g`, such as `withSideEffect` and `withStrategies`.

use super::{Interp, invalid, unsupported};
use crate::ast::{EnumKind, Step, Value, ValueKind};
use crate::engine::EngineError;

/// The strategies that only change how `TinkerPop` runs a traversal, not its results.
/// The engine accepts them and does nothing.
const NO_OP_STRATEGIES: &[&str] = &[
    "AdjacentToIncidentStrategy",
    "ByModulatorOptimizationStrategy",
    "ComputerVerificationStrategy",
    "ConnectiveStrategy",
    "CountStrategy",
    "EarlyLimitStrategy",
    "FilterRankingStrategy",
    "IdentityRemovalStrategy",
    "IncidentToAdjacentStrategy",
    "InlineFilterStrategy",
    "LazyBarrierStrategy",
    "MatchPredicateStrategy",
    "MessagePassingReductionStrategy",
    "OptionsStrategy",
    "OrderLimitStrategy",
    "PathProcessorStrategy",
    "PathRetractionStrategy",
    "ProfileStrategy",
    "ReferenceElementStrategy",
    "RepeatUnrollStrategy",
    "StandardVerificationStrategy",
];

impl Interp<'_> {
    /// Applies the source methods, such as `withSideEffect`.
    ///
    /// # Errors
    ///
    /// Returns an error for a source method or a strategy that changes the results in
    /// a way that the engine does not support, such as `SubgraphStrategy`.
    pub(super) fn apply_source_methods(&mut self, methods: &[Step]) -> Result<(), EngineError> {
        for method in methods {
            match method.name {
                "withSideEffect" => self.with_side_effect(method)?,
                "withSack" => self.sack = Some(self.arg(method, 0)?),
                "withStrategies" => {
                    for arg in &method.args {
                        self.with_strategy(arg)?;
                    }
                }
                "withoutStrategies" | "withBulk" | "withPath" | "with" => {}
                name => return Err(unsupported(format!("the source method `{name}`"))),
            }
        }

        Ok(())
    }

    /// Applies `withSideEffect(key, value)` or `withSideEffect(key, value, operator)`.
    fn with_side_effect(&mut self, method: &Step) -> Result<(), EngineError> {
        let key = self.string_arg(method, 0)?;
        let value = self.arg(method, 1)?;
        if let Some(operator) = method
            .args
            .get(2)
            .and_then(Value::as_enum)
            .filter(|e| e.kind == EnumKind::Operator)
        {
            self.reducers.push((key.clone(), operator.name));
        }

        self.side_effects.push((key, value));
        Ok(())
    }

    /// Applies one strategy of `withStrategies`.
    fn with_strategy(&mut self, arg: &Value) -> Result<(), EngineError> {
        let class = match &arg.kind {
            ValueKind::Strategy(strategy) => strategy.class.as_str(),
            ValueKind::Class(class) => class.as_str(),
            _ => return Err(invalid("`withStrategies` expects strategies")),
        };

        match class {
            "ReadOnlyStrategy" => self.read_only = true,
            "ProductiveByStrategy" => self.productive_by = true,
            class if NO_OP_STRATEGIES.contains(&class) => {}
            class => return Err(unsupported(format!("the strategy `{class}`"))),
        }

        Ok(())
    }

    /// Returns the operator of the side effect `key`, if `withSideEffect` gave one.
    pub(crate) fn reducer(&self, key: &str) -> Option<&'static str> {
        self.reducers
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, op)| *op)
    }

    /// Returns true if `ProductiveByStrategy` is active.
    pub(crate) fn productive_by(&self) -> bool {
        self.productive_by
    }
}
