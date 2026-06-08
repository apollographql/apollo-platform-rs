//! Health probe service exposing liveness, readiness, and startup endpoints.
//!
//! Each indicator has two sides: a write handle (signal or latch) held by the
//! application, and a read-side indicator registered with the probe service.
//! Application code reports state through the write handle and the probe service
//! reads the indicator on every request.
//!
//! Three probe types cover the standard liveness, readiness, and startup checks:
//!
//! | Probe | Write handle | Recovery | Use for |
//! |-------|-------------|----------|---------|
//! | Liveness | [`LivenessSignal`] | Explicit only via `set_healthy` | Unrecoverable faults — deadlocks, panicked subsystems |
//! | Readiness | [`ReadinessSignal`] | TTL auto-recovery or explicit via `clear` | Transient pressure — backpressure, degraded upstreams |
//! | Startup | [`StartupLatch`] | One-shot — permanent after `mark_started` | Initialisation — loading config, warming caches |
//!
//! ## Building the probe service
//!
//! Call [`HealthEndpoints::builder`] with a [`config::HealthEndpointsConfig`] and register
//! indicators with the builder methods. Then call [`HealthEndpoints::into_service`] to
//! obtain a [`HealthService`] mountable wherever a tower `Service` is accepted.
//!
//! Use [`HealthReporterLayer`] to drive a [`ReadinessSignal`] automatically from observed
//! response traffic rather than signalling health state by hand. The [`classifiers`] module
//! provides ready-made classifiers for common scenarios, or pass a closure for custom logic.
//!
//! ## Response format
//!
//! Every probe endpoint returns `200 OK` when all indicators are healthy and `503 Service
//! Unavailable` otherwise. The JSON body has the following shape.
//!
//! **All healthy:**
//! ```json
//! { "status": "healthy", "indicators": { "backpressure": { "status": "healthy" } } }
//! ```
//!
//! **Any unhealthy** — `reason` is the string from the most recent unhealthy signal;
//! `since` is an RFC 3339 timestamp:
//! ```json
//! {
//!   "status": "unhealthy",
//!   "indicators": {
//!     "backpressure": {
//!       "status": "unhealthy",
//!       "reason": "queue depth exceeded",
//!       "since": "2026-04-22T14:01:00Z"
//!     }
//!   }
//! }
//! ```
//!
//! **Startup latch before `mark_started`** — probe returns `503` until the latch fires:
//! ```json
//! { "status": "unhealthy", "indicators": { "init": { "status": "pending" } } }
//! ```
//!
//! **Startup latch after `mark_started`** — probe returns `200`:
//! ```json
//! { "status": "healthy", "indicators": { "init": { "status": "healthy" } } }
//! ```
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
//! # let inner = tower::service_fn(|_: http::Request<()>| async {
//! #     Ok::<_, String>(http::Response::new(()))
//! # });
//!
//! let (backpressure, bp_indicator) = ReadinessSignal::pair("backpressure");
//! let (_process, lv_indicator)     = LivenessSignal::pair("process");
//! let (_init, st_indicator)        = StartupLatch::pair("init");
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
