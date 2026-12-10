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
//! An application that rebuilds its service stack at runtime, such as on a configuration
//! reload, creates a [`CircuitBreaker`] once and passes it to each layer it builds. The circuit
//! then keeps its state across rebuilds.
//!
//! # Example
//!
//! ```rust
//! use apollo_errors::tower_http::ErrorLayer;
//! use apollo_qos::circuit_breaker::{CircuitBreakerConfig, CircuitBreakerLayer, classifiers};
//! use apollo_qos::timeout::TimeoutLayer;
//! use http::Request;
//! use std::time::Duration;
//! use tower::ServiceBuilder;
//!
//! let parser = apollo_configuration::ConfigParser::<CircuitBreakerConfig>::builder()
//!     .build()
//!     .unwrap();
//! let config = parser.parse_yaml(r#"
//!     failure_rate_threshold: 0.5 # open once half of the window fails
//!     window_size: 100
//!     min_requests: 10
//!     open_duration: 30s
//!     consecutive_failures: 5
//! "#).expect("it's valid yaml");
//!
//! // Stands in for the HTTP client that talks to the dependency.
//! let http_client = tower::service_fn(async |_req: Request<()>| {
//!     Ok::<_, tower::BoxError>(http::Response::new("example".to_string()))
//! });
//!
//! // ErrorLayer stays outside so CircuitOpen renders as 503. The timeout stays inside
//! // so an expired deadline reaches the breaker as an error.
//! let service = ServiceBuilder::new()
//!     .layer(ErrorLayer::new())
//!     .layer(CircuitBreakerLayer::new(
//!         "payments-subgraph",
//!         config,
//!         classifiers::http_server_errors(),
//!     ))
//!     .layer(TimeoutLayer::new(Duration::from_secs(5)))
//!     .service(http_client);
//! ```
//!
//! # When the circuit opens
//!
//! A closed circuit forwards every request and records whether it failed. It opens when
//! either check trips:
//!
//! - **Failure rate:** the share of failures among the last `window_size` outcomes reaches
//!   `failure_rate_threshold`. The rate is checked only once the window holds at least
//!   `min_requests` outcomes.
//! - **Consecutive failures:** `consecutive_failures` requests fail in a row.
//!
//! With `max_sample_age` set, outcomes at least that old stop counting, so a dependency called
//! a few times an hour is not judged on failures from long ago. Both checks see only recent
//! outcomes: `min_requests` counts recent ones, and the run of consecutive failures starts
//! again once its latest failure is that old.
//!
//! # How the circuit recovers
//!
//! An open circuit rejects every request with [`CircuitOpen`]. Once `open_duration` has
//! passed, it lets up to `recovery.trials` trial requests through, which may run at once, and
//! judges them against `recovery.failure_rate_threshold`, or `failure_rate_threshold` when
//! that is not set.
//!
//! The circuit decides as soon as the trials so far settle the result:
//!
//! - It reopens, and waits `open_duration` again, once enough trials have failed to reach the
//!   threshold.
//! - It closes once enough have succeeded that the rest can no longer reach it.
//!
//! | `recovery.trials` | Threshold | Reopens after | Closes after |
//! |---|---|---|---|
//! | 1 (default) | any | 1 failure | 1 success |
//! | 10 | `0.5` | 5 failures | 6 successes |
//! | 10 | `0.2` | 2 failures | 9 successes |
//!
//! Each trial takes a slot and keeps it after it reports, so one recovery admits at most
//! `recovery.trials` requests. While every slot is in use, other requests are rejected with
//! `Retry-After: 1`. A trial the caller drops, or whose response the classifier answers
//! [`Outcome::Ignored`], frees its slot for the next request. A trial still running
//! `open_duration` after it was sent counts as a failure.
//!
//! Set `recovery.failure_rate_threshold` lower than `failure_rate_threshold` to ask more of a
//! recovering dependency than of a healthy one. It may not be higher: the circuit would then
//! close at failure rates that trip it again. `max_sample_age` does not apply to trials.
//!
//! # Ramping traffic back up
//!
//! A recovered dependency may not cope with all of its traffic at once. With `recovery.ramp`,
//! the circuit admits a growing share of requests instead: from the first request after
//! `open_duration`, the current step's share passes, and the rest are turned away with
//! [`CircuitThrottled`], a `503 Service Unavailable` with `Retry-After: 1`.
//! `apollo.qos.circuit_breaker.requests` counts them with status `throttled`. Trials come only
//! from the admitted share.
//!
//! The ramp carries on after the circuit closes and ends at the last step. Reopening the
//! circuit discards it, and the next recovery starts again at the first step. The share is
//! exact, with no randomness: at `0.05`, one request in every 20 is admitted.
//!
//! A request counts towards the share once the service is called, whether the ramp admits it or
//! turns it away. A service that is readied and dropped without being called, or a request
//! rejected because every trial slot is in use, does not count.

