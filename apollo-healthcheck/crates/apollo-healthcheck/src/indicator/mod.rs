use std::time::SystemTime;

mod liveness;
mod readiness;
mod startup;

pub(crate) use liveness::LivenessIndicator;
pub(crate) use readiness::ReadinessIndicator;
pub(crate) use startup::StartupLatch;

/// Observable state of any indicator at the moment of query.
///
/// Maps directly onto the JSON probe response: `Healthy` → `"healthy"`,
/// `Unhealthy { .. }` → `"unhealthy"`, `Pending` → `"pending"`. `since` is the wall-clock
/// time of the most recent transition into the reported state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IndicatorStatus {
    Healthy,
    Unhealthy { reason: String, since: SystemTime },
    Pending,
}
