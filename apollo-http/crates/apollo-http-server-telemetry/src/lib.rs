//! HTTP server telemetry for Apollo platform.
//!
//! Provides a [`ServiceBuilderExt`] extension for tower's [`ServiceBuilder`] with
//! [`.http_server_telemetry()`](ServiceBuilderExt::http_server_telemetry) that instruments
//! HTTP servers following [OpenTelemetry HTTP semantic conventions].
//!
//! # What gets recorded
//!
//! Each request produces:
//!
//! - A **span** with kind `Server` named `{METHOD}` or `{METHOD} {route}` when a route is
//!   available. Required and recommended attributes from the OTel semconv are recorded
//!   automatically. Opt-in span attributes (`http.request.body.size`,
//!   `http.response.body.size`, `url.query`) can be enabled via
//!   [`HttpServerTelemetryConfig`].
//!
//! - Four **metrics**:
//!   - `http.server.request.duration` — request duration in seconds
//!   - `http.server.active_requests` — number of in-flight requests
//!   - `http.server.request.body.size` — request body size in bytes (opt-in via [`HttpServerTelemetryConfig`])
//!   - `http.server.response.body.size` — response body size in bytes (opt-in via [`HttpServerTelemetryConfig`])
//!
//! # Placement
//!
//! Call `.http_server_telemetry()` first in the [`ServiceBuilder`] chain so the span and
//! metrics cover the full request lifecycle, including any middleware added after it.
//!
//! # Example
//!
//! ```no_run
//! use apollo_http_server_telemetry::{HttpServerTelemetryConfig, ServiceBuilderExt};
//! # use apollo_http_shared::body::CountingBody;
//! use bytes::Bytes;
//! use http_body_util::Empty;
//! use tower::ServiceBuilder;
//!
//! # fn wrap<S>(inner: S) -> impl tower::Service<http::Request<Empty<Bytes>>>
//! # where S: tower::Service<http::Request<CountingBody<Empty<Bytes>>>, Response = http::Response<Empty<Bytes>>, Error = std::convert::Infallible> {
//! ServiceBuilder::new()
//!     .http_server_telemetry(HttpServerTelemetryConfig::default())
//!     .service(inner)
//! # }
//! ```
//!
//! # Request body type
//!
//! The layer wraps incoming request bodies in [`CountingBody`](apollo_http_shared::body::CountingBody)
//! before passing them to the inner service. Your inner service must accept
//! `http::Request<CountingBody<ReqBody>>` where `ReqBody` is the original body type.
//!
//! # Route templates
//!
//! Insert [`HttpRoute`] into request extensions to populate `http.route` and use the route
//! in the span name:
//!
//! ```no_run
//! use apollo_http_server_telemetry::HttpRoute;
//! use http::Request;
//!
//! let mut request = Request::new(());
//! request.extensions_mut().insert(HttpRoute("/users/{id}".into()));
//! ```
//!
//! # Connection info
//!
//! Insert [`HttpConnectionInfo`] into request extensions to populate `client.address`,
//! `client.port`, `network.peer.address`, and `network.peer.port` on spans.
//!
//! `peer_*` fields are the raw TCP peer (always the immediate connection). `client_*` fields
//! are the logical originating client — set them from `X-Forwarded-For` / `Forwarded` headers
//! when behind a proxy, or the same as `peer_*` for direct connections.
//!
//! ```ignore
//! use std::net::SocketAddr;
//! use apollo_http_server_telemetry::HttpConnectionInfo;
//! use axum::extract::{ConnectInfo, Request};
//! use axum::middleware::Next;
//! use axum::response::Response;
//!
//! async fn connection_info(
//!     ConnectInfo(peer): ConnectInfo<SocketAddr>,
//!     mut req: Request,
//!     next: Next,
//! ) -> Response {
//!     req.extensions_mut().insert(HttpConnectionInfo {
//!         peer_address: Some(peer.ip()),
//!         peer_port: Some(peer.port()),
//!         client_address: Some(peer.ip()), // or parse X-Forwarded-For
//!         client_port: Some(peer.port()),
//!     });
//!     next.run(req).await
//! }
//! ```
//!
//! [OpenTelemetry HTTP semantic conventions]: https://opentelemetry.io/docs/specs/semconv/http/

pub(crate) mod config;
mod layer;
pub(crate) mod metrics;
pub(crate) mod spans;

pub use config::HttpServerTelemetryConfig;
pub use layer::{HttpServerTelemetryLayer, HttpServerTelemetryService, ServerResponseBody};
pub use spans::{HttpConnectionInfo, HttpRoute};

use tower::ServiceBuilder;
use tower::layer::util::Stack;

mod private {
    pub trait Sealed {}
    impl<L> Sealed for tower::ServiceBuilder<L> {}
}

/// Extension trait for [`ServiceBuilder`] to add HTTP server telemetry.
///
/// This trait is sealed and cannot be implemented outside this crate.
pub trait ServiceBuilderExt<L>: private::Sealed {
    /// Adds HTTP server telemetry following OpenTelemetry semantic conventions.
    ///
    /// Records a `Server` span and four metrics per request. See the [crate documentation]
    /// for a full description of what is recorded.
    ///
    /// Use [`HttpRoute`] request extensions to populate `http.route` on spans and metrics.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use apollo_http_server_telemetry::{HttpServerTelemetryConfig, ServiceBuilderExt};
    /// use apollo_http_shared::body::CountingBody;
    /// use bytes::Bytes;
    /// use http_body_util::Empty;
    /// use tower::ServiceBuilder;
    ///
    /// # fn wrap<S>(inner: S) -> impl tower::Service<http::Request<Empty<Bytes>>>
    /// # where S: tower::Service<http::Request<CountingBody<Empty<Bytes>>>, Response = http::Response<Empty<Bytes>>, Error = std::convert::Infallible> {
    /// ServiceBuilder::new()
    ///     .http_server_telemetry(HttpServerTelemetryConfig::default())
    ///     .service(inner)
    /// # }
    /// ```
    ///
    /// [crate documentation]: crate
    fn http_server_telemetry(
        self,
        config: HttpServerTelemetryConfig,
    ) -> ServiceBuilder<Stack<HttpServerTelemetryLayer, L>>;
}

impl<L> ServiceBuilderExt<L> for ServiceBuilder<L> {
    fn http_server_telemetry(
        self,
        config: HttpServerTelemetryConfig,
    ) -> ServiceBuilder<Stack<HttpServerTelemetryLayer, L>> {
        self.layer(HttpServerTelemetryLayer::new(config))
    }
}
