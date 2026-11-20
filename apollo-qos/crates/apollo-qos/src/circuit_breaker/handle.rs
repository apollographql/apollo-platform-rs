//! A circuit that outlives the layers built from it.

use std::sync::{Arc, Mutex};

use super::CircuitBreakerConfig;
use super::layer::CircuitBreakerLayer;
use super::state::{Circuit, lock};

/// A circuit that any number of [`CircuitBreakerLayer`]s can share.
///
/// Create one per protected dependency, outside the service stack, and build a layer from it
/// with [`layer`](Self::layer) each time the stack is built. Every layer built from the same
/// handle, and every clone of the handle, drives the same circuit: a circuit opened through one
/// layer rejects requests through all of them.
///
/// An application that rebuilds its stack on a configuration reload keeps the handle, and so
/// keeps an open circuit open rather than sending full load back to a failing dependency. A
/// circuit's settings are fixed when it is created: to change them, create a new handle.
///
/// # Example
///
/// ```rust
/// use apollo_qos::circuit_breaker::{CircuitBreaker, CircuitBreakerConfig, classifiers};
/// use http::Request;
/// use tower::ServiceBuilder;
///
/// let parser = apollo_configuration::ConfigParser::<CircuitBreakerConfig>::builder()
///     .build()
///     .unwrap();
///
/// // Once, when the application starts.
/// let circuit = CircuitBreaker::new(
///     "payments-subgraph",
///     parser.parse_yaml("open_duration: 30s").expect("it's valid yaml"),
/// );
///
/// // Each time the service stack is built.
/// let http_client = tower::service_fn(async |_req: Request<()>| {
///     Ok::<_, tower::BoxError>(http::Response::new("example".to_string()))
/// });
/// let service = ServiceBuilder::new()
///     .layer(circuit.layer(classifiers::http_server_errors()))
///     .service(http_client);
///
/// // On a reload that keeps the circuit's settings: build the new stack from the same handle.
/// let rebuilt = circuit.layer(classifiers::http_server_errors());
/// ```
#[derive(Clone)]
pub struct CircuitBreaker {
    circuit: Arc<Mutex<Circuit>>,
}

impl CircuitBreaker {
    /// Create a closed circuit.
    ///
    /// `name` identifies the circuit in every metric and span it emits, for as long as the
    /// circuit exists. Use a name that identifies the protected dependency, such as
    /// `"products"`. Two handles with the same name are two independent circuits reporting
    /// under one name, so create one handle per dependency and share it.
    ///
    /// The circuit's metrics read `0` for every state once the handle, its clones and every
    /// layer and service built from them have been dropped.
    pub fn new(name: &str, config: CircuitBreakerConfig) -> Self {
        Self {
            circuit: Arc::new(Mutex::new(Circuit::new(name, &config))),
        }
    }

    /// Build a layer that drives this circuit.
    ///
    /// `classifier` answers an [`Outcome`](super::Outcome) for each response from the inner
    /// service, as for [`CircuitBreakerLayer::new`]. Layers built from one handle may use
    /// different classifiers; their outcomes all count towards the same circuit.
    pub fn layer<C>(&self, classifier: C) -> CircuitBreakerLayer<C> {
        CircuitBreakerLayer::from_circuit(Arc::clone(&self.circuit), classifier)
    }

    /// Take the circuit's metric instruments again from the current global meter provider,
    /// keeping its state and settings.
    ///
    /// Call this after installing a new global meter provider. Instruments taken from a provider
    /// that has since been shut down record nothing, so a kept circuit's metrics stop being
    /// exported until it is rebound.
    pub fn rebind_metrics(&self) {
        lock(&self.circuit).rebind_metrics();
    }
}
