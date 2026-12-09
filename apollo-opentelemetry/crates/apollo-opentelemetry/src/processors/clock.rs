//! The export rate limiter's clock: Tokio time, so tests can pause and advance it.

use governor::clock::Clock;
use governor::clock::Reference;
use governor::nanos::Nanos;
use std::ops::Add;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TokioClock;

/// A [`tokio::time::Instant`] that governor can measure from. Orphan rules rule out implementing
/// governor's traits on Tokio's type directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TokioInstant(tokio::time::Instant);

impl Clock for TokioClock {
    type Instant = TokioInstant;

    fn now(&self) -> TokioInstant {
        TokioInstant(tokio::time::Instant::now())
    }
}

impl Reference for TokioInstant {
    fn duration_since(&self, earlier: Self) -> Nanos {
        self.0.saturating_duration_since(earlier.0).into()
    }

    fn saturating_sub(&self, duration: Nanos) -> Self {
        self.0
            .checked_sub(duration.into())
            .map_or(*self, TokioInstant)
    }
}

impl Add<Nanos> for TokioInstant {
    type Output = Self;

    // Cannot overflow: `Nanos` is at most about 584 years, and an `Instant` holds far more.
    fn add(self, other: Nanos) -> Self {
        TokioInstant(self.0 + Duration::from(other))
    }
}