use std::num::NonZeroU32;

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

mod call_mode;
mod classify;
mod error;
mod future;
mod handle;
mod instruments;
mod layer;
pub(crate) mod state;

pub use call_mode::{ChooseCallMode, CircuitMode};
pub use classify::{ClassifyResponse, Outcome, classifiers};
pub use error::{CircuitOpen, CircuitThrottled};
pub use future::ResponseFuture;
pub use handle::CircuitBreaker;
pub use layer::{CircuitBreakerLayer, CircuitBreakerService};
pub use state::CircuitState;

/// Returns whether a [`tower::BoxError`] contains a [`CircuitOpen`] rejection anywhere in its source chain.
///
/// This handles both a plain [`CircuitOpen`] error and any error that wraps a [`CircuitOpen`] error.
/// A request a ramp turns away carries [`CircuitThrottled`] instead, for which this returns
/// `false`; use [`is_circuit_throttled`] to find it.
///
/// # Example
/// ```rust
/// use apollo_qos::circuit_breaker::{
///     CircuitBreakerConfig, CircuitBreakerLayer, classifiers, is_circuit_open,
/// };
/// use tower::{BoxError, Service, ServiceBuilder, ServiceExt};
///
/// # let rt = tokio::runtime::Runtime::new().expect("runtime");
/// # rt.block_on(async {
/// let parser = apollo_configuration::ConfigParser::<CircuitBreakerConfig>::builder()
///     .build()
///     .expect("the generated schema is valid");
/// let config = parser
///     .parse_yaml("consecutive_failures: 1")
///     .expect("it's valid yaml");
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
    chain_contains::<CircuitOpen>(error)
}

/// Returns whether a [`tower::BoxError`] contains a [`CircuitThrottled`] rejection anywhere in
/// its source chain.
pub fn is_circuit_throttled(error: &(dyn std::error::Error + 'static)) -> bool {
    chain_contains::<CircuitThrottled>(error)
}

fn chain_contains<E: std::error::Error + 'static>(
    error: &(dyn std::error::Error + 'static),
) -> bool {
    std::iter::successors(Some(error), |current| current.source()).any(|current| current.is::<E>())
}

/// Attribute naming the circuit, carried by every signal it emits.
pub(crate) const ATTR_NAME: &str = "apollo.qos.circuit_breaker.name";

/// `enforce` or `measure`: the circuit's mode on the state and transitions metrics, and the mode
/// the request ran in on the requests counter and the span.
pub(crate) const ATTR_MODE: &str = "apollo.qos.circuit_breaker.mode";

/// Circuit state: the name of the state metric, and of the state attribute carried by that
/// metric and by the request span.
pub(crate) const STATE: &str = "apollo.qos.circuit_breaker.state";

/// Configuration for circuit breaking.
///
/// Controls when the circuit trips open, how long it stays open, and how many consecutive
/// failures trigger an immediate trip regardless of the overall failure rate.
///
/// All fields have sensible defaults, so an empty config is valid. The `circuit_breaker`
/// module docs explain when the circuit opens and how it recovers.
///
/// # Example
/// ```yaml
/// failure_rate_threshold: 0.5
/// window_size: 100
/// min_requests: 10
/// open_duration: 30s
/// consecutive_failures: 5
/// recovery:
///   trials: 10
///   failure_rate_threshold: 0.2
///   ramp:
///     steps: [0.05, 0.15, 0.25, 0.40, 0.55, 0.70, 0.85, 1.0]
///     step_duration: 30s
/// mode: enforce
/// ```
#[non_exhaustive]
#[configuration(validate = validate_settings)]
#[derive(PartialEq)]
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

    /// How long the circuit stays open before it admits trial requests to test recovery.
    ///
    /// A trial still running this long after it was sent counts as a failure. Must be greater
    /// than zero. Defaults to `30s`.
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

    /// How an open circuit tests recovery once `open_duration` has passed.
    ///
    /// Defaults to a single trial request judged against `failure_rate_threshold`.
    pub recovery: RecoveryConfig,

    /// How old an outcome may be and still count towards opening the circuit.
    ///
    /// Outcomes at least this old stop counting towards the failure rate, `min_requests` and
    /// `consecutive_failures`. Must be at least `1ms` and at most `24h`. When absent, an
    /// outcome counts until `window_size` newer ones replace it.
    #[config(validate = validate_max_sample_age)]
    pub max_sample_age: Option<Duration>,

    /// Whether the circuit turns requests away, or only reports which ones it would have.
    ///
    /// `enforce` turns requests away while the circuit is open, while every recovery trial is in
    /// use, or while its ramp holds traffic back; `measure` forwards them and only counts the ones
    /// it would have turned away. Defaults to `enforce`.
    pub mode: Mode,
}

