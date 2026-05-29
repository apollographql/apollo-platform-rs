use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use bytes::Bytes;
use http::{Request, Response, StatusCode, header};
use http_body_util::Full;
use tower::Service;

use crate::config::HealthEndpointsConfig;
use crate::indicator::IndicatorStatus;
use crate::response::ProbeResponse;
use crate::signal::{LivenessIndicator, ReadinessIndicator, StartupIndicator};
use crate::telemetry::{
    LIVENESS_PROBE_TYPE, ProbeEndpointMetrics, READINESS_PROBE_TYPE, STARTUP_PROBE_TYPE,
};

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
        indicator.set_ttl(*self.config.recovery_ttl);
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
            probe_metrics: Arc::new(ProbeEndpointMetrics::new()),
        }
    }
}

/// Health probe endpoints for liveness, readiness, and startup probes.
///
/// Build with [`HealthEndpoints::builder`], register indicators, and then call
/// [`into_service`](Self::into_service) to get a [`HealthService`] ready to mount on
/// any tower stack.
///
/// The [`liveness_path`](Self::liveness_path), [`readiness_path`](Self::readiness_path),
/// and [`startup_path`](Self::startup_path) methods expose the configured paths for
/// callers that need to apply per-route middleware before mounting.
pub struct HealthEndpoints {
    config: HealthEndpointsConfig,
    liveness: Arc<[LivenessIndicator]>,
    readiness: Arc<[ReadinessIndicator]>,
    startup: Option<StartupIndicator>,
    probe_metrics: Arc<ProbeEndpointMetrics>,
}

impl HealthEndpoints {
    /// Returns a builder for constructing a `HealthEndpoints` from the given config.
    pub fn builder(config: HealthEndpointsConfig) -> HealthEndpointsBuilder {
        HealthEndpointsBuilder::new(config)
    }

    /// Returns the configured liveness probe path.
    ///
    /// Use this when you need the path before calling `into_service` — for example,
    /// to route requests to the service with per-route middleware applied.
    pub fn liveness_path(&self) -> &str {
        &self.config.paths.liveness
    }

    /// Returns the configured readiness probe path.
    ///
    /// Use this when you need the path before calling `into_service` — for example,
    /// to route requests to the service with per-route middleware applied.
    pub fn readiness_path(&self) -> &str {
        &self.config.paths.readiness
    }

    /// Returns the configured startup probe path.
    ///
    /// Use this when you need the path before calling `into_service` — for example,
    /// to route requests to the service with per-route middleware applied.
    pub fn startup_path(&self) -> &str {
        &self.config.paths.startup
    }

    /// Converts this into a [`HealthService`] ready to mount on any tower stack.
    ///
    /// Responds `200 OK` with a JSON body when all indicators pass; `503 Service
    /// Unavailable` when any indicator is unhealthy or pending. Returns `404 Not Found`
    /// for any other path.
    pub fn into_service(self) -> HealthService {
        HealthService {
            liveness_path: self.config.paths.liveness,
            readiness_path: self.config.paths.readiness,
            startup_path: self.config.paths.startup,
            liveness: self.liveness,
            readiness: self.readiness,
            startup: self.startup,
            probe_metrics: self.probe_metrics,
        }
    }
}

/// Tower [`Service`] that serves liveness, readiness, and startup probe endpoints.
///
/// Obtain via [`HealthEndpoints::into_service`]. Handles requests at the paths configured
/// in [`HealthEndpointsConfig`](crate::config::HealthEndpointsConfig); returns `404 Not
/// Found` for all other paths.
#[derive(Clone)]
pub struct HealthService {
    liveness_path: String,
    readiness_path: String,
    startup_path: String,
    liveness: Arc<[LivenessIndicator]>,
    readiness: Arc<[ReadinessIndicator]>,
    startup: Option<StartupIndicator>,
    probe_metrics: Arc<ProbeEndpointMetrics>,
}

impl<B> Service<Request<B>> for HealthService
where
    B: Send + 'static,
{
    type Response = Response<Full<Bytes>>;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response<Full<Bytes>>, Infallible>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request<B>) -> Self::Future {
        let liveness = Arc::clone(&self.liveness);
        let readiness = Arc::clone(&self.readiness);
        let startup = self.startup.clone();
        let liveness_path = self.liveness_path.clone();
        let readiness_path = self.readiness_path.clone();
        let startup_path = self.startup_path.clone();
        let probe_metrics = Arc::clone(&self.probe_metrics);

        Box::pin(async move {
            let path = req.uri().path();
            let (probe_type, response) = if path == liveness_path {
                let r = probe_response(liveness.iter().map(|i| (i.name().to_string(), i.status())));
                (LIVENESS_PROBE_TYPE, r)
            } else if path == readiness_path {
                let r =
                    probe_response(readiness.iter().map(|i| (i.name().to_string(), i.status())));
                (READINESS_PROBE_TYPE, r)
            } else if path == startup_path {
                let r = probe_response(startup.iter().map(|i| (i.name().to_string(), i.status())));
                (STARTUP_PROBE_TYPE, r)
            } else {
                return Ok(Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(Full::new(Bytes::new()))
                    .unwrap());
            };

            probe_metrics.record(probe_type, response.status().as_u16() as i64);
            Ok(response)
        })
    }
}

fn probe_response<I>(indicators: I) -> Response<Full<Bytes>>
where
    I: IntoIterator<Item = (String, IndicatorStatus)>,
{
    let probe = ProbeResponse::new(indicators);
    let status = if probe.is_healthy() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let body = serde_json::to_vec(&probe).expect("ProbeResponse serializes infallibly");
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::new(Bytes::from(body)))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bytes::Bytes;
    use http::{Request, StatusCode};
    use http_body_util::Empty;
    use tower::ServiceExt as _;

    use crate::config::HealthEndpointsConfig;
    use crate::signal::ReadinessSignal;

    fn req(path: &str) -> Request<Empty<Bytes>> {
        Request::builder().uri(path).body(Empty::new()).unwrap()
    }

    /// Verifies that the builder applies `recovery_ttl` from config to readiness indicators,
    /// overriding any TTL set at pair creation time.
    #[tokio::test]
    async fn builder_applies_config_recovery_ttl_to_readiness_indicators() {
        let (clock, mock) = quanta::Clock::mock();

        let config: HealthEndpointsConfig =
            apollo_configuration::parse_yaml("recovery_ttl: 60s", &Default::default()).unwrap();

        // Create the pair with a very short TTL (1 s); the builder must override it to 60 s.
        let (signal, indicator) =
            ReadinessSignal::pair_with_ttl_and_clock("backpressure", Duration::from_secs(1), clock);

        let svc = super::HealthEndpoints::builder(config)
            .readiness(indicator)
            .build()
            .into_service();

        signal.report_unhealthy("overloaded");

        let resp = svc.clone().oneshot(req("/health/ready")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

        // Advance 2 s — past the 1 s creation TTL but well within the 60 s config TTL.
        mock.increment(Duration::from_secs(2));
        let resp = svc.clone().oneshot(req("/health/ready")).await.unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::SERVICE_UNAVAILABLE,
            "still unhealthy: 60s config TTL was applied, not the 1s creation TTL"
        );

        // Advance another 59 s (61 s total) — past the 60 s config TTL.
        mock.increment(Duration::from_secs(59));
        let resp = svc.oneshot(req("/health/ready")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
