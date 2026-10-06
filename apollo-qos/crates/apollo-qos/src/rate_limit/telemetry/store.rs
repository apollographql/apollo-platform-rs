//! The `apollo.qos.rate_limit.store.duration` histogram and `apollo.qos.rate_limit.store` span of
//! each batch of global checks a check service forwards to its store.

use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::Context;
use opentelemetry::KeyValue;
use opentelemetry::context::FutureExt as _;
use opentelemetry::global::BoxedTracer;
use opentelemetry::metrics::Histogram;
use opentelemetry::trace::SpanKind;
use opentelemetry::trace::Status;
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::trace::Tracer as _;
use std::error::Error;
use std::future::Future;
use std::sync::Arc;
use std::time::Instant;
use tower::BoxError;

use super::ERROR_TYPE_ATTR;
use super::OTHER;
use crate::rate_limit::Decision;
use crate::rate_limit::store::StoreError;

const SPAN_NAME: &str = "apollo.qos.rate_limit.store";

/// The `error.type` of a batch dropped before it completed.
const CANCELLED: &str = "cancelled";

/// Histogram boundaries in seconds, from one millisecond to one second.
const BOUNDARIES: [f64; 9] = [0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0];

/// The answers of one batch, as a check service returns them.
type Answers = Result<Vec<Result<Decision, StoreError>>, BoxError>;

/// Measures the batches a check service forwards to its store. Clones share the instruments.
#[derive(Clone)]
pub(crate) struct StoreTelemetry {
    duration: Histogram<f64>,
    tracer: Arc<BoxedTracer>,
}

impl StoreTelemetry {
    pub(crate) fn new() -> Self {
        let scope = default_instrumentation_scope!().clone();
        let duration = opentelemetry::global::meter_with_scope(scope.clone())
            .f64_histogram("apollo.qos.rate_limit.store.duration")
            .with_description("Duration of one forwarded batch of global rate-limit checks")
            .with_unit("s")
            .with_boundaries(BOUNDARIES.to_vec())
            .build();
        Self {
            duration,
            tracer: Arc::new(opentelemetry::global::tracer_with_scope(scope)),
        }
    }

    /// Measure `batch`, from its first poll until it completes or is dropped, with one duration
    /// and one span.
    ///
    /// A batch fails when the service could not attempt it or any check has no answer; a quota
    /// rejection is an answer. A failed batch records the `error.type` of its top-level error, or
    /// of its first check without an answer, and its span has status Error.
    pub(crate) fn measure<F>(&self, batch: F) -> impl Future<Output = Answers> + Send + use<F>
    where
        F: Future<Output = Answers> + Send,
    {
        let telemetry = self.clone();
        async move {
            let span = telemetry
                .tracer
                .span_builder(SPAN_NAME)
                .with_kind(SpanKind::Internal)
                .start_with_context(&*telemetry.tracer, &Context::current());
            let context = Context::current_with_span(span);
            let mut measurement = Measurement {
                duration: telemetry.duration,
                context: context.clone(),
                start: Instant::now(),
                error_type: Some(CANCELLED),
            };
            let answers = batch.with_context(context).await;
            measurement.error_type = batch_error_type(&answers);
            answers
        }
    }
}

/// One batch being measured. Dropping it records the batch, as cancelled unless it completed.
struct Measurement {
    duration: Histogram<f64>,
    context: Context,
    start: Instant,
    error_type: Option<&'static str>,
}

impl Drop for Measurement {
    fn drop(&mut self) {
        let attributes: Vec<_> = self
            .error_type
            .map(|error_type| KeyValue::new(ERROR_TYPE_ATTR, error_type))
            .into_iter()
            .collect();
        self.duration
            .record(self.start.elapsed().as_secs_f64(), &attributes);
        let span = self.context.span();
        if let Some(error_type) = self.error_type {
            span.set_attributes(attributes);
            span.set_status(Status::error(error_type));
        }
        span.end();
    }
}

/// The `error.type` of a batch that failed, or `None` when every check has an answer.
fn batch_error_type(answers: &Answers) -> Option<&'static str> {
    match answers {
        Err(error) => Some(error_type(error.as_ref())),
        Ok(answers) => answers
            .iter()
            .find_map(|answer| answer.as_ref().err())
            .map(|error| match error {
                StoreError::Request(cause) => error_type(cause.as_ref()),
                StoreError::Protocol(_) => "protocol",
            }),
    }
}

/// The `error.type` of a failed store request: `unavailable`, `unauthorized`, `timeout` or
/// `protocol` for the first error in its source chain this crate recognizes, or `_OTHER`.
fn error_type(error: &(dyn Error + 'static)) -> &'static str {
    std::iter::successors(Some(error), |&error| error.source())
        .find_map(known_error_type)
        .unwrap_or(OTHER)
}

fn known_error_type(error: &(dyn Error + 'static)) -> Option<&'static str> {
    if error.is::<tower::timeout::error::Elapsed>() || error.is::<tokio::time::error::Elapsed>() {
        return Some("timeout");
    }
    #[cfg(feature = "redis")]
    if let Some(error_type) = crate::rate_limit::store::redis::redis_error_type(error) {
        return Some(error_type);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rate_limit::QuotaSnapshot;
    use crate::rate_limit::store::ProtocolError;
    use std::time::Duration;

    fn admitted() -> Result<Decision, StoreError> {
        Ok(Decision::Admitted {
            quota: QuotaSnapshot {
                remaining: 0,
                reset_after: Duration::from_secs(1),
            },
        })
    }

    fn failed(cause: impl Error + Send + Sync + 'static) -> Result<Decision, StoreError> {
        Err(StoreError::Request(Arc::new(cause)))
    }

    #[test]
    fn a_batch_fails_with_its_first_check_without_an_answer() {
        assert_eq!(batch_error_type(&Ok(vec![admitted(), admitted()])), None);

        let protocol = Err(ProtocolError::ReplyShape.into());
        let timeout = failed(tower::timeout::error::Elapsed::new());
        assert_eq!(
            batch_error_type(&Ok(vec![admitted(), protocol, timeout])),
            Some("protocol")
        );
        let timeout = failed(tower::timeout::error::Elapsed::new());
        let protocol = Err(ProtocolError::ReplyShape.into());
        assert_eq!(
            batch_error_type(&Ok(vec![timeout, protocol])),
            Some("timeout")
        );
    }

    #[test]
    fn an_unrecognized_error_is_other() {
        assert_eq!(batch_error_type(&Err("no store".into())), Some(OTHER));
        let unknown = failed(std::fmt::Error);
        assert_eq!(batch_error_type(&Ok(vec![unknown])), Some(OTHER));
    }
}
