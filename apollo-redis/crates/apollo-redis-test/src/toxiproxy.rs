//! A client for the Toxiproxy management API.

use std::time::Duration;

use apollo_errors::Error;
use apollo_errors::miette;
use apollo_http_client::HttpBody;
use apollo_http_client::HttpClient;
use apollo_http_client::HttpClientError;
use bytes::Bytes;
use http::Method;
use http::Request;
use http::StatusCode;
use http_body_util::BodyExt as _;
use http_body_util::Full;
use serde::Deserialize;
use serde::Serialize;
use serde::Serializer;
use tower::ServiceExt as _;

/// Errors produced by the Toxiproxy HTTP client.
#[non_exhaustive]
#[derive(Debug, Error, miette::Diagnostic)]
pub enum ToxiproxyError {
    /// A request URL could not be constructed from the configured base URL.
    #[error("invalid toxiproxy URL")]
    #[diagnostic(code(apollo_redis_test::toxiproxy::url))]
    Url {
        /// The URL-parse error.
        #[from]
        source: url::ParseError,
    },

    /// A JSON request body could not be serialized.
    #[error("failed to serialize toxiproxy request body")]
    #[diagnostic(code(apollo_redis_test::toxiproxy::serialize_request))]
    SerializeRequest {
        /// The serde-json error.
        #[from]
        source: serde_json::Error,
    },

    /// The HTTP request could not be constructed.
    #[error("failed to build toxiproxy request")]
    #[diagnostic(code(apollo_redis_test::toxiproxy::build_request))]
    BuildRequest {
        /// The `http` builder error.
        #[from]
        source: http::Error,
    },

    /// The HTTP transport reported an error.
    #[error("toxiproxy transport failure")]
    #[diagnostic(code(apollo_redis_test::toxiproxy::transport))]
    Transport {
        /// The underlying HTTP client error.
        #[from]
        source: HttpClientError,
    },

    /// Toxiproxy returned a non-success HTTP status.
    #[error("toxiproxy returned HTTP {status}: {message}")]
    #[diagnostic(code(apollo_redis_test::toxiproxy::unexpected_status))]
    UnexpectedStatus {
        /// The HTTP status returned by Toxiproxy.
        status: StatusCode,
        /// Error message returned by Toxiproxy.
        message: String,
    },
}

type Result<T> = std::result::Result<T, ToxiproxyError>;

/// A network fault that Toxiproxy applies to traffic flowing through a proxy.
///
/// See the [Toxiproxy toxic reference] for more details.
///
/// [Toxiproxy toxic reference]: https://github.com/Shopify/toxiproxy#toxics
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "attributes", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Toxic {
    /// Add an artificial latency to every byte traversing the proxy.
    Latency {
        /// Base delay added to every byte.
        #[serde(serialize_with = "duration_as_ms")]
        latency: Duration,
        /// Random jitter added on top of `latency`, or 0 for no jitter.
        #[serde(serialize_with = "duration_as_ms")]
        jitter: Duration,
    },

    /// Limit the bytes flowing through the proxy per second.
    Bandwidth {
        /// Maximum throughput in KiB/s. 0 holds all traffic at the proxy.
        #[serde(rename = "rate")]
        rate_kib_per_sec: u64,
    },

    /// Delay the TCP close handshake.
    SlowClose {
        /// How long to delay close.
        #[serde(serialize_with = "duration_as_ms")]
        delay: Duration,
    },

    /// Simulate a network timeout by holding all bytes at the proxy, and then closing the
    /// connection.
    Timeout {
        /// How long to hold bytes before closing the connection.
        #[serde(serialize_with = "duration_as_ms")]
        timeout: Duration,
    },

    /// Send a TCP `RST` after a timeout.
    ResetPeer {
        /// How long to wait before sending the reset.
        #[serde(serialize_with = "duration_as_ms")]
        timeout: Duration,
    },

    /// Break TCP segments into smaller chunks.
    Slicer {
        /// Average chunk size in bytes.
        average_size: u32,
        /// Random variation in chunk size in bytes.
        size_variation: u32,
        /// Delay inserted between chunks.
        #[serde(serialize_with = "duration_as_us")]
        delay: Duration,
    },

    /// Close the connection after a certain number of bytes have passed through.
    LimitData {
        /// Byte budget for the connection.
        bytes: u64,
    },
}

/// Direction a [`Toxic`] applies to.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ToxicDirection {
    /// Client → server (everything written by the client).
    Upstream,
    /// Server → client (everything read by the client).
    Downstream,
}

/// HTTP client wrapping the Toxiproxy management API.
pub(crate) struct ToxiproxyClient {
    http: HttpClient,
    base_url: url::Url,
}

impl ToxiproxyClient {
    pub(crate) fn new(http: HttpClient, base_url: url::Url) -> Self {
        Self { http, base_url }
    }

    /// Creates a proxy. `listen` is the address Toxiproxy binds; `upstream` is the
    /// real service it forwards to. Both are `host:port` strings.
    pub(crate) async fn create_proxy(
        &self,
        name: &str,
        listen: &str,
        upstream: &str,
    ) -> Result<()> {
        let body = ProxyCreate {
            name,
            listen,
            upstream,
            enabled: true,
        };
        self.send_json(Method::POST, "/proxies", &body).await
    }

    /// Sets the proxy's `enabled` flag. `false` closes existing connections
    /// and rejects new ones; `true` resumes serving traffic.
    pub(crate) async fn set_proxy_enabled(&self, name: &str, enabled: bool) -> Result<()> {
        let body = ProxyEnabled { enabled };
        self.send_json(Method::PATCH, &format!("/proxies/{name}"), &body)
            .await
    }

