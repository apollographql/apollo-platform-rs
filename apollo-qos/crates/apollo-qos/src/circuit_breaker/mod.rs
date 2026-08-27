//! Provides a circuit breaking tower layer.
//!
//! [`CircuitBreakerLayer`] stops sending requests to a downstream service that is failing and
//! rejects them with `503 Service Unavailable` until it recovers, so a struggling dependency
//! does not drag its callers down with it.
//!
//! Its primary use is outbound: wrapping the client that calls a subgraph, database, or external
//! API. The layer is direction-agnostic and can wrap inbound server traffic too — see
//! [`CircuitBreakerLayer`] for when that is worthwhile.
//!
//! # Example
//!
//! ```rust
//! use apollo_errors::tower_http::ErrorLayer;
//! use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, classifiers};
//! use http::Request;
//! use tower::ServiceBuilder;
//!
//! # // The layer samples its state gauge from a background task, so it is built on a runtime.
//! # let rt = tokio::runtime::Runtime::new().expect("runtime");
//! # let _guard = rt.enter();
//! let config: CircuitBreakerConfig = apollo_configuration::parse_yaml(r#"
//!     failure_rate_threshold: 0.5 # open once half of the window fails
//!     window_size: 100
//!     min_requests: 10
//!     open_duration: 30s
//!     consecutive_failures: 5
//! "#, &Default::default()).expect("it's valid yaml");
//!
//! // Stands in for the HTTP client that talks to the dependency.
//! let http_client = tower::service_fn(async |_req: Request<()>| {
//!     Ok::<_, tower::BoxError>(http::Response::new("example".to_string()))
//! });
//!
//! let service = ServiceBuilder::new()
//!     .layer(ErrorLayer::new())
//!     .layer(CircuitBreakerLayer::new(
//!         "payments-subgraph",
//!         config,
//!         classifiers::http_server_errors(),
//!     ))
//!     .service(http_client);
//! ```

use std::num::NonZeroU32;

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

mod classify;
mod error;
mod future;
mod layer;
pub(crate) mod state;

pub use classify::{ClassifyFailure, classifiers};
pub use error::CircuitOpen;
pub use future::ResponseFuture;
pub use layer::{CircuitBreakerLayer, CircuitBreakerService};

/// Whether `error` is the [`CircuitOpen`] rejection an open circuit raises.
///
/// [`CircuitBreakerService`] turns a request it will not send into a rejection of its own, which
/// reaches the caller as the same `BoxError` a failing dependency would produce. A caller that
/// wants to answer a rejected request differently — with a cached response, or with an error
/// naming the circuit rather than blaming a dependency for a call it never received — asks with
/// this.
///
/// The whole source chain is searched, not `error` alone, so an adapter between the layer and the
/// caller that wraps the rejection in an error of its own does not hide it. That search is the
/// only reason to reach for this over `error.downcast_ref::<CircuitOpen>()`; where the error came
/// straight from the layer the two are the same, and the downcast also hands you the
/// [`retry_after`](CircuitOpen::retry_after).
///
/// # Example
/// ```rust
/// use apollo_qos::circuit_breaker::{
///     CircuitBreakerConfig, CircuitBreakerLayer, classifiers, is_circuit_open,
/// };
/// use tower::{BoxError, Service, ServiceBuilder, ServiceExt};
///
/// # // The layer samples its state gauge from a background task, so it needs a runtime.
/// # let rt = tokio::runtime::Runtime::new().expect("runtime");
/// # rt.block_on(async {
/// let config: CircuitBreakerConfig =
///     apollo_configuration::parse_yaml("consecutive_failures: 1", &Default::default())
///         .expect("it's valid yaml");
///
/// // Stands in for a dependency that is down.
/// let dependency = tower::service_fn(async |_req: ()| {
///     Err::<(), BoxError>("the dependency is down".into())
/// });
/// let mut service = ServiceBuilder::new()
///     .layer(CircuitBreakerLayer::new(
///         "payments",
///         config,
///         classifiers::errors_only(),
///     ))
///     .service(dependency);
///
/// // The first call reaches the dependency and fails, which trips the circuit.
/// let from_dependency = service.ready().await.unwrap().call(()).await.unwrap_err();
/// assert!(!is_circuit_open(&*from_dependency));
///
/// // The second never leaves the circuit.
/// let rejected = service.ready().await.unwrap().call(()).await.unwrap_err();
/// assert!(is_circuit_open(&*rejected));
/// # });
/// ```
pub fn is_circuit_open(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut error = Some(error);
    while let Some(current) = error {
        if current.is::<CircuitOpen>() {
            return true;
        }
        error = current.source();
    }
    false
}

