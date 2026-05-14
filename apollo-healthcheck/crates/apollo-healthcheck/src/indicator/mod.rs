use std::time::SystemTime;

mod liveness;
mod readiness;
mod startup;

pub(crate) use liveness::LivenessIndicator;
pub(crate) use readiness::ReadinessIndicator;
pub(crate) use startup::StartupLatch;

/// Snapshot of an indicator's state at the time `status()` is called.
///
/// `Unhealthy` carries the reason supplied at the most recent unhealthy signal and the
/// wall-clock timestamp of that signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IndicatorStatus {
    Healthy,
    Unhealthy { reason: String, since: SystemTime },
    Pending,
}
