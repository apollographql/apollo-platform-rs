//! HTTP request metrics layer.

use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
    time::Instant,
};

use opentelemetry::metrics::Histogram;
use pin_project_lite::pin_project;
use tower::{Layer, Service};

/// Layer that records HTTP request duration metrics.
#[derive(Clone)]
pub struct HttpMetricsLayer {
    histogram: Histogram<f64>,
}

impl HttpMetricsLayer {
    /// Creates a new metrics layer with the given histogram.
    pub fn new(histogram: Histogram<f64>) -> Self {
        Self { histogram }
    }
}

impl<S> Layer<S> for HttpMetricsLayer {
    type Service = HttpMetricsService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpMetricsService {
            inner,
            histogram: self.histogram.clone(),
        }
    }
}

/// Service that records HTTP request duration.
#[derive(Clone)]
pub struct HttpMetricsService<S> {
    inner: S,
    histogram: Histogram<f64>,
}

impl<S, Req, Res> Service<Req> for HttpMetricsService<S>
where
    S: Service<Req, Response = Res>,
{
    type Response = Res;
    type Error = S::Error;
    type Future = HttpMetricsFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Req) -> Self::Future {
        HttpMetricsFuture {
            inner: self.inner.call(req),
            histogram: self.histogram.clone(),
            start: Instant::now(),
        }
    }
}

pin_project! {
    /// Future that records request duration on completion.
    pub struct HttpMetricsFuture<F> {
        #[pin]
        inner: F,
        histogram: Histogram<f64>,
        start: Instant,
    }
}

impl<F, Res, Err> Future for HttpMetricsFuture<F>
where
    F: Future<Output = Result<Res, Err>>,
{
    type Output = Result<Res, Err>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match this.inner.poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(result) => {
                let duration_ms = this.start.elapsed().as_secs_f64() * 1000.0;
                this.histogram.record(duration_ms, &[]);
                Poll::Ready(result)
            }
        }
    }
}
