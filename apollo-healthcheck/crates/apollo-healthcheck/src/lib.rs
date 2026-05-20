//! Health probe service exposing liveness, readiness, and startup endpoints.
//!
//! Register indicators with [`HealthEndpoints::builder`], then call
//! [`into_service`](HealthEndpoints::into_service) to get a tower-compatible service.
//!
//! # Example
//!
//! ```no_run
//! use apollo_healthcheck::{HealthEndpoints, ReadinessSignal, LivenessSignal, StartupLatch};
//! use apollo_healthcheck::config::HealthEndpointsConfig;
//! # #[tokio::main] async fn main() {
//!
//! let (_backpressure, bp_indicator) = ReadinessSignal::pair("backpressure");
//! let (_process, lv_indicator)      = LivenessSignal::pair("process");
//! let (_init, st_indicator)         = StartupLatch::pair("init");
//!
//! let service = HealthEndpoints::builder(HealthEndpointsConfig::default())
//!     .readiness(bp_indicator)
//!     .liveness(lv_indicator)
//!     .startup(st_indicator)
//!     .build()
//!     .into_service();
//!
//! # }
//! ```

pub mod config;

mod indicator;
mod reporter;
mod response;
mod service;
mod signal;

pub use indicator::IndicatorStatus;
pub use reporter::{HealthClassification, HealthClassifier, HealthReporterLayer};
pub use service::{HealthEndpoints, HealthEndpointsBuilder, HealthService};
pub use signal::{
    LivenessIndicator, LivenessSignal, ReadinessIndicator, ReadinessSignal, StartupIndicator,
    StartupLatch,
};
