use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::{AddValueGuard, CounterExt as _};
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;

pub(super) const SPAN_NAME: &str = "apollo.sigv4.signing";
const METRIC_NAME: &str = "apollo.sigv4.signing.requests";
const METRIC_UNIT: &str = "{request}";
pub(super) const ATTR_SERVICE: &str = "apollo.sigv4.signing.service";
pub(super) const ATTR_REGION: &str = "cloud.region";
pub(super) const ATTR_ERROR: &str = "error.type";

/// `error.type` value for a credential resolution failure.
pub(super) const ERROR_TYPE_CREDENTIAL: &str = "credential_error";
/// `error.type` value for a signing computation failure.
pub(super) const ERROR_TYPE_SIGNING: &str = "signing_error";

/// Cached request counter shared across all clones of the signing layer.
#[derive(Clone, Debug)]
pub(super) struct Instruments {
    sign_requests: Counter<u64>,
}

impl Instruments {
    pub(super) fn new() -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let sign_requests = meter
            .u64_counter(METRIC_NAME)
            .with_description("Number of SigV4 signing attempts")
            .with_unit(METRIC_UNIT)
            .build();
        Self { sign_requests }
    }

    /// Returns a guard that increments `apollo.sigv4.signing.requests` on drop.
    /// Call [`AddValueGuard::set`] before dropping to attach `error.type` on failure.
    pub(super) fn start(&self, service_name: &str) -> AddValueGuard<u64> {
        self.sign_requests
            .add_on_drop(1, [KeyValue::new(ATTR_SERVICE, service_name.to_owned())])
    }
}
