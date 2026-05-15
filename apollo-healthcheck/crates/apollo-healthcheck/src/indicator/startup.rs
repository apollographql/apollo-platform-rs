use std::sync::Mutex;

use super::IndicatorStatus;

/// One-shot latch that transitions from `Pending` to `Started` exactly once.
#[derive(Default)]
pub(crate) struct StartupLatch {
    state: Mutex<State>,
}

#[derive(Default)]
enum State {
    #[default]
    Pending,
    Started,
}

impl StartupLatch {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn mark_started(&self) {
        let mut state = self.state.lock().expect("startup latch lock poisoned");
        *state = State::Started;
    }

    /// `Started` is reported as [`IndicatorStatus::Healthy`]; `Pending` is reported as
    /// [`IndicatorStatus::Pending`].
    pub(crate) fn status(&self) -> IndicatorStatus {
        let state = self.state.lock().expect("startup latch lock poisoned");
        match *state {
            State::Pending => IndicatorStatus::Pending,
            State::Started => IndicatorStatus::Healthy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::IndicatorStatus;
    use super::StartupLatch;

    #[test]
    fn starts_pending() {
        let latch = StartupLatch::new();
        assert_eq!(latch.status(), IndicatorStatus::Pending);
    }

    #[test]
    fn mark_started_transitions_to_healthy() {
        let latch = StartupLatch::new();
        latch.mark_started();
        assert_eq!(latch.status(), IndicatorStatus::Healthy);
    }

    #[test]
    fn mark_started_is_idempotent() {
        let latch = StartupLatch::new();
        latch.mark_started();
        latch.mark_started();
        assert_eq!(latch.status(), IndicatorStatus::Healthy);
    }
}
