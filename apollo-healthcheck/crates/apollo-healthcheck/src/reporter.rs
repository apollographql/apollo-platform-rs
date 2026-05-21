//! Tower middleware that drives a [`ReadinessSignal`] from observed responses.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use pin_project_lite::pin_project;
use tower::{Layer, Service};

use crate::ReadinessSignal;

/// Result of classifying a response.
///
/// Returned by a [`HealthClassifier`] to indicate whether a response should
/// cause the associated [`ReadinessSignal`] to be marked unhealthy.
pub enum HealthClassification<R> {
    /// The response indicates an unhealthy condition. The signal is marked
    /// unhealthy using `R`'s [`Display`](fmt::Display) representation as the reason.
    Unhealthy(R),
    /// The response indicates normal operation. The signal is left unchanged;
    /// TTL-based auto-recovery handles the eventual transition back to healthy.
    /// Call [`ReadinessSignal::clear`] directly when immediate recovery is needed.
    Healthy,
}

/// Classifies a response as [`Healthy`](HealthClassification::Healthy) or
/// [`Unhealthy`](HealthClassification::Unhealthy).
///
/// Any closure of the form `Fn(&Res) -> HealthClassification<R>` where `R: Display`
/// implements this trait automatically — no explicit struct required.
pub trait HealthClassifier<Res> {
    /// The reason type attached to an unhealthy classification.
    type Reason: fmt::Display;

    /// Classify `response`, returning whether it represents an unhealthy condition.
    fn classify(&self, response: &Res) -> HealthClassification<Self::Reason>;
}

impl<F, Res, R> HealthClassifier<Res> for F
where
    F: Fn(&Res) -> HealthClassification<R>,
    R: fmt::Display,
{
    type Reason = R;

    fn classify(&self, response: &Res) -> HealthClassification<R> {
        self(response)
    }
}

/// Tower [`Layer`] that drives a [`ReadinessSignal`] based on observed responses.
///
/// Each response returned by the inner service is passed to the classifier. When
/// the classifier returns [`Unhealthy`](HealthClassification::Unhealthy), the
/// signal is marked unhealthy. When the inner service returns an error, the signal
/// is always marked unhealthy regardless of the classifier.
///
/// All clones of a layer share the same underlying signal.
///
/// # Example
///
/// ```rust
/// use apollo_healthcheck::{ReadinessSignal, HealthReporterLayer, HealthClassification};
/// use tower::ServiceBuilder;
///
/// let (signal, _indicator) = ReadinessSignal::pair("backpressure");
///
/// let layer = HealthReporterLayer::new(
///     signal,
///     |res: &http::Response<()>| {
///         if res.status() == 503 {
///             HealthClassification::Unhealthy("overloaded")
///         } else {
///             HealthClassification::Healthy
///         }
///     },
/// );
/// ```
#[derive(Clone)]
pub struct HealthReporterLayer<C> {
    signal: ReadinessSignal,
    classifier: C,
}

impl<C> HealthReporterLayer<C> {
    /// Create a layer that drives `signal` using `classifier`.
    pub fn new(signal: ReadinessSignal, classifier: C) -> Self {
        Self { signal, classifier }
    }
}

impl<C, S> Layer<S> for HealthReporterLayer<C>
where
    C: Clone,
{
    type Service = HealthReporterService<C, S>;

    fn layer(&self, inner: S) -> Self::Service {
        HealthReporterService {
            signal: self.signal.clone(),
            classifier: self.classifier.clone(),
            inner,
        }
    }
}

/// Tower service produced by [`HealthReporterLayer`].
#[derive(Clone)]
pub struct HealthReporterService<C, S> {
    signal: ReadinessSignal,
    classifier: C,
    inner: S,
}

impl<C, S, Req> Service<Req> for HealthReporterService<C, S>
where
    C: HealthClassifier<S::Response> + Clone,
    S: Service<Req>,
    S::Error: fmt::Display,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = HealthReporterFuture<C, S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        HealthReporterFuture {
            inner: self.inner.call(req),
            signal: self.signal.clone(),
            classifier: self.classifier.clone(),
        }
    }
}

