//! Future for error service

use super::NegotiationConfig;
use apollo_errors_core::HeapErrorExt;
use bytes::{Buf, Bytes};
use http::{header, Response};
use http_body::Body;
use http_body_util::{BodyExt as _, Full};
use pin_project_lite::pin_project;
use std::{
    future::Future,
    marker::PhantomData,
    pin::Pin,
    task::{Context, Poll},
};
use tower::BoxError;

pin_project! {
    /// Future for ErrorService
    pub struct ErrorServiceFuture<F, ResBody> {
        #[pin]
        pub(super) inner: F,
        pub(super) config: NegotiationConfig,
        pub(super) accept: Option<String>,
        pub(super) poll_ready_error: Option<BoxError>,
        #[pin]
        pub(super) _marker: PhantomData<ResBody>,
    }
}

impl<F, ResBody, E> Future for ErrorServiceFuture<F, ResBody>
where
    F: Future<Output = Result<Response<ResBody>, E>>,
    E: Into<BoxError>,
    ResBody: Body + Send + Sync + 'static,
    ResBody::Data: Send,
    ResBody::Error: Into<BoxError>,
{
    type Output = Result<
        Response<http_body_util::combinators::BoxBody<Bytes, BoxError>>,
        std::convert::Infallible,
    >;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        // If we have a poll_ready error, return it immediately
        if let Some(error) = this.poll_ready_error.take() {
            return Poll::Ready(Ok(Self::render_error_response(
                &error,
                this.config,
                this.accept.as_deref(),
            )));
        }

        match this.inner.poll(cx) {
            Poll::Ready(Ok(response)) => {
                // Success - box the body and pass through
                let (parts, body) = response.into_parts();
                let boxed_body = body
                    .map_frame(|frame| {
                        frame.map_data(|mut data| data.copy_to_bytes(data.remaining()))
                    })
                    .map_err(Into::into)
                    .boxed();
                let response = Response::from_parts(parts, boxed_body);
                Poll::Ready(Ok(response))
            }
            Poll::Ready(Err(error)) => {
                let boxed_error = error.into();
                Poll::Ready(Ok(Self::render_error_response(
                    &boxed_error,
                    this.config,
                    this.accept.as_deref(),
                )))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<F, ResBody> ErrorServiceFuture<F, ResBody> {
    fn render_error_response(
        boxed_error: &BoxError,
        config: &NegotiationConfig,
        accept: Option<&str>,
    ) -> Response<http_body_util::combinators::BoxBody<Bytes, BoxError>> {
        // Error - render based on Accept header
        let (renderer, content_type) = config.negotiate_with_content_type(accept);

        // BoxError is Box<dyn Error + Send + Sync>.
        // Use HeapErrorExt trait methods which handle non-'static types
        let body_bytes = match renderer {
            super::Renderer::Json => {
                match boxed_error.to_json() {
                    Ok(json) => serde_json::to_vec(&json).unwrap_or_else(|_| {
                        // Fallback if final serialization somehow fails
                        br#"{"error":"INTERNAL_SERVER_ERROR","message":"Failed to serialize error"}"#.to_vec()
                    }),
                    Err(_) => {
                        // Field serialization failed - return internal server error
                        br#"{"error":"INTERNAL_SERVER_ERROR","message":"Failed to serialize error response"}"#.to_vec()
                    }
                }
            }
            super::Renderer::Html => {
                let html = boxed_error.to_html();
                html.into_bytes()
            }
            super::Renderer::GraphQL => {
                match boxed_error.to_graphql() {
                    Ok(graphql_error) => {
                        // Wrap in errors array for GraphQL response format
                        let graphql = serde_json::json!({ "errors": [graphql_error] });
                        serde_json::to_vec(&graphql).unwrap_or_else(|_| {
                            // Fallback if final serialization somehow fails
                            br#"{"errors":[{"message":"Internal server error"}]}"#.to_vec()
                        })
                    }
                    Err(_) => {
                        // Field serialization failed - return internal server error
                        br#"{"errors":[{"message":"Failed to serialize error response"}]}"#.to_vec()
                    }
                }
            }
            super::Renderer::Text => {
                let text = boxed_error.to_text();
                text.into_bytes()
            }
        };

        // Get HTTP status code from the error, or use 500 as default
        let status_code = boxed_error.http_status();

        // Create response with rendered error
        let body = Full::new(Bytes::from(body_bytes));
        let boxed_body = body
            .map_err(|_: std::convert::Infallible| unreachable!())
            .boxed();

        Response::builder()
            .status(status_code)
            .header(header::CONTENT_TYPE, content_type)
            .body(boxed_body)
            .unwrap_or_else(|_e| {
                // If we can't build the error response, return a minimal 500
                // This should never happen with valid headers and status codes
                let fallback_body = Full::new(Bytes::from_static(b"Internal Server Error"))
                    .map_err(|_: std::convert::Infallible| unreachable!())
                    .boxed();

                Response::builder()
                    .status(500)
                    .header(header::CONTENT_TYPE, "text/plain")
                    .body(fallback_body)
                    .unwrap_or_else(|_| {
                        // Ultimate fallback - this really should never happen
                        Response::new(
                            Full::new(Bytes::from_static(b"Internal Server Error"))
                                .map_err(|_: std::convert::Infallible| unreachable!())
                                .boxed(),
                        )
                    })
            })
    }
}
