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
    #[project = ErrorBodyInnerProj]
    enum ErrorBodyInner<B> {
        Passthrough {
            #[pin]
            inner: B,
        },
        Rendered {
            #[pin]
            inner: Full<Bytes>,
        },
    }
}

pin_project! {
    /// Response body for [`ErrorService`](super::ErrorService).
    ///
    /// This body type avoids boxing by handling both success (passthrough) and
    /// error responses in a single concrete type. It also preserves size hints from
    /// the inner body, enabling correct `Content-Length` headers.
    pub struct ErrorBody<B> {
        #[pin]
        inner: ErrorBodyInner<B>,
    }
}

impl<B> ErrorBody<B> {
    /// Create a passthrough body wrapping the inner body.
    pub fn passthrough(body: B) -> Self {
        Self {
            inner: ErrorBodyInner::Passthrough { inner: body },
        }
    }

    /// Create an error body from bytes.
    pub fn error(bytes: Bytes) -> Self {
        Self {
            inner: ErrorBodyInner::Rendered {
                inner: Full::new(bytes),
            },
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
        match self.project().inner.project() {
            ErrorBodyInnerProj::Passthrough { inner } => match inner.poll_frame(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(None) => Poll::Ready(None),
                Poll::Ready(Some(Ok(frame))) => {
                    let frame = frame.map_data(|mut data| data.copy_to_bytes(data.remaining()));
                    Poll::Ready(Some(Ok(frame)))
                }
                Poll::Ready(Some(Err(err))) => Poll::Ready(Some(Err(err.into()))),
            },
            ErrorBodyInnerProj::Rendered { inner } => match inner.poll_frame(cx) {
                Poll::Pending => Poll::Pending,
                Poll::Ready(None) => Poll::Ready(None),
                Poll::Ready(Some(Ok(frame))) => Poll::Ready(Some(Ok(frame))),
                Poll::Ready(Some(Err(infallible))) => match infallible {},
            },
        }
    }

    fn is_end_stream(&self) -> bool {
        match &self.inner {
            ErrorBodyInner::Passthrough { inner } => inner.is_end_stream(),
            ErrorBodyInner::Rendered { inner } => inner.is_end_stream(),
        }
    }

    fn size_hint(&self) -> SizeHint {
        match &self.inner {
            ErrorBodyInner::Passthrough { inner } => inner.size_hint(),
            ErrorBodyInner::Rendered { inner } => inner.size_hint(),
        }
    }
}