/// How an open circuit lets traffic back.
///
/// The default is a single trial request, judged against the circuit's
/// `failure_rate_threshold`, as in earlier releases.
///
/// # Example
/// ```yaml
/// trials: 10
/// failure_rate_threshold: 0.2
/// ```
#[non_exhaustive]
#[configuration]
#[derive(PartialEq)]
pub struct RecoveryConfig {
    /// How many trial requests a recovering circuit admits after `open_duration`.
    ///
    /// The trials may run at once; other requests are rejected while every trial slot is in
    /// use. Must be ≥ 1 and at most `1000000`. Defaults to `1`, which judges recovery on a
    /// single request.
    #[config(default = NonZeroU32::new(1).unwrap(), validate = validate_trials)]
    pub trials: NonZeroU32,

    /// Fraction of trial requests that must fail for a recovering circuit to reopen.
    ///
    /// With `trials: 10` and `0.2`, two failed trials reopen the circuit and nine successful
    /// ones close it. Has no effect with a single trial. Must be greater than 0.0 and at most
    /// the circuit's `failure_rate_threshold`. When absent, recovery uses the circuit's
    /// `failure_rate_threshold`.
    #[config(validate = validate_recovery_failure_rate_threshold)]
    pub failure_rate_threshold: Option<f64>,

    /// Let traffic back in gradually once `open_duration` has passed, rather than all at once.
    ///
    /// Absent by default: a circuit that recovers then admits every request.
    pub ramp: Option<RampConfig>,
}

/// Whether a circuit acts on its decisions or only reports them.
///
/// # Example
/// ```yaml
/// # Try out the thresholds against live traffic before the circuit sheds any of it.
/// mode: measure
/// ```
#[non_exhaustive]
#[configuration]
#[derive(Copy, PartialEq, Eq)]
pub enum Mode {
    /// Turn requests away while the circuit is open, while every recovery trial is in use, or
    /// while its ramp holds traffic back. This is the default.
    #[config(default)]
    Enforce,

    /// Forward every request. Requests an enforcing circuit would have rejected are still
    /// counted on `apollo.qos.circuit_breaker.requests` with status `rejected`, and those its
    /// ramp would have held back with status `throttled`.
    ///
    /// The circuit still opens, recovers and ramps at the moments an enforcing circuit would,
    /// because it judges the dependency only on the requests an enforcing circuit would have
    /// let through: the outcome of a request forwarded in its place is not recorded.
    Measure,
}

impl Mode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Mode::Enforce => "enforce",
            Mode::Measure => "measure",
        }
    }
}

/// A schedule for letting traffic back in after the circuit's cooldown.
///
/// The "Ramping traffic back up" section of the `circuit_breaker` module docs explains how the
/// ramp works.
///
/// # Example
/// ```yaml
/// # 5% for 30 s, then 15%, and so on: every request is admitted after 7 × 30 s = 210 s.
/// steps: [0.05, 0.15, 0.25, 0.40, 0.55, 0.70, 0.85, 1.0]
/// step_duration: 30s
/// ```
#[non_exhaustive]
#[configuration]
#[derive(PartialEq)]
pub struct RampConfig {
    /// Share of requests admitted at each step, in order.
    ///
    /// Each is greater than `0.0` and at most `1.0`, each is greater than the one before, and
    /// the last is `1.0`, at which the ramp ends.
    #[config(required, validate = validate_ramp_steps)]
    pub steps: Vec<f64>,

    /// How long each step lasts. Must be greater than zero.
    #[config(required, validate = validate_step_duration)]
    pub step_duration: Duration,
}

