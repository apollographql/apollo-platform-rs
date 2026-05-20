use std::time::SystemTime;

mod readiness;

pub(crate) use readiness::ReadinessState;

/// Snapshot of an indicator's state at the time `status()` is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndicatorStatus {
    /// The component is operational.
    Healthy,
    /// The component is not operational. `reason` is the message supplied at the most
    /// recent unhealthy signal; `since` is the wall-clock time of that signal.
    Unhealthy { reason: String, since: SystemTime },
    /// The component has not yet started. Only produced by the startup indicator before
    /// `mark_started` has been called.
    Pending,
}
