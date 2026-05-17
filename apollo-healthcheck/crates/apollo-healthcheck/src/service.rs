use std::sync::Arc;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;

use crate::config::HealthEndpointsConfig;
use crate::indicator::IndicatorStatus;
use crate::signal::{LivenessIndicator, ReadinessIndicator, StartupIndicator};

/// Builder for [`HealthEndpoints`].
///
/// Obtain via [`HealthEndpoints::builder`].
pub struct HealthEndpointsBuilder {
    config: HealthEndpointsConfig,
    liveness: Vec<LivenessIndicator>,
    readiness: Vec<ReadinessIndicator>,
    startup: Option<StartupIndicator>,
}

impl HealthEndpointsBuilder {
    pub(crate) fn new(config: HealthEndpointsConfig) -> Self {
        Self {
            config,
            liveness: Vec::new(),
            readiness: Vec::new(),
            startup: None,
        }
    }

    /// Registers a liveness indicator with this service.
    ///
    /// May be called more than once; all registered indicators must be healthy
    /// for the liveness probe to return 200.
    pub fn liveness(mut self, indicator: LivenessIndicator) -> Self {
        self.liveness.push(indicator);
        self
    }

    /// Registers a readiness indicator with this service.
    ///
    /// May be called more than once; all registered indicators must be healthy
    /// for the readiness probe to return 200.
    pub fn readiness(mut self, indicator: ReadinessIndicator) -> Self {
        self.readiness.push(indicator);
        self
    }

    /// Sets the startup indicator for this service.
    ///
    /// If called more than once the last indicator wins.
    pub fn startup(mut self, indicator: StartupIndicator) -> Self {
        self.startup = Some(indicator);
        self
    }

    /// Builds the [`HealthEndpoints`].
    pub fn build(self) -> HealthEndpoints {
        HealthEndpoints {
            config: self.config,
            liveness: Arc::from(self.liveness),
            readiness: Arc::from(self.readiness),
            startup: self.startup,
        }
    }
}

/// Health probe service for liveness, readiness, and startup endpoints.
///
/// Build with [`HealthEndpoints::builder`], then mount with [`into_router`](Self::into_router).
/// See the [crate-level documentation](crate) for a complete example.
pub struct HealthEndpoints {
    config: HealthEndpointsConfig,
    liveness: Arc<[LivenessIndicator]>,
    readiness: Arc<[ReadinessIndicator]>,
    startup: Option<StartupIndicator>,
}

impl HealthEndpoints {
    /// Returns a builder for constructing a `HealthEndpoints` from the given config.
    pub fn builder(config: HealthEndpointsConfig) -> HealthEndpointsBuilder {
        HealthEndpointsBuilder::new(config)
    }

    /// Path at which the liveness probe is registered.
    pub fn liveness_path(&self) -> &str {
        &self.config.paths.liveness
    }

    /// Path at which the readiness probe is registered.
    pub fn readiness_path(&self) -> &str {
        &self.config.paths.readiness
    }

    /// Path at which the startup probe is registered.
    pub fn startup_path(&self) -> &str {
        &self.config.paths.startup
    }

    /// Returns an axum handler for the liveness probe.
    ///
    /// Pass to [`axum::routing::get`] when mounting individually.
    pub fn liveness_handler(&self) -> impl axum::handler::Handler<((),), ()> {
        let indicators = Arc::clone(&self.liveness);
        move || {
            let indicators = Arc::clone(&indicators);
            async move { liveness_status(&indicators) }
        }
    }

    /// Returns an axum handler for the readiness probe.
    ///
    /// Pass to [`axum::routing::get`] when mounting individually.
    pub fn readiness_handler(&self) -> impl axum::handler::Handler<((),), ()> {
        let indicators = Arc::clone(&self.readiness);
        move || {
            let indicators = Arc::clone(&indicators);
            async move { readiness_status(&indicators) }
        }
    }

    /// Returns an axum handler for the startup probe.
    ///
    /// Pass to [`axum::routing::get`] when mounting individually.
    pub fn startup_handler(&self) -> impl axum::handler::Handler<((),), ()> {
        let indicator = self.startup.clone();
        move || {
            let indicator = indicator.clone();
            async move { startup_status(indicator.as_ref()) }
        }
    }

    /// Returns an [`axum::Router`] with all three probe endpoints registered.
    ///
    /// This is the primary mounting API. Pass the returned router to your HTTP
    /// server's admin listener.
    pub fn into_router(self) -> Router {
        Router::new()
            .route(&self.config.paths.liveness, get(self.liveness_handler()))
            .route(&self.config.paths.readiness, get(self.readiness_handler()))
            .route(&self.config.paths.startup, get(self.startup_handler()))
    }
}

fn liveness_status(indicators: &[LivenessIndicator]) -> StatusCode {
    check_status(indicators, LivenessIndicator::status)
}

fn readiness_status(indicators: &[ReadinessIndicator]) -> StatusCode {
    check_status(indicators, ReadinessIndicator::status)
}

fn startup_status(indicator: Option<&StartupIndicator>) -> StatusCode {
    check_status(
        indicator.map_or(&[], std::slice::from_ref),
        StartupIndicator::status,
    )
}

fn check_status<I>(indicators: &[I], status: impl Fn(&I) -> IndicatorStatus) -> StatusCode {
    if indicators
        .iter()
        .all(|indicator| status(indicator) == IndicatorStatus::Healthy)
    {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