// Largest window the failure rate may be measured over. The circuit holds one slot per request
// in the window for the lifetime of the process, so an unbounded value turns a typo into a
// multi-gigabyte allocation at startup. A window this long already spans a minute and a half of
// traffic at 10k requests per second, far past the point where the rate still describes how the
// downstream is behaving now.
const MAX_WINDOW_SIZE: u32 = 1_000_000;

// Largest number of trial requests a recovering circuit may admit. The circuit holds one entry
// per outstanding trial, so the bound turns a typo into a rejected configuration rather than
// unbounded memory while the circuit recovers. It matches MAX_WINDOW_SIZE.
const MAX_RECOVERY_TRIALS: u32 = 1_000_000;

fn validate_trials(value: &NonZeroU32, mut errors: ErrorCollector) {
    if value.get() > MAX_RECOVERY_TRIALS {
        errors.report_simple(format!(
            "recovery.trials ({value}) must not exceed {MAX_RECOVERY_TRIALS}"
        ));
    }
}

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

fn validate_recovery_failure_rate_threshold(value: &Option<f64>, mut errors: ErrorCollector) {
    if value.is_some_and(|value| value <= 0.0 || value > 1.0) {
        errors.report_simple(
            "recovery.failure_rate_threshold must be greater than 0.0 and at most 1.0",
        );
    }
}

/// Shortest `max_sample_age` accepted. Outcome ages are measured in whole milliseconds, so a
/// shorter limit could not be told apart from 1ms.
const MIN_SAMPLE_AGE: std::time::Duration = std::time::Duration::from_millis(1);

/// Longest `max_sample_age` accepted. The window stamps each outcome in 32-bit
/// milliseconds, which this bound keeps in range.
const MAX_SAMPLE_AGE: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

fn validate_max_sample_age(value: &Option<Duration>, mut errors: ErrorCollector) {
    if let Some(age) = value
        && !(MIN_SAMPLE_AGE..=MAX_SAMPLE_AGE).contains(&**age)
    {
        errors.report_simple("max_sample_age must be at least 1ms and at most 24h");
    }
}

fn validate_open_duration(duration: &Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("open_duration must be greater than zero");
    }
}

/// Rules that compare settings in the same block.
fn validate_settings(config: &CircuitBreakerConfig, mut errors: ErrorCollector) {
    validate_window_bounds(config, errors.inner());
    validate_recovery_threshold(config, errors);
}

fn validate_recovery_threshold(config: &CircuitBreakerConfig, mut errors: ErrorCollector) {
    if let Some(recovery) = config.recovery.failure_rate_threshold
        && recovery > config.failure_rate_threshold
    {
        errors
            .nest("recovery")
            .nest("failure_rate_threshold")
            .report_simple(format!(
                "recovery.failure_rate_threshold ({recovery}) must not exceed \
                 failure_rate_threshold ({}), otherwise the circuit closes at failure rates \
                 that trip it again",
                config.failure_rate_threshold
            ));
    }
}

fn validate_ramp_steps(steps: &[f64], mut errors: ErrorCollector) {
    // Written so a NaN step is out of range too.
    if steps
        .iter()
        .any(|&step| step == 0.0 || !(0.0..=1.0).contains(&step))
    {
        errors.report_simple("each step must be greater than 0.0 and at most 1.0");
    } else if steps.windows(2).any(|pair| pair[0] >= pair[1]) {
        errors.report_simple("each step must be greater than the one before");
    } else if steps.last() != Some(&1.0) {
        errors.report_simple("the last step must be 1.0, which admits every request");
    }
}

