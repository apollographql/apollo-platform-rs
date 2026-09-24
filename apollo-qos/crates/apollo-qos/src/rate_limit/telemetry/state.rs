//! The instruments of a rate-limit state: the `apollo.qos.rate_limit.max` and
//! `apollo.qos.rate_limit.period` gauges of its configured budgets, and the
//! `apollo.qos.rate_limit.key.count` and `apollo.qos.rate_limit.evictions` instruments of its
//! local budgets.

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::StringValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Meter;
use opentelemetry::metrics::ObservableGauge;
use opentelemetry::metrics::ObservableUpDownCounter;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use super::POLICY_CLASS_ATTR;
use super::RATE_CLASS_ATTR;
use super::SCOPE_ATTR;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::layer::DecidedBy;
use crate::rate_limit::layer::classes::ClassLabels;

const MODE_ATTR: &str = "apollo.qos.rate_limit.mode";
const DECIDED_BY_ATTR: &str = "apollo.qos.rate_limit.decided_by";

/// One budget an active configuration can use, as its configured-budget gauges report it.
#[derive(Debug, Clone)]
pub(crate) struct ConfiguredBudget {
    pub(crate) mode: Mode,
    pub(crate) classes: ClassLabels,
    /// Which budget this is: a local limit's, a global limit's, or a global limit's local
    /// fallback.
    pub(crate) source: DecidedBy,
    pub(crate) rate: RateConfig,
}

/// The entries one local budget map holds, with the policy class it was created with.
pub(crate) struct MapOccupancy {
    pub(crate) mode: Mode,
    pub(crate) policy_class: StringValue,
    pub(crate) entries: u64,
}

/// The observable instruments of one state. Dropping them stops their observation.
pub(crate) struct StateInstruments {
    _max: ObservableGauge<u64>,
    _period: ObservableGauge<f64>,
    _key_count: ObservableUpDownCounter<i64>,
}

impl StateInstruments {
    /// Observe the gauges of the `budgets` and the occupancy of the maps in `occupancy` at each
    /// collection.
    pub(crate) fn new<B, O>(budgets: B, occupancy: O) -> Self
    where
        B: Fn() -> Vec<ConfiguredBudget> + Clone + Send + Sync + 'static,
        O: Fn() -> Vec<MapOccupancy> + Send + Sync + 'static,
    {
        let meter = meter();
        let max = meter
            .u64_observable_gauge("apollo.qos.rate_limit.max")
            .with_description("Configured maximum allowance for one quota key")
            .with_unit("{request}")
            .with_callback({
                let budgets = budgets.clone();
                move |observer| {
                    for (attributes, rate) in unambiguous(budgets()) {
                        observer.observe(u64::from(rate.max()), &attributes);
                    }
                }
            })
            .build();
        let period = meter
            .f64_observable_gauge("apollo.qos.rate_limit.period")
            .with_description("Configured full-refill period of one quota key's allowance")
            .with_unit("s")
            .with_callback(move |observer| {
                for (attributes, rate) in unambiguous(budgets()) {
                    observer.observe(rate.per().as_secs_f64(), &attributes);
                }
            })
            .build();
        let key_count = meter
            .i64_observable_up_down_counter("apollo.qos.rate_limit.key.count")
            .with_description("Entries currently held in local quota maps")
            .with_unit("{key}")
            .with_callback(move |observer| {
                let mut classes: HashMap<(Mode, StringValue), u64> = HashMap::new();
                for map in occupancy() {
                    *classes.entry((map.mode, map.policy_class)).or_default() += map.entries;
                }
                for ((mode, policy_class), entries) in classes {
                    let entries = i64::try_from(entries).unwrap_or(i64::MAX);
                    observer.observe(entries, &map_attributes(mode, policy_class));
                }
            })
            .build();
        Self {
            _max: max,
            _period: period,
            _key_count: key_count,
        }
    }
}

/// Counts live local budget entries evicted before their spend expired, on
/// `apollo.qos.rate_limit.evictions`.
#[derive(Clone)]
pub(crate) struct EvictionCounter {
    counter: Counter<u64>,
}

