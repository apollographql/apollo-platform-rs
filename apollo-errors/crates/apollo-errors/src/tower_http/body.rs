//! Body type for error service responses

use bytes::{Buf, Bytes};
use http_body::{Body, Frame, SizeHint};
use http_body_util::Full;
use pin_project_lite::pin_project;
use std::{
    pin::Pin,
    task::{Context, Poll},
};
use tower::BoxError;

pin_project! {
    /// Response body for [`ErrorService`](super::ErrorService).
    ///
    /// This enum body type avoids boxing by handling both success (passthrough) and
    /// error responses in a single concrete type. It also preserves size hints from
    /// the inner body, enabling correct `Content-Length` headers.
    #[project = ErrorBodyProj]
    pub enum ErrorBody<B> {
        /// Passthrough variant wrapping the downstream service's body.
        /// Data frames are converted from `B::Data` to `Bytes`.
        Passthrough {
            #[pin]
            inner: B,
        },
        /// Rendered variant containing a rendered error response body.
        Rendered {
            #[pin]
            inner: Full<Bytes>,
        },
    }
}

impl<B> ErrorBody<B> {
    /// Create a passthrough body wrapping the inner body.
    pub fn passthrough(body: B) -> Self {
        Self::Passthrough { inner: body }
    }

    /// Create an error body from bytes.
    pub fn error(bytes: Bytes) -> Self {
        Self::Rendered {
            inner: Full::new(bytes),
        }
    }
}

impl<B> Body for ErrorBody<B>
where
    B: Body,
    B::Data: Buf,
    B::Error: Into<BoxError>,
{
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match self.project() {
            ErrorBodyProj::Passthrough { inner } => match inner.poll_frame(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(None) => Poll::Ready(None),
                Poll::Ready(Some(Ok(frame))) => {
                    let frame = frame.map_data(|mut data| data.copy_to_bytes(data.remaining()));
                    Poll::Ready(Some(Ok(frame)))
                }
                Poll::Ready(Some(Err(err))) => Poll::Ready(Some(Err(err.into()))),
            },
            ErrorBodyProj::Rendered { inner } => match inner.poll_frame(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(None) => Poll::Ready(None),
                Poll::Ready(Some(Ok(frame))) => Poll::Ready(Some(Ok(frame))),
                Poll::Ready(Some(Err(infallible))) => match infallible {},
            },
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            Self::Passthrough { inner } => inner.is_end_stream(),
            Self::Rendered { inner } => inner.is_end_stream(),
        }
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Self::Passthrough { inner } => inner.size_hint(),
            Self::Rendered { inner } => inner.size_hint(),
        }
    }
}
