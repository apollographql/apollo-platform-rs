//! Implements a short-circuiting response future for QoS layers.

use apollo_errors::HeapErrorExt as _;
use bytes::Bytes;
use http::Response;
use http_body::Body;
use http_body_util::Either;
use http_body_util::Full;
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
        ShortCircuit {
            // Wrapped in an `Option` so we can consume it from the projected future,
            // which is a reference...
            response: Option<Response<ErrorBody>>,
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

pin_project_lite::pin_project! {
    /// Body type for error responses.
    pub struct ErrorBody {
        #[pin]
        contents: Full<Bytes>,
    }
}

impl ErrorBody {
    pub(crate) fn new(error: BoxError) -> Self {
        // This mimicks apollo_errors::ErrorLayer, but only the JSON response format.
        // TODO(@goto-bus-stop): follow up with content negotiation support
        Self {
            contents: Full::new(match error.to_json() {
                Ok(json) => serde_json::to_vec(&json)
                    .expect("serializing to vec does not fail")
                    .into(),
                Err(_) => {
                    Bytes::from_static(br#"{"errors":[{"message":"Internal server error"}]}"#)
                }
            }),
        }
    }
}

impl Body for ErrorBody {
    type Data = <Full<Bytes> as Body>::Data;
    type Error = <Full<Bytes> as Body>::Error;

    fn size_hint(&self) -> http_body::SizeHint {
        self.contents.size_hint()
    }

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        self.project().contents.poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.contents.is_end_stream()
    }
}

impl<Inner> ResponseFuture<Inner> {
    /// Create a response future for an inner service call.
    pub(crate) fn inner(fut: Inner) -> Self {
        Self {
            inner: ResponseFutureShape::Inner { fut },
        }
    }

    /// Create a response future that immediately responds with the given body.
    // TODO: this should take an `Accept` parameter for content negotiation!
    pub(crate) fn short_circuit(response: Response<ErrorBody>) -> Self {
        Self {
            inner: ResponseFutureShape::ShortCircuit {
                response: Some(response),
            },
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
    type Output = Result<Response<Either<RespBody, ErrorBody>>, BoxError>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match this.inner.project() {
            ResponseFutureProj::Inner { fut } => match ready!(fut.poll(cx)) {
                Ok(response) => Poll::Ready(Ok(response.map(Either::Left))),
                Err(err) => Poll::Ready(Err(err.into())),
            },
            ResponseFutureProj::ShortCircuit { response } => {
                let response = response.take().expect("guaranteed present on first call; we return Poll::Ready so this will not be called again");
                Poll::Ready(Ok(response.map(Either::Right)))
            }
            ResponseFutureProj::Error { error } => {
                let error = error.take().expect("guaranteed present on first call; we return Poll::Ready so this will not be called again");
                Poll::Ready(Err(error))
            }
        }
    }
}
