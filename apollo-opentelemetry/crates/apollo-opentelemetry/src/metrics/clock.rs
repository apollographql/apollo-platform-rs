use std::time::Instant;

/// Abstracts time measurement for [`RecordDurationOnDrop`](super::RecordDurationGuard).
///
/// The default implementation, [`WallClock`], uses [`std::time::Instant`].
/// In tests, inject a fake clock to produce deterministic durations.
pub trait Clock {
    /// Returns elapsed time in seconds since this clock was created.
    fn elapsed_secs(&self) -> f64;
}

/// Wall-clock implementation of [`Clock`] backed by [`std::time::Instant`].
pub struct WallClock(Instant);

impl Default for WallClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock for WallClock {
    fn elapsed_secs(&self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }
}

#[cfg(test)]
pub(crate) struct FakeClock(pub(crate) f64);

#[cfg(test)]
impl Clock for FakeClock {
    fn elapsed_secs(&self) -> f64 {
        self.0
    }
}
