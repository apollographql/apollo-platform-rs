//! A circuit that outlives the layers built on it.

use std::sync::{Arc, Mutex};

use super::state::{Circuit, lock};
use super::{CircuitBreakerConfig, CircuitState, Mode};

/// A circuit that any number of [`CircuitBreakerLayer`]s can share.
///
/// Create one per protected dependency, outside the service stack, and pass a clone to
/// [`CircuitBreakerLayer::new`] each time the stack is built. Every layer built on the same
/// circuit drives it: a circuit opened through one layer rejects requests through all of them.
///
/// An application that rebuilds its stack on a configuration reload keeps the circuit, and so
/// keeps an open circuit open rather than sending full load back to a failing dependency. A
/// circuit's settings are fixed when it is created, except its mode, which
/// [`set_mode`](Self::set_mode) changes: to change any other setting, create a new circuit.
///
/// # Example
///
/// ```rust
/// use apollo_qos::circuit_breaker::{
///     CircuitBreaker, CircuitBreakerConfig, CircuitBreakerLayer, classifiers,
/// };
/// use http::Request;
/// use tower::ServiceBuilder;
///
/// let parser = apollo_configuration::ConfigParser::<CircuitBreakerConfig>::builder()
///     .build()
///     .unwrap();
///
/// // Once, when the application starts.
/// let config = parser.parse_yaml("open_duration: 30s").expect("it's valid yaml");
/// let circuit = CircuitBreaker::new(config);
///
/// // Each time the service stack is built, including on a reload that keeps the circuit's
/// // settings.
/// let http_client = tower::service_fn(async |_req: Request<()>| {
///     Ok::<_, tower::BoxError>(http::Response::new("example".to_string()))
/// });
/// let service = ServiceBuilder::new()
///     .layer(CircuitBreakerLayer::new(
///         "payments-subgraph",
///         circuit.clone(),
///         classifiers::http_server_errors(),
///     ))
///     .service(http_client);
/// ```
///
/// [`CircuitBreakerLayer`]: super::CircuitBreakerLayer
/// [`CircuitBreakerLayer::new`]: super::CircuitBreakerLayer::new
#[derive(Clone)]
pub struct CircuitBreaker {
    circuit: Arc<Mutex<Circuit>>,
}

impl CircuitBreaker {
    /// Create a closed circuit.
    ///
    /// The circuit reports nothing itself. Each layer built on it reports the circuit's
    /// metrics and spans under that layer's name.
    ///
    /// # Panics
    /// Panics if `config` fails validation, for example with a `failure_rate_threshold` of `0.0`.
    /// A config read with [`ConfigParser`](apollo_configuration::ConfigParser) has already passed
    /// it.
    pub fn new(config: CircuitBreakerConfig) -> Self {
        let config =
            apollo_configuration::validate(config).expect("invalid circuit breaker config");
        Self {
            circuit: Arc::new(Mutex::new(Circuit::new(&config))),
        }
    }

    /// The shared circuit, for a layer to drive.
    pub(super) fn into_shared(self) -> Arc<Mutex<Circuit>> {
        self.circuit
    }

    /// The circuit's current state, the one its `apollo.qos.circuit_breaker.state` metric
    /// reports.
    ///
    /// A measuring circuit reports its real state too: it opens and recovers as an enforcing
    /// one would, though it forwards every request. An open circuit reads
    /// [`CircuitState::Open`] until the first request after `open_duration` moves it to
    /// [`CircuitState::HalfOpen`].
    pub fn state(&self) -> CircuitState {
        lock(&self.circuit).state()
    }

    /// Change the circuit's mode, keeping everything else about it.
    ///
    /// The circuit's state, window, outstanding trials and any ramp in progress are kept, and
    /// the new mode applies from the next request. Switching an open circuit to
    /// [`Mode::Enforce`] rejects requests for the rest of its cooldown, and switching it to
    /// [`Mode::Measure`] forwards them. Every layer and service built from this handle follows.
    /// The state metric moves with the mode, at each layer's next request: its series under the
    /// old `mode` drop to `0`, and those under the new one report the current state. No
    /// transition is counted.
    ///
    /// To change any other setting, build a new handle: its circuit starts closed.
    ///
    /// To tell whether a reload changed a circuit's settings, compare the old and new
    /// [`CircuitBreakerConfig`]. Two configs are equal when every setting is the same as
    /// written: `recovery.failure_rate_threshold` left out is not equal to the same value
    /// written out, even though it falls back to the circuit's `failure_rate_threshold`. `mode`
    /// is compared too; to keep a circuit across a mode change, set the old config's `mode` to
    /// the new one, compare, and call `set_mode` when only the mode differs.
    pub fn set_mode(&self, mode: Mode) {
        lock(&self.circuit).set_mode(mode);
    }
}

impl From<CircuitBreakerConfig> for CircuitBreaker {
    fn from(config: CircuitBreakerConfig) -> Self {
        Self::new(config)
    }
}
