//! Health probe service exposing liveness, readiness, and startup endpoints.
//!
//! Register indicators with [`HealthEndpoints::builder`], then call
//! [`into_service`](HealthEndpoints::into_service) to get a tower-compatible service.
//! Use [`HealthReporterLayer`] to drive a [`ReadinessSignal`] automatically from
//! observed response traffic.
//!
//! # Example
//!
//! ```no_run
//! use apollo_healthcheck::{
//!     HealthClassification, HealthEndpoints, HealthReporterLayer, LivenessSignal,
//!     ReadinessSignal, StartupLatch,
//! };
//! use apollo_healthcheck::config::HealthEndpointsConfig;
//! use tower::ServiceBuilder;
//! # #[tokio::main] async fn main() {
//!
//! let (backpressure, bp_indicator) = ReadinessSignal::pair("backpressure");
//! let (_process, lv_indicator)     = LivenessSignal::pair("process");
//! let (_init, st_indicator)        = StartupLatch::pair("init");
//!
//! # let inner = tower::service_fn(|_: http::Request<()>| async {
//! #     Ok::<_, String>(http::Response::new(()))
//! # });


//!
//! let _service = ServiceBuilder::new()
//!     .layer(HealthReporterLayer::new(backpressure, |res: &http::Response<()>| {
//!         if res.status() == 503 {
//!             HealthClassification::Unhealthy("overloaded")
//!         } else {
//!             HealthClassification::Healthy
//!         }
//!     }))
//!     .service(inner);
//!
//! let _health = HealthEndpoints::builder(HealthEndpointsConfig::default())
//!     .readiness(bp_indicator)
//!     .liveness(lv_indicator)
//!     .startup(st_indicator)
//!     .build()
//!     .into_service();
//! # }
//! ```

pub mod classifiers;
pub mod config;

mod indicator;
mod reporter;
mod response;
mod service;
mod signal;
mod telemetry;

pub use indicator::IndicatorStatus;
pub use reporter::{
    HealthClassification, HealthClassifier, HealthReporterFuture, HealthReporterLayer,
    HealthReporterService,
};
pub use service::{HealthEndpoints, HealthEndpointsBuilder, HealthService};
pub use signal::{
    LivenessIndicator, LivenessSignal, ReadinessIndicator, ReadinessSignal, StartupIndicator,
    StartupLatch,
};
