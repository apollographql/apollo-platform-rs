//! HTTP client with tower middleware support for MCP transports.
//!
//! This module provides [`TowerHttpClient`], a [`StreamableHttpClient`] implementation
//! that wraps a tower `Service`, enabling the use of tower middleware (like trace
//! propagation) with rmcp's HTTP transport.
//!
//! # Example
//!
//! ```ignore
//! use apollo_opentelemetry::tower::ServiceBuilderExt;
//! use tower::ServiceBuilder;
//! use tower_reqwest::HttpClientLayer;
//!
//! // Create a reqwest client wrapped with tower middleware
//! let client = ServiceBuilder::new()
//!     .http_client_propagation()
//!     .layer(HttpClientLayer)
//!     .service(reqwest::Client::new());
//!
//! // Wrap it for use with rmcp
//! let mcp_client = TowerHttpClient::new(client);
//!
//! // Use with rmcp transport
//! let transport = StreamableHttpClientTransport::with_client(
//!     mcp_client,
//!     StreamableHttpClientTransportConfig::with_uri("http://localhost:8080/mcp"),
//! );
//! ```

use std::{collections::HashMap, sync::Arc};

use bytes::Bytes;
use futures::{StreamExt, stream::BoxStream};
use http::{Request, Response, header::ACCEPT};
use http_body_util::BodyExt;
use reqwest::Body;
use rmcp::{
    model::{ClientJsonRpcMessage, ServerJsonRpcMessage},
    transport::streamable_http_client::{
        SseError, StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
    },
};
use sse_stream::{Sse, SseStream};
use tower::Service;

// Header constants matching rmcp's definitions
const EVENT_STREAM_MIME_TYPE: &str = "text/event-stream";
const JSON_MIME_TYPE: &str = "application/json";
const HEADER_SESSION_ID: &str = "mcp-session-id";
const HEADER_LAST_EVENT_ID: &str = "last-event-id";

/// A [`StreamableHttpClient`] implementation that wraps a tower `Service`.
///
/// This allows using any tower middleware with rmcp's MCP transport, including
/// trace context propagation via [`http_client_propagation`].
///
/// [`http_client_propagation`]: apollo_opentelemetry::tower::ServiceBuilderExt::http_client_propagation
#[derive(Clone)]
pub struct TowerHttpClient<S> {
    service: S,
}

impl<S> TowerHttpClient<S> {
    /// Creates a new `TowerHttpClient` wrapping the given tower service.
    pub fn new(service: S) -> Self {
        Self { service }
    }
}

/// Error type for tower-based HTTP client operations.
#[derive(Debug)]
pub enum TowerHttpClientError {
    /// Error from the tower service.
    Service(String),
    /// Error building the HTTP request.
    Request(String),
    /// Error reading the response body.
    Body(String),
    /// Error parsing JSON response.
    Json(String),
}

impl std::fmt::Display for TowerHttpClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Service(e) => write!(f, "service error: {e}"),
            Self::Request(e) => write!(f, "request error: {e}"),
            Self::Body(e) => write!(f, "body error: {e}"),
            Self::Json(e) => write!(f, "json error: {e}"),
        }
    }
}

impl std::error::Error for TowerHttpClientError {}