pin_project! {
    /// Future returned by [`HealthReporterService`].
    pub struct HealthReporterFuture<C, F> {
        #[pin]
        inner: F,
        signal: ReadinessSignal,
        classifier: C,
    }
}

impl<C, F, Res, E> Future for HealthReporterFuture<C, F>
where
    C: HealthClassifier<Res>,
    F: Future<Output = Result<Res, E>>,
    E: fmt::Display,
{
    type Output = Result<Res, E>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match ready!(this.inner.poll(cx)) {
            Ok(response) => {
                if let HealthClassification::Unhealthy(reason) = this.classifier.classify(&response)
                {
                    this.signal.report_unhealthy(reason.to_string());
                }
                Poll::Ready(Ok(response))
            }
            Err(error) => {
                this.signal.report_unhealthy(error.to_string());
                Poll::Ready(Err(error))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fmt;
    use std::time::Duration;

    use http::{Request, Response, StatusCode};
    use quanta::Clock;
    use tower::{Service, ServiceBuilder, ServiceExt as _};

    use super::*;
    use crate::{IndicatorStatus, ReadinessSignal};

    /// Classifier that maps 503 → `Unhealthy("overloaded")` and everything else → `Healthy`.
    fn status_classifier(res: &Response<()>) -> HealthClassification<&'static str> {
        if res.status() == StatusCode::SERVICE_UNAVAILABLE {
            HealthClassification::Unhealthy("overloaded")
        } else {
            HealthClassification::Healthy
        }
    }

    /// Call a service once with an empty request, returning its result.
    async fn call_once<S>(svc: &mut S) -> Result<S::Response, S::Error>
    where
        S: Service<Request<()>>,
        S::Error: fmt::Debug,
    {
        svc.ready().await.unwrap().call(Request::new(())).await
    }

    #[tokio::test]
    async fn unhealthy_classification_calls_report_unhealthy() {
        let (signal, indicator) = ReadinessSignal::pair("test");

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, status_classifier))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::builder().status(503).body(()).unwrap())
            }));

        call_once(&mut svc).await.unwrap();

        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, .. } => assert_eq!(reason, "overloaded"),
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn healthy_classification_does_not_update_signal() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        // Pre-mark unhealthy so we can confirm Healthy is a no-op, not a clear
        signal.report_unhealthy("pre-existing");

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, |_: &Response<()>| {
                HealthClassification::<&str>::Healthy
            }))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::new(()))
            }));

        call_once(&mut svc).await.unwrap();

        assert!(
            matches!(indicator.status(), IndicatorStatus::Unhealthy { .. }),
            "Healthy classification must not clear a pre-existing unhealthy state"
        );
    }

    #[tokio::test]
    async fn signal_auto_recovers_to_healthy_after_ttl_elapses() {
        let (clock, mock) = Clock::mock();
        let ttl = Duration::from_secs(30);
        let (signal, indicator) = ReadinessSignal::pair_with_ttl_and_clock("test", ttl, clock);

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, status_classifier))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::builder().status(503).body(()).unwrap())
            }));

        call_once(&mut svc).await.unwrap();
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));

        mock.increment(ttl);

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[tokio::test]
    async fn repeated_unhealthy_responses_reset_ttl() {
        let (clock, mock) = Clock::mock();
        let ttl = Duration::from_secs(30);
        let (signal, indicator) = ReadinessSignal::pair_with_ttl_and_clock("test", ttl, clock);

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, status_classifier))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::builder().status(503).body(()).unwrap())
            }));

        // First 503 — arms deadline at t+30s
        call_once(&mut svc).await.unwrap();
        // Advance halfway through the window
        mock.increment(ttl / 2); // t = 15s
        // Second 503 — resets deadline to t+30s = 45s
        call_once(&mut svc).await.unwrap();
        // Advance past the original deadline (30s) but not the reset one (45s)
        mock.increment(ttl / 2 + Duration::from_secs(1)); // t = 31s

        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }

    #[tokio::test]
    async fn inner_service_error_reports_unhealthy_with_error_display() {
        let (signal, indicator) = ReadinessSignal::pair("test");

        // Classifier always returns Healthy — the inner error overrides it
        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, |_: &Response<()>| {
                HealthClassification::<&str>::Healthy
            }))
            .service(tower::service_fn(|_: Request<()>| async {
                Err::<Response<()>, _>(String::from("connection reset"))
            }));

        let result = call_once(&mut svc).await;
        assert!(result.is_err());

        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, .. } => assert_eq!(reason, "connection reset"),
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn response_is_returned_unchanged() {
        let (signal, _indicator) = ReadinessSignal::pair("test");

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, |_: &Response<&str>| {
                HealthClassification::<&str>::Healthy
            }))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::builder().status(200).body("hello world").unwrap())
            }));

        let resp = call_once(&mut svc).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(*resp.body(), "hello world");
    }

    #[tokio::test]
    async fn layer_clones_share_the_same_signal() {
        let (signal, indicator) = ReadinessSignal::pair("test");
        let layer = HealthReporterLayer::new(signal, status_classifier);

        // Drive unhealthy via a service produced from a clone of the layer
        let mut svc = ServiceBuilder::new()
            .layer(layer.clone())
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::builder().status(503).body(()).unwrap())
            }));
        call_once(&mut svc).await.unwrap();

        // The original layer's indicator is driven because all clones share the signal
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }

    #[tokio::test]
    async fn closure_with_custom_reason_enum_is_accepted() {
        #[derive(Debug)]
        enum Reason {
            HighLatency(u64),
        }

        impl fmt::Display for Reason {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    Self::HighLatency(ms) => write!(f, "latency threshold breached: {ms}ms"),
                }
            }
        }

        let (signal, indicator) = ReadinessSignal::pair("test");

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal, |_: &Response<()>| {
                HealthClassification::Unhealthy(Reason::HighLatency(500))
            }))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::new(()))
            }));

        call_once(&mut svc).await.unwrap();

        match indicator.status() {
            IndicatorStatus::Unhealthy { reason, .. } => {
                assert_eq!(reason, "latency threshold breached: 500ms");
            }
            other => panic!("expected Unhealthy, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn signal_clear_recovers_immediately_without_waiting_for_ttl() {
        let (signal, indicator) = ReadinessSignal::pair("test");

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(signal.clone(), status_classifier))
            .service(tower::service_fn(|_: Request<()>| async {
                Ok::<_, String>(Response::builder().status(503).body(()).unwrap())
            }));

        call_once(&mut svc).await.unwrap();
        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));

        signal.clear();

        assert_eq!(indicator.status(), IndicatorStatus::Healthy);
    }

    #[tokio::test]
    async fn composes_in_service_builder_generic_over_body_type() {
        // HealthReporterLayer imposes no constraints on request or response body types.
        // This test uses String request bodies and Vec<u8> response bodies to confirm the
        // layer works end-to-end regardless of the body types used by the inner service.
        let (signal, indicator) = ReadinessSignal::pair("test");

        let mut svc = ServiceBuilder::new()
            .layer(HealthReporterLayer::new(
                signal,
                |res: &Response<Vec<u8>>| {
                    if res.status() == StatusCode::SERVICE_UNAVAILABLE {
                        HealthClassification::Unhealthy("overloaded")
                    } else {
                        HealthClassification::Healthy
                    }
                },
            ))
            .service(tower::service_fn(|_req: Request<String>| async {
                Ok::<_, String>(
                    Response::builder()
                        .status(503)
                        .body(Vec::<u8>::new())
                        .unwrap(),
                )
            }));

        svc.ready()
            .await
            .unwrap()
            .call(Request::new(String::from("payload")))
            .await
            .unwrap();

        assert!(matches!(
            indicator.status(),
            IndicatorStatus::Unhealthy { .. }
        ));
    }
}
