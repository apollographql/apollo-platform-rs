//! A circuit that outlives the layers built on it.

use std::sync::{Arc, Mutex};

use super::CircuitBreakerConfig;
use super::state::{Circuit, lock};

/// A circuit that any number of [`CircuitBreakerLayer`]s can share.
///
/// Create one per protected dependency, outside the service stack, and pass a clone to
/// [`CircuitBreakerLayer::new`] each time the stack is built. Every layer built on the same
/// circuit drives it: a circuit opened through one layer rejects requests through all of them.
///
/// An application that rebuilds its stack on a configuration reload keeps the circuit, and so
/// keeps an open circuit open rather than sending full load back to a failing dependency. A
/// circuit's settings are fixed when it is created: to change them, create a new circuit.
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
    /// The circuit reports its metrics and spans once a layer is built on it, under that
    /// layer's name.
    pub fn new(config: CircuitBreakerConfig) -> Self {
        Self {
            circuit: Arc::new(Mutex::new(Circuit::new(&config))),
        }
    }

    /// Report under `name` through the current global meter provider, and hand over the shared
    /// circuit for a layer to drive.
    pub(super) fn bind(self, name: &str) -> Arc<Mutex<Circuit>> {
        lock(&self.circuit).bind(name);
        self.circuit
    }
}

impl From<CircuitBreakerConfig> for CircuitBreaker {
    fn from(config: CircuitBreakerConfig) -> Self {
        Self::new(config)
    }
}