impl EvictionCounter {
    pub(crate) fn new() -> Self {
        let counter = meter()
            .u64_counter("apollo.qos.rate_limit.evictions")
            .with_description("Live quota entries evicted before their spend expired")
            .with_unit("{eviction}")
            .build();
        Self { counter }
    }

    /// Record one eviction from a map of `mode` created with `policy_class`.
    pub(crate) fn record(&self, mode: Mode, policy_class: &StringValue) {
        self.counter
            .add(1, &map_attributes(mode, policy_class.clone()));
    }
}

fn meter() -> Meter {
    opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone())
}

/// The attributes and rate of each distinct gauge attribute set whose budgets all have the same
/// rate. A set with conflicting rates is left out, since no single value describes it.
fn unambiguous(budgets: Vec<ConfiguredBudget>) -> Vec<(Vec<KeyValue>, RateConfig)> {
    let mut sets: HashMap<(Mode, ClassLabels, DecidedBy), Option<RateConfig>> = HashMap::new();
    for budget in budgets {
        match sets.entry((budget.mode, budget.classes, budget.source)) {
            Entry::Vacant(set) => {
                set.insert(Some(budget.rate));
            }
            Entry::Occupied(mut set) => {
                if set.get().as_ref() != Some(&budget.rate) {
                    set.insert(None);
                }
            }
        }
    }
    sets.into_iter()
        .filter_map(|((mode, classes, source), rate)| {
            let (scope, decided_by) = match source {
                DecidedBy::Local => ("local", "local"),
                DecidedBy::Global => ("global", "global"),
                DecidedBy::Fallback => ("global", "fallback"),
            };
            let attributes = vec![
                mode_attribute(mode),
                KeyValue::new(POLICY_CLASS_ATTR, classes.policy_class),
                KeyValue::new(RATE_CLASS_ATTR, classes.rate_class),
                KeyValue::new(SCOPE_ATTR, scope),
                KeyValue::new(DECIDED_BY_ATTR, decided_by),
            ];
            Some((attributes, rate?))
        })
        .collect()
}

fn map_attributes(mode: Mode, policy_class: StringValue) -> [KeyValue; 2] {
    [
        mode_attribute(mode),
        KeyValue::new(POLICY_CLASS_ATTR, policy_class),
    ]
}

fn mode_attribute(mode: Mode) -> KeyValue {
    let mode = match mode {
        Mode::Enforce => "enforce",
        Mode::Observe => "observe",
    };
    KeyValue::new(MODE_ATTR, mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn budget(policy_class: &'static str, source: DecidedBy, max: u32) -> ConfiguredBudget {
        ConfiguredBudget {
            mode: Mode::Enforce,
            classes: ClassLabels {
                policy_class: policy_class.into(),
                rate_class: "default".into(),
            },
            source,
            rate: RateConfig::new(max, Duration::from_secs(1)).unwrap(),
        }
    }

    fn maxima(budgets: Vec<ConfiguredBudget>) -> Vec<(String, u32)> {
        let mut maxima: Vec<_> = unambiguous(budgets)
            .into_iter()
            .map(|(attributes, rate)| {
                let describe = |key: &str| {
                    attributes
                        .iter()
                        .find(|attribute| attribute.key.as_str() == key)
                        .map(|attribute| attribute.value.to_string())
                        .unwrap()
                };
                let set = format!(
                    "{}/{}",
                    describe(POLICY_CLASS_ATTR),
                    describe(DECIDED_BY_ATTR)
                );
                (set, rate.max())
            })
            .collect();
        maxima.sort();
        maxima
    }

    #[test]
    fn equal_budgets_report_once_and_conflicting_budgets_not_at_all() {
        let budgets = vec![
            budget("edge", DecidedBy::Local, 10),
            budget("edge", DecidedBy::Local, 10),
            budget("account", DecidedBy::Global, 10),
            budget("account", DecidedBy::Global, 20),
            budget("account", DecidedBy::Fallback, 5),
        ];
        assert_eq!(
            maxima(budgets),
            [("account/fallback".into(), 5), ("edge/local".into(), 10)]
        );
    }
}
