use std::time::SystemTime;

mod liveness;
mod readiness;
mod startup;

#[allow(unused_imports)]
pub(crate) use liveness::LivenessIndicator;
#[allow(unused_imports)]
pub(crate) use readiness::ReadinessIndicator;
#[allow(unused_imports)]
pub(crate) use startup::StartupLatch;

/// Snapshot of an indicator's state at the time `status()` is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IndicatorStatus {
    /// The component is operational. Returned by readiness and liveness indicators when
    /// their underlying component is healthy, and by the startup latch once it has
    /// transitioned to `Started`.
    Healthy,
    /// The component is not operational. `reason` is the message supplied at the most
    /// recent unhealthy signal; `since` is the wall-clock time of that signal.
    Unhealthy { reason: String, since: SystemTime },
    /// The component has not yet started. Only produced by the startup latch before
    /// `mark_started` has been called.
    Pending,
}
