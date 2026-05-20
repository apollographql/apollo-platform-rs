use std::sync::Arc;

use tokio::sync::watch;

use crate::indicator::IndicatorStatus;

/// Write handle for a startup indicator.
///
/// Call [`StartupLatch::pair`] to create a paired write handle and indicator.
/// All clones of this handle drive the same underlying indicator.
///
/// Once [`mark_started`](Self::mark_started) is called the indicator reports
/// [`Healthy`](crate::IndicatorStatus::Healthy) permanently.
///
/// # Example
///
/// ```rust
/// use apollo_healthcheck::{StartupLatch, IndicatorStatus};
///
/// let (latch, indicator) = StartupLatch::pair("init");
/// assert_eq!(indicator.status(), IndicatorStatus::Pending);
///
/// latch.mark_started();
/// assert_eq!(indicator.status(), IndicatorStatus::Healthy);
/// ```
#[derive(Clone)]
pub struct StartupLatch {
    sender: Arc<watch::Sender<bool>>,
}

/// Read-side indicator produced by [`StartupLatch::pair`].
///
/// Pass this to the probe service builder; query [`status`](Self::status) to
/// read the current startup state.
#[derive(Clone)]
pub struct StartupIndicator {
    name: String,
    receiver: watch::Receiver<bool>,
}

impl StartupLatch {
    /// Creates a paired write handle and indicator, both starting in `Pending`.
    pub fn pair(name: impl Into<String>) -> (Self, StartupIndicator) {
        let (tx, rx) = watch::channel(false);
        (
            StartupLatch {
                sender: Arc::new(tx),
            },
            StartupIndicator {
                name: name.into(),
                receiver: rx,
            },
        )
    }

    /// Permanently transitions the indicator to [`Healthy`](crate::IndicatorStatus::Healthy).
    ///
    /// Calling this more than once has no effect.
    pub fn mark_started(&self) {
        // Ignore error: all receivers dropped means the indicator was disposed.
        let _ = self.sender.send(true);
    }
}

impl StartupIndicator {
    /// Returns the name this indicator was created with.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns [`IndicatorStatus::Healthy`] once started, [`IndicatorStatus::Pending`] before.
    pub fn status(&self) -> IndicatorStatus {
        if *self.receiver.borrow() {
            IndicatorStatus::Healthy
        } else {
            IndicatorStatus::Pending
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_pending() {
        let (_latch, indicator) = StartupLatch::pair("test");
        assert_eq!(indicator.status(), IndicatorStatus::Pending);
    }

    #[test]
    fn mark_started_transitions_to_healthy() {
        let (latch, indicator) = StartupLatch::pair("test");
        latch.mark_started();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn mark_started_is_idempotent() {
        let (latch, indicator) = StartupLatch::pair("test");
        latch.mark_started();
        latch.mark_started();
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn dropped_latch_does_not_panic_on_status_query() {
        let (latch, indicator) = StartupLatch::pair("test");
        latch.mark_started();
        drop(latch);
        // Indicator must return last known state without panicking.
        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn name_is_preserved() {
        let (_latch, indicator) = StartupLatch::pair("init");
        assert_eq!(indicator.name(), "init");
    }
}