impl<S, ResBody> StreamableHttpClient for TowerHttpClient<S>
where
    S: Service<Request<Body>, Response = Response<ResBody>> + Clone + Send + Sync + 'static,
    S::Error: std::error::Error + Send + Sync + 'static,
    S::Future: Send,
    ResBody: http_body::Body + Send + 'static,
    ResBody::Data: Send,
    ResBody::Error: std::error::Error + Send + Sync,
    Bytes: From<ResBody::Data>,
{
    type Error = TowerHttpClientError;

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_token: Option<String>,
        extra_headers: HashMap<http::HeaderName, http::HeaderValue>,
    ) -> Result<BoxStream<'static, Result<Sse, SseError>>, StreamableHttpError<Self::Error>> {
        let mut request_builder = Request::builder()
            .method(http::Method::GET)
            .uri(uri.as_ref())
            .header(ACCEPT, EVENT_STREAM_MIME_TYPE);

        if let Some(session_id) = session_id {
            request_builder = request_builder.header(HEADER_SESSION_ID, session_id.as_ref());
        }
        if let Some(last_event_id) = last_event_id {
            request_builder = request_builder.header(HEADER_LAST_EVENT_ID, last_event_id);
        }
        if let Some(auth_header) = auth_token {
            request_builder = request_builder
                .header(http::header::AUTHORIZATION, format!("Bearer {auth_header}"));
        }
        for (name, value) in extra_headers {
            request_builder = request_builder.header(name, value);
        }

        let request = request_builder.body(Body::default()).map_err(|e| {
            StreamableHttpError::Client(TowerHttpClientError::Request(e.to_string()))
        })?;

        let response = self.service.clone().call(request).await.map_err(|e| {
            StreamableHttpError::Client(TowerHttpClientError::Service(e.to_string()))
        })?;

        if response.status() == http::StatusCode::METHOD_NOT_ALLOWED {
            return Err(StreamableHttpError::ServerDoesNotSupportSse);
        }

        if !response.status().is_success() {
            return Err(StreamableHttpError::Client(TowerHttpClientError::Service(
                format!("HTTP error: {}", response.status()),
            )));
        }

        match response.headers().get(http::header::CONTENT_TYPE) {
            Some(ct) => {
                if !ct.as_bytes().starts_with(EVENT_STREAM_MIME_TYPE.as_bytes()) {
                    return Err(StreamableHttpError::UnexpectedContentType(Some(
                        String::from_utf8_lossy(ct.as_bytes()).to_string(),
                    )));
                }
            }
            None => {
                return Err(StreamableHttpError::UnexpectedContentType(None));
            }
        }

        // Convert body to byte stream
        let byte_stream = response
            .into_body()
            .into_data_stream()
            .filter_map(|result| async move {
                match result {
                    Ok(data) => Some(Ok(data)),
                    Err(_) => None,
                }
            })
            .map(|r: Result<_, std::convert::Infallible>| r.map(Bytes::from));

        let event_stream = SseStream::from_bytes_stream(byte_stream).boxed();
        Ok(event_stream)
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session: Arc<str>,
        auth_token: Option<String>,
        extra_headers: HashMap<http::HeaderName, http::HeaderValue>,
    ) -> Result<(), StreamableHttpError<Self::Error>> {
        let mut request_builder = Request::builder()
            .method(http::Method::DELETE)
            .uri(uri.as_ref())
            .header(HEADER_SESSION_ID, session.as_ref());

        if let Some(auth_header) = auth_token {
            request_builder = request_builder
                .header(http::header::AUTHORIZATION, format!("Bearer {auth_header}"));
        }
        for (name, value) in extra_headers {
            request_builder = request_builder.header(name, value);
        }

        let request = request_builder.body(Body::default()).map_err(|e| {
            StreamableHttpError::Client(TowerHttpClientError::Request(e.to_string()))
        })?;

        let response = self.service.clone().call(request).await.map_err(|e| {
            StreamableHttpError::Client(TowerHttpClientError::Service(e.to_string()))
        })?;

        if response.status() == http::StatusCode::METHOD_NOT_ALLOWED {
            log::debug!("server doesn't support deleting session");
            return Ok(());
        }

        if !response.status().is_success() {
            return Err(StreamableHttpError::Client(TowerHttpClientError::Service(
                format!("HTTP error: {}", response.status()),
            )));
        }

        Ok(())
    }

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_token: Option<String>,
        extra_headers: HashMap<http::HeaderName, http::HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        let body = serde_json::to_vec(&message)
            .map_err(|e| StreamableHttpError::Client(TowerHttpClientError::Json(e.to_string())))?;

        let mut request_builder = Request::builder()
            .method(http::Method::POST)
            .uri(uri.as_ref())
            .header(ACCEPT, [EVENT_STREAM_MIME_TYPE, JSON_MIME_TYPE].join(", "))
            .header(http::header::CONTENT_TYPE, JSON_MIME_TYPE);

        if let Some(auth_header) = auth_token {
            request_builder = request_builder
                .header(http::header::AUTHORIZATION, format!("Bearer {auth_header}"));
        }
        if let Some(session_id) = &session_id {
            request_builder = request_builder.header(HEADER_SESSION_ID, session_id.as_ref());
        }
        for (name, value) in extra_headers {
            request_builder = request_builder.header(name, value);
        }

        let request = request_builder.body(Body::from(body)).map_err(|e| {
            StreamableHttpError::Client(TowerHttpClientError::Request(e.to_string()))
        })?;

        let response = self.service.clone().call(request).await.map_err(|e| {
            StreamableHttpError::Client(TowerHttpClientError::Service(e.to_string()))
        })?;

        if !response.status().is_success() {
            return Err(StreamableHttpError::Client(TowerHttpClientError::Service(
                format!("HTTP error: {}", response.status()),
            )));
        }

        if response.status() == http::StatusCode::ACCEPTED {
            return Ok(StreamableHttpPostResponse::Accepted);
        }

        let content_type = response.headers().get(http::header::CONTENT_TYPE).cloned();
        let session_id = response
            .headers()
            .get(HEADER_SESSION_ID)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());

        match &content_type {
            Some(ct) if ct.as_bytes().starts_with(EVENT_STREAM_MIME_TYPE.as_bytes()) => {
                let byte_stream = response
                    .into_body()
                    .into_data_stream()
                    .filter_map(|result| async move {
                        match result {
                            Ok(data) => Some(Ok(data)),
                            Err(_) => None,
                        }
                    })
                    .map(|r: Result<_, std::convert::Infallible>| r.map(Bytes::from));

                let event_stream = SseStream::from_bytes_stream(byte_stream).boxed();
                Ok(StreamableHttpPostResponse::Sse(event_stream, session_id))
            }
            Some(ct) if ct.as_bytes().starts_with(JSON_MIME_TYPE.as_bytes()) => {
                let body_bytes = response
                    .into_body()
                    .collect()
                    .await
                    .map_err(|e| {
                        StreamableHttpError::Client(TowerHttpClientError::Body(e.to_string()))
                    })?
                    .to_bytes();

                let message: ServerJsonRpcMessage =
                    serde_json::from_slice(&body_bytes).map_err(|e| {
                        StreamableHttpError::Client(TowerHttpClientError::Json(e.to_string()))
                    })?;

                Ok(StreamableHttpPostResponse::Json(message, session_id))
            }
            _ => Err(StreamableHttpError::UnexpectedContentType(
                content_type.map(|ct| String::from_utf8_lossy(ct.as_bytes()).to_string()),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tower_http_client_error_display_service() {
        let error = TowerHttpClientError::Service("connection refused".to_string());
        assert_eq!(error.to_string(), "service error: connection refused");
    }

    #[test]
    fn tower_http_client_error_display_request() {
        let error = TowerHttpClientError::Request("invalid URI".to_string());
        assert_eq!(error.to_string(), "request error: invalid URI");
    }

    #[test]
    fn tower_http_client_error_display_body() {
        let error = TowerHttpClientError::Body("incomplete body".to_string());
        assert_eq!(error.to_string(), "body error: incomplete body");
    }

    #[test]
    fn tower_http_client_error_display_json() {
        let error = TowerHttpClientError::Json("invalid JSON".to_string());
        assert_eq!(error.to_string(), "json error: invalid JSON");
    }

    #[test]
    fn tower_http_client_new_creates_client() {
        // Simple test that the client can be constructed
        let service = tower::service_fn(|_req: Request<Body>| async {
            Ok::<_, std::convert::Infallible>(Response::new(reqwest::Body::default()))
        });
        let _client = TowerHttpClient::new(service);
    }
}