/// Attribute naming the circuit, carried by every signal it emits.
pub(crate) const ATTR_NAME: &str = "apollo.qos.circuit_breaker.name";

/// Circuit state: the name of the state gauge, and of the state attribute on the request span.
pub(crate) const STATE: &str = "apollo.qos.circuit_breaker.state";

/// Configuration for circuit breaking.
///
/// Controls when the circuit trips open, how long it stays open, and how many consecutive
/// failures trigger an immediate trip regardless of the overall failure rate.
///
/// All fields have sensible defaults, so an empty config is valid.
///
/// # Example
/// ```yaml
/// failure_rate_threshold: 0.5
/// window_size: 100
/// min_requests: 10
/// open_duration: 30s
/// consecutive_failures: 5
/// ```
#[non_exhaustive]
#[configuration(validate = validate_window_bounds)]
pub struct CircuitBreakerConfig {
    /// Fraction of requests that must fail before the circuit opens.
    ///
    /// Evaluated only once the window holds at least `min_requests`. Must be in the range
    /// (0.0, 1.0]: a value of `1.0` trips on 100% failure; a value of `0.5` trips on 50%.
    /// Defaults to `0.5`.
    #[config(default = 0.5, validate = validate_failure_rate_threshold)]
    pub failure_rate_threshold: f64,

    /// Number of most recent requests the failure rate is measured over.
    ///
    /// Older outcomes drop out of the window as new ones arrive, so the rate always reflects
    /// current behaviour rather than the lifetime of the process. Must be ≥ `min_requests` and
    /// at most `1000000`. Defaults to `100`.
    #[config(default = NonZeroU32::new(100).unwrap(), validate = validate_window_size)]
    pub window_size: NonZeroU32,

    /// Minimum requests in the window before the failure rate is evaluated.
    ///
    /// Prevents the circuit from tripping on a handful of early failures. Must be ≥ 1 and
    /// ≤ `window_size`. Defaults to `10`.
    #[config(default = NonZeroU32::new(10).unwrap())]
    pub min_requests: NonZeroU32,

    /// How long the circuit stays open before allowing a single probe request through.
    ///
    /// Also bounds the probe itself: one that has not reported an outcome within this long
    /// counts as failed, and the circuit reopens. Must be greater than zero. Defaults to
    /// `30s`.
    #[config(
        default = Duration::from(std::time::Duration::from_secs(30)),
        validate = validate_open_duration
    )]
    pub open_duration: Duration,

    /// Number of consecutive failures that immediately trip the circuit.
    ///
    /// Trips the circuit before a full rate window fills — useful for catching hard failures
    /// fast. Must be ≥ 1. Defaults to `5`.
    #[config(default = NonZeroU32::new(5).unwrap())]
    pub consecutive_failures: NonZeroU32,
}

/// Largest window the failure rate may be measured over.
///
/// The circuit holds one slot per request in the window for the lifetime of the process, so an
/// unbounded value turns a typo into a multi-gigabyte allocation at startup. A window this long
/// already spans a minute and a half of traffic at 10k requests per second — far past the point
/// where the rate still describes how the downstream is behaving now.
pub const MAX_WINDOW_SIZE: u32 = 1_000_000;

fn validate_window_size(value: &NonZeroU32, mut errors: ErrorCollector) {
    if value.get() > MAX_WINDOW_SIZE {
        errors.report_simple(format!(
            "window_size ({value}) must not exceed {MAX_WINDOW_SIZE}"
        ));
    }
}

fn validate_failure_rate_threshold(value: &f64, mut errors: ErrorCollector) {
    if *value <= 0.0 || *value > 1.0 {
        errors.report_simple("failure_rate_threshold must be greater than 0.0 and at most 1.0");
    }
}

