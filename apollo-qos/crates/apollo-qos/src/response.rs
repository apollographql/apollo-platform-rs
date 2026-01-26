//! Implements a short-circuiting response future for QoS layers.

use http::Response;
use std::task::Poll;
use std::task::ready;
use tower::BoxError;

pin_project_lite::pin_project! {
    /// Private response future so the enum shape isn't public.
    #[project = ResponseFutureProj]
    enum ResponseFutureShape<Inner> {
        Inner {
            #[pin]
            fut: Inner,
        },
        Error {
            // Wrapped in an `Option` so we can consume it from the projected future,
            // which is a reference...
            error: Option<BoxError>,
        },
    }
}

pin_project_lite::pin_project! {
    /// Response future for services that either call the inner service, or return a response
    /// immediately without calling the inner service.
    pub struct ResponseFuture<Inner> {
        #[pin]
        inner: ResponseFutureShape<Inner>,
    }
}

impl<Inner> ResponseFuture<Inner> {
    /// Create a response future for an inner service call.
    pub(crate) fn inner(fut: Inner) -> Self {
        Self {
            inner: ResponseFutureShape::Inner { fut },
        }
    }

    /// Create a response future that will immediately return an error.
    pub(crate) fn error(error: BoxError) -> Self {
        Self {
            inner: ResponseFutureShape::Error { error: Some(error) },
        }
    }
}

impl<Inner, RespBody, Error> std::future::Future for ResponseFuture<Inner>
where
    Inner: std::future::Future<Output = Result<Response<RespBody>, Error>>,
    Error: Into<BoxError>,
{
    type Output = Result<Response<RespBody>, BoxError>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match this.inner.project() {
            ResponseFutureProj::Inner { fut } => match ready!(fut.poll(cx)) {
                Ok(response) => Poll::Ready(Ok(response)),
                Err(err) => Poll::Ready(Err(err.into())),
            },
            ResponseFutureProj::Error { error } => {
                let error = error.take().expect("guaranteed present on first call; we return Poll::Ready so this will not be called again");
                Poll::Ready(Err(error))
            }
        }
    }
}
