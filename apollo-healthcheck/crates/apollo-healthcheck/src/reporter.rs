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