fn validate_open_duration(duration: &Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("open_duration must be greater than zero");
    }
}

fn validate_window_bounds(config: &CircuitBreakerConfig, mut errors: ErrorCollector) {
    if config.min_requests > config.window_size {
        errors.nest("min_requests").report_simple(format!(
            "min_requests ({}) must not exceed window_size ({}), otherwise the window can \
             never hold enough requests for the failure rate to be evaluated",
            config.min_requests, config.window_size
        ));
    }
}

/// Parse a config the way a user's YAML would be parsed. Shared by the tests in this module
/// and in its submodules.
#[cfg(test)]
pub(crate) fn parse_config(
    yaml: &str,
) -> Result<CircuitBreakerConfig, apollo_configuration::ConfigError> {
    apollo_configuration::parse_yaml(yaml, &apollo_configuration::ParseYamlOptions::default())
}

#[cfg(test)]
mod tests {
    use super::parse_config as parse;
    use indoc::indoc;
    use std::time::Duration;

    #[test]
    fn defaults_are_applied_when_config_is_empty() {
        let config = parse("{}").expect("empty config should be valid");
        assert_eq!(config.failure_rate_threshold, 0.5);
        assert_eq!(config.window_size.get(), 100);
        assert_eq!(config.min_requests.get(), 10);
        assert_eq!(*config.open_duration, Duration::from_secs(30));
        assert_eq!(config.consecutive_failures.get(), 5);
    }

    #[test]
    fn valid_full_config_parses() {
        let config = parse(indoc! {"
            failure_rate_threshold: 0.8
            window_size: 50
            min_requests: 20
            open_duration: 1m
            consecutive_failures: 3
        "})
        .expect("valid config should parse");
        assert_eq!(config.failure_rate_threshold, 0.8);
        assert_eq!(config.window_size.get(), 50);
        assert_eq!(config.min_requests.get(), 20);
        assert_eq!(*config.open_duration, Duration::from_secs(60));
        assert_eq!(config.consecutive_failures.get(), 3);
    }

    #[test]
    fn window_size_of_zero_is_rejected() {
        parse("window_size: 0").expect_err("window_size of 0 should be rejected");
    }

    #[test]
    fn window_size_at_the_maximum_is_accepted() {
        let config = parse("window_size: 1000000").expect("the maximum window is valid");
        assert_eq!(config.window_size.get(), super::MAX_WINDOW_SIZE);
    }

    #[test]
    fn window_size_above_the_maximum_is_rejected() {
        // Unbounded, this would allocate a slot per request at startup.
        parse("window_size: 1000001").expect_err("a window above the maximum should be rejected");
    }

    #[test]
    fn min_requests_above_window_size_is_rejected() {
        // The window can never hold enough requests for the rate to be evaluated.
        parse(indoc! {"
            window_size: 10
            min_requests: 11
        "})
        .expect_err("min_requests above window_size should be rejected");
    }

    #[test]
    fn min_requests_equal_to_window_size_is_valid() {
        parse(indoc! {"
            window_size: 10
            min_requests: 10
        "})
        .expect("min_requests may equal window_size");
    }

    #[test]
    fn failure_rate_threshold_at_upper_bound_is_valid() {
        parse("failure_rate_threshold: 1.0").expect("threshold of 1.0 should be valid");
    }

    #[test]
    fn failure_rate_threshold_of_zero_is_rejected() {
        parse("failure_rate_threshold: 0.0").expect_err("threshold of 0.0 should be rejected");
    }

    #[test]
    fn failure_rate_threshold_above_one_is_rejected() {
        parse("failure_rate_threshold: 1.1").expect_err("threshold above 1.0 should be rejected");
    }

    #[test]
    fn min_requests_of_zero_is_rejected() {
        parse("min_requests: 0").expect_err("min_requests of 0 should be rejected");
    }

    #[test]
    fn open_duration_of_zero_is_rejected() {
        parse("open_duration: 0s").expect_err("open_duration of 0s should be rejected");
    }

    #[test]
    fn consecutive_failures_of_zero_is_rejected() {
        parse("consecutive_failures: 0").expect_err("consecutive_failures of 0 should be rejected");
    }
}
