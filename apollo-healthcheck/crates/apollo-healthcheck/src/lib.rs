//! Health probe service exposing liveness, readiness, and startup endpoints.
//!
//! Register indicators with [`HealthEndpoints::builder`], then mount with
//! [`into_router`](HealthEndpoints::into_router) on your server's admin listener.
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
//! let router = HealthEndpoints::builder(HealthEndpointsConfig::default())
//!     .readiness(bp_indicator)
//!     .liveness(lv_indicator)
//!     .startup(st_indicator)
//!     .build()
//!     .into_router();
//!
//! // mount `router` on your server's admin listener
//! let listener = tokio::net::TcpListener::bind("0.0.0.0:8081").await.unwrap();
//! axum::serve(listener, router).await.unwrap();
//! # }
//! ```

pub mod config;

mod indicator;
mod service;
mod signal;

pub use indicator::IndicatorStatus;
pub use service::{HealthEndpoints, HealthEndpointsBuilder};
pub use signal::{
    LivenessIndicator, LivenessSignal, ReadinessIndicator, ReadinessSignal, StartupIndicator,
    StartupLatch,
};