    /// Installs a named toxic on a proxy. The toxic name is used to remove it later.
    pub(crate) async fn add_toxic(
        &self,
        proxy_name: &str,
        toxic_name: &str,
        direction: ToxicDirection,
        toxic: &Toxic,
    ) -> Result<()> {
        let body = ToxicPayload {
            name: toxic_name,
            stream: direction,
            toxicity: 1.0,
            toxic,
        };
        self.send_json(
            Method::POST,
            &format!("/proxies/{proxy_name}/toxics"),
            &body,
        )
        .await
    }

    /// Removes a named toxic from a proxy.
    pub(crate) async fn remove_toxic(&self, proxy_name: &str, toxic_name: &str) -> Result<()> {
        let url = self
            .base_url
            .join(&format!("/proxies/{proxy_name}/toxics/{toxic_name}"))?;
        let req = Request::delete(url.as_str()).body(empty_body())?;
        self.send(req).await
    }

    async fn send_json<B: Serialize>(&self, method: Method, path: &str, body: &B) -> Result<()> {
        let url = self.base_url.join(path)?;
        let json = serde_json::to_vec(body)?;
        let req = Request::builder()
            .method(method)
            .uri(url.as_str())
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(full_body(json))?;
        self.send(req).await
    }

    async fn send(&self, req: Request<HttpBody>) -> Result<()> {
        let resp = self.http.clone().oneshot(req).await?;

        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }

        let message = match resp.into_body().collect().await {
            Ok(collected) => parse_error_message(&collected.to_bytes()),
            Err(err) => format!("could not read response body: {err}"),
        };

        Err(ToxiproxyError::UnexpectedStatus { status, message })
    }
}

#[derive(Deserialize)]
struct ToxiproxyErrorBody {
    error: Option<String>,
}

fn parse_error_message(body: &[u8]) -> String {
    match serde_json::from_slice::<ToxiproxyErrorBody>(body) {
        Ok(parsed) => {
            if let Some(msg) = parsed.error
                && !msg.is_empty()
            {
                msg
            } else {
                "missing error value in response body".to_string()
            }
        }
        Err(err) => format!("could not parse response body: {err}"),
    }
}

fn full_body(bytes: Vec<u8>) -> HttpBody {
    Full::new(Bytes::from(bytes))
        .map_err(|never: std::convert::Infallible| match never {})
        .boxed()
}

fn empty_body() -> HttpBody {
    Full::new(Bytes::new())
        .map_err(|never: std::convert::Infallible| match never {})
        .boxed()
}

fn duration_as_ms<S: Serializer>(d: &Duration, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_u64(u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn duration_as_us<S: Serializer>(d: &Duration, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_u64(u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

#[derive(Serialize)]
struct ProxyCreate<'a> {
    name: &'a str,
    listen: &'a str,
    upstream: &'a str,
    enabled: bool,
}

#[derive(Serialize)]
struct ProxyEnabled {
    enabled: bool,
}

#[derive(Serialize)]
struct ToxicPayload<'a> {
    name: &'a str,
    stream: ToxicDirection,
    toxicity: f32,
    #[serde(flatten)]
    toxic: &'a Toxic,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(toxic_name: &str, direction: ToxicDirection, toxic: &Toxic) -> serde_json::Value {
        let payload = ToxicPayload {
            name: toxic_name,
            stream: direction,
            toxicity: 1.0,
            toxic,
        };
        serde_json::to_value(&payload).unwrap()
    }

    #[test]
    fn timeout_serializes_to_zero_timeout() {
        assert_eq!(
            json(
                "blackhole",
                ToxicDirection::Downstream,
                &Toxic::Timeout {
                    timeout: Duration::ZERO,
                },
            ),
            serde_json::json!({
                "name": "blackhole",
                "type": "timeout",
                "stream": "downstream",
                "toxicity": 1.0,
                "attributes": { "timeout": 0 },
            })
        );
    }

    #[test]
    fn latency_serializes_ms() {
        assert_eq!(
            json(
                "slow",
                ToxicDirection::Upstream,
                &Toxic::Latency {
                    latency: Duration::from_millis(250),
                    jitter: Duration::from_millis(30),
                },
            ),
            serde_json::json!({
                "name": "slow",
                "type": "latency",
                "stream": "upstream",
                "toxicity": 1.0,
                "attributes": { "latency": 250, "jitter": 30 },
            })
        );
    }

    #[test]
    fn slicer_serializes_delay_as_microseconds() {
        assert_eq!(
            json(
                "chunk",
                ToxicDirection::Downstream,
                &Toxic::Slicer {
                    average_size: 64,
                    size_variation: 8,
                    delay: Duration::from_micros(500),
                },
            ),
            serde_json::json!({
                "name": "chunk",
                "type": "slicer",
                "stream": "downstream",
                "toxicity": 1.0,
                "attributes": {
                    "average_size": 64,
                    "size_variation": 8,
                    "delay": 500,
                },
            })
        );
    }

    #[test]
    fn bandwidth_serializes_rate() {
        assert_eq!(
            json(
                "throttle",
                ToxicDirection::Upstream,
                &Toxic::Bandwidth {
                    rate_kib_per_sec: 0,
                },
            ),
            serde_json::json!({
                "name": "throttle",
                "type": "bandwidth",
                "stream": "upstream",
                "toxicity": 1.0,
                "attributes": { "rate": 0 },
            })
        );
    }
}
