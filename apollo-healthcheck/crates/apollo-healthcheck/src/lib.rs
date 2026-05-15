//! Write handles and indicators for the Apollo platform health probe service.
//!
//! Each indicator is created as a pair: the caller retains the write handle,
//! the probe service builder receives the read-side indicator.
//!
//! ```rust
//! use apollo_healthcheck::{ReadinessSignal, LivenessSignal, StartupLatch, IndicatorStatus};
//!
//! let (backpressure, bp_indicator) = ReadinessSignal::pair("backpressure");
//! let (process, lv_indicator)      = LivenessSignal::pair("process");
//! let (init, st_indicator)         = StartupLatch::pair("init");
//!
//! backpressure.report_unhealthy("queue depth exceeded");
//! process.set_unhealthy("deadlock detected");
//! init.mark_started();
//! ```

pub mod config;

mod indicator;
mod signal;

pub use indicator::IndicatorStatus;
pub use signal::{
    LivenessIndicator, LivenessSignal, ReadinessIndicator, ReadinessSignal, StartupIndicator,
    StartupLatch,
};