fn validate_step_duration(duration: &Duration, mut errors: ErrorCollector) {
    if duration.is_zero() {
        errors.report_simple("step_duration must be greater than zero");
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
    apollo_configuration::ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(yaml)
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
        assert_eq!(config.recovery.trials.get(), 1);
        assert_eq!(config.mode, super::Mode::Enforce);
    }

    #[test]
    fn valid_full_config_parses() {
        let config = parse(indoc! {"
            failure_rate_threshold: 0.8
            window_size: 50
            min_requests: 20
            open_duration: 1m
            consecutive_failures: 3
            recovery:
              trials: 10
            mode: measure
        "})
        .expect("valid config should parse");
        assert_eq!(config.failure_rate_threshold, 0.8);
        assert_eq!(config.window_size.get(), 50);
        assert_eq!(config.min_requests.get(), 20);
        assert_eq!(*config.open_duration, Duration::from_secs(60));
        assert_eq!(config.consecutive_failures.get(), 3);
        assert_eq!(config.recovery.trials.get(), 10);
        assert_eq!(config.mode, super::Mode::Measure);
    }

    #[test]
    fn configs_compare_equal_only_when_written_the_same() {
        let ramp = indoc! {"
            recovery:
              ramp:
                steps: [0.5, 1.0]
                step_duration: 30s
        "};
        assert_eq!(parse("{}").unwrap(), parse("{}").unwrap());
        assert_eq!(parse(ramp).unwrap(), parse(ramp).unwrap());

        let different = [
            "recovery:\n  trials: 2",
            "recovery:\n  ramp:\n    steps: [0.5, 1.0]\n    step_duration: 1m",
            "max_sample_age: 10m",
            "mode: measure",
        ];
        for yaml in different {
            assert_ne!(parse(yaml).unwrap(), parse("{}").unwrap(), "{yaml}");
        }
        assert_ne!(
            parse(different[1]).unwrap(),
            parse(ramp).unwrap(),
            "a different step_duration"
        );
    }

    #[test]
    fn an_omitted_setting_differs_from_its_fallback_set_explicitly() {
        // Recovery falls back to the circuit's failure_rate_threshold, 0.5 by default.
        let omitted = parse("{}").unwrap();
        let explicit = parse("recovery:\n  failure_rate_threshold: 0.5").unwrap();
        assert_ne!(omitted, explicit);
        assert_ne!(omitted.recovery, explicit.recovery);
    }

    #[test]
    #[should_panic(expected = "failure_rate_threshold must be greater than 0.0")]
    fn a_config_changed_in_code_is_validated() {
        let mut config = parse("{}").unwrap();
        config.failure_rate_threshold = 0.0;
        super::CircuitBreaker::new(config);
    }

    #[test]
    fn an_unknown_mode_is_rejected() {
        parse("mode: observe").expect_err("only enforce and measure are modes");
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
    fn recovery_trials_of_zero_is_rejected() {
        parse("recovery: { trials: 0 }").expect_err("0 trials should be rejected");
    }

    #[test]
    fn recovery_trials_at_the_maximum_is_accepted() {
        let config = parse("recovery: { trials: 1000000 }").expect("the maximum is valid");
        assert_eq!(config.recovery.trials.get(), super::MAX_RECOVERY_TRIALS);
    }

    #[test]
    fn recovery_trials_above_the_maximum_is_rejected() {
        // Unbounded, outstanding trials could hold memory without limit.
        parse("recovery: { trials: 1000001 }")
            .expect_err("trials above the maximum should be rejected");
    }

    #[test]
    fn a_recovery_threshold_above_the_trip_threshold_is_rejected() {
        // The circuit would close at failure rates that trip it, and flap between them.
        let yaml = indoc! {"
            failure_rate_threshold: 0.5
            recovery:
              failure_rate_threshold: 0.6
        "};
        let error = parse(yaml)
            .expect_err("a recovery threshold above the trip threshold should be rejected");
        let message = format!("{error:?}");
        assert!(
            message.contains("recovery.failure_rate_threshold (0.6)")
                && message.contains("must not exceed failure_rate_threshold (0.5)"),
            "the error names both values: {message}"
        );
        let at_recovery_threshold = format!("offset: SourceOffset({})", yaml.find("0.6").unwrap());
        assert!(
            message.contains(&at_recovery_threshold),
            "the error points at recovery.failure_rate_threshold: {message}"
        );
    }

    #[test]
    fn a_recovery_threshold_equal_to_the_trip_threshold_is_valid() {
        let config = parse(indoc! {"
            failure_rate_threshold: 0.5
            recovery:
              failure_rate_threshold: 0.5
        "})
        .expect("equal thresholds are valid");
        assert_eq!(config.recovery.failure_rate_threshold, Some(0.5));
    }

    #[test]
    fn recovery_failure_rate_threshold_is_absent_by_default() {
        let config = parse("{}").expect("empty config should be valid");
        assert_eq!(config.recovery.failure_rate_threshold, None);
    }

    #[test]
    fn recovery_failure_rate_threshold_accepts_the_upper_bound() {
        let config = parse(indoc! {"
            failure_rate_threshold: 1.0
            recovery:
              failure_rate_threshold: 1.0
        "})
        .expect("1.0 is valid when the trip threshold is 1.0");
        assert_eq!(config.recovery.failure_rate_threshold, Some(1.0));
    }

    #[test]
    fn recovery_failure_rate_threshold_outside_its_range_is_rejected() {
        parse("recovery: { failure_rate_threshold: 0 }").expect_err("0 should be rejected");
        parse("recovery: { failure_rate_threshold: 1.1 }").expect_err("1.1 should be rejected");
    }

    #[test]
    fn max_sample_age_is_absent_by_default() {
        let config = parse("{}").expect("empty config should be valid");
        assert_eq!(config.max_sample_age, None);
    }

    #[test]
    fn max_sample_age_up_to_a_day_is_accepted() {
        let config = parse("max_sample_age: 24h").expect("24h is valid");
        assert_eq!(
            config.max_sample_age.map(|age| *age),
            Some(super::MAX_SAMPLE_AGE)
        );
    }

    #[test]
    fn max_sample_age_of_a_millisecond_is_accepted() {
        let config = parse("max_sample_age: 1ms").expect("1ms is valid");
        assert_eq!(
            config.max_sample_age.map(|age| *age),
            Some(super::MIN_SAMPLE_AGE)
        );
    }

    #[test]
    fn max_sample_age_outside_its_range_is_rejected() {
        parse("max_sample_age: 0s").expect_err("0s should be rejected");
        parse("max_sample_age: 500us").expect_err("less than 1ms should be rejected");
        parse("max_sample_age: 25h").expect_err("more than 24h should be rejected");
    }

    #[test]
    fn ramp_is_absent_by_default() {
        assert!(parse("{}").expect("valid").recovery.ramp.is_none());
    }

    #[test]
    fn valid_ramp_parses() {
        let config = parse(indoc! {"
            recovery:
              ramp:
                steps: [0.05, 0.5, 1.0]
                step_duration: 30s
        "})
        .expect("valid ramp should parse");
        let ramp = config.recovery.ramp.expect("ramp is set");
        assert_eq!(ramp.steps, [0.05, 0.5, 1.0]);
        assert_eq!(*ramp.step_duration, Duration::from_secs(30));
    }

    fn rejection(yaml: &str) -> String {
        let err = parse(yaml).expect_err("the config should be rejected");
        format!("{:?}", apollo_errors::miette::Report::new(err))
    }

    #[test]
    fn ramp_steps_out_of_range_are_rejected() {
        for yaml in [
            "recovery: { ramp: { steps: [0.0, 1.0], step_duration: 1s } }",
            "recovery: { ramp: { steps: [0.5, 1.5], step_duration: 1s } }",
            "recovery: { ramp: { steps: [-0.1, 1.0], step_duration: 1s } }",
        ] {
            let report = rejection(yaml);
            assert!(
                report.contains("greater than 0.0 and at most 1.0"),
                "{yaml}: {report}"
            );
        }
    }

    #[test]
    fn ramp_steps_that_do_not_increase_are_rejected() {
        for yaml in [
            "recovery: { ramp: { steps: [0.5, 0.25, 1.0], step_duration: 1s } }",
            "recovery: { ramp: { steps: [0.5, 0.5, 1.0], step_duration: 1s } }",
        ] {
            let report = rejection(yaml);
            assert!(
                report.contains("greater than the one before"),
                "{yaml}: {report}"
            );
        }
    }

    #[test]
    fn ramp_steps_that_do_not_end_at_one_are_rejected() {
        for yaml in [
            "recovery: { ramp: { steps: [0.5, 0.9], step_duration: 1s } }",
            "recovery: { ramp: { steps: [], step_duration: 1s } }",
        ] {
            let report = rejection(yaml);
            assert!(
                report.contains("the last step must be 1.0"),
                "{yaml}: {report}"
            );
        }
    }

    #[test]
    fn ramp_step_duration_of_zero_is_rejected() {
        let report = rejection("recovery: { ramp: { steps: [1.0], step_duration: 0s } }");
        assert!(
            report.contains("step_duration must be greater than zero"),
            "{report}"
        );
    }

    #[test]
    fn ramp_without_its_settings_is_rejected() {
        parse("recovery: { ramp: { steps: [1.0] } }").expect_err("step_duration is required");
        parse("recovery: { ramp: { step_duration: 1s } }").expect_err("steps are required");
    }

    #[test]
    fn consecutive_failures_of_zero_is_rejected() {
        parse("consecutive_failures: 0").expect_err("consecutive_failures of 0 should be rejected");
    }
}
