//! Ready-made classifiers for [`HealthReporterLayer`](crate::HealthReporterLayer).
//!
//! # Example
//!
//! ```rust
//! use apollo_healthcheck::{ReadinessSignal, HealthReporterLayer, classifiers};
//!
//! let (signal, _indicator) = ReadinessSignal::pair("upstream");
//!
//! // Mark unhealthy on any 5xx response
//! let _layer = HealthReporterLayer::new(signal.clone(), classifiers::http_server_errors());
//!
//! // Mark unhealthy on any non-2xx response
//! let _layer = HealthReporterLayer::new(signal.clone(), classifiers::http_errors());
//!
//! // Mark unhealthy only on tower Err results; all responses are healthy
//! let _layer = HealthReporterLayer::new(signal, classifiers::errors_only());
//! ```

use std::convert::Infallible;

use http::Response;

use crate::reporter::{HealthClassification, HealthClassifier};

/// Classifier that marks unhealthy on 5xx responses.
///
/// Returned by [`http_server_errors`].
#[derive(Clone, Copy)]
pub struct HttpServerErrors;

impl<B> HealthClassifier<Response<B>> for HttpServerErrors {
    type Reason = String;

    fn classify(&self, response: &Response<B>) -> HealthClassification<String> {
        let status = response.status();
        if status.is_server_error() {
            HealthClassification::Unhealthy(format_reason(status))
        } else {
            HealthClassification::Healthy
        }
    }
}

/// Classifier that marks unhealthy on non-2xx responses.
///
/// Returned by [`http_errors`].
#[derive(Clone, Copy)]
pub struct HttpErrors;

impl<B> HealthClassifier<Response<B>> for HttpErrors {
    type Reason = String;

    fn classify(&self, response: &Response<B>) -> HealthClassification<String> {
        let status = response.status();
        if !status.is_success() {
            HealthClassification::Unhealthy(format_reason(status))
        } else {
            HealthClassification::Healthy
        }
    }
}

/// Classifier that always returns [`Healthy`](HealthClassification::Healthy),
/// deferring all unhealthy transitions to the layer's built-in tower `Err` handling.
///
/// Returned by [`errors_only`].
#[derive(Clone, Copy)]
pub struct ErrorsOnly;

impl<Res> HealthClassifier<Res> for ErrorsOnly {
    type Reason = Infallible;

    fn classify(&self, _response: &Res) -> HealthClassification<Infallible> {
        HealthClassification::Healthy
    }
}

/// Returns a classifier that produces [`Unhealthy`](HealthClassification::Unhealthy)
/// for any 5xx response, with the reason formatted as `"HTTP {status} {reason_phrase}"`.
/// All other responses produce [`Healthy`](HealthClassification::Healthy).
pub fn http_server_errors() -> HttpServerErrors {
    HttpServerErrors
}

/// Returns a classifier that produces [`Unhealthy`](HealthClassification::Unhealthy)
/// for any non-2xx response, with the reason formatted as `"HTTP {status} {reason_phrase}"`.
/// All 2xx responses produce [`Healthy`](HealthClassification::Healthy).
pub fn http_errors() -> HttpErrors {
    HttpErrors
}

/// Returns a classifier that produces [`Healthy`](HealthClassification::Healthy)
/// for every response, regardless of status code. Unhealthy transitions occur only
/// when the inner service returns a tower `Err`.
pub fn errors_only() -> ErrorsOnly {
    ErrorsOnly
}

fn format_reason(status: http::StatusCode) -> String {
    format!(
        "HTTP {} {}",
        status.as_u16(),
        status.canonical_reason().unwrap_or("Unknown")
    )
}

#[cfg(test)]
mod tests {
    use http::{Response, StatusCode};

    use super::*;
    use crate::reporter::HealthClassification;

    fn classify_status<C, B>(classifier: &C, status: u16) -> HealthClassification<C::Reason>
    where
        C: HealthClassifier<Response<B>>,
        B: Default,
    {
        let response = Response::builder()
            .status(status)
            .body(B::default())
            .unwrap();
        classifier.classify(&response)
    }

    // --- http_server_errors ---

    #[test]
    fn http_server_errors_marks_5xx_unhealthy() {
        let c = http_server_errors();
        let HealthClassification::Unhealthy(reason) = classify_status::<_, ()>(&c, 503) else {
            panic!("expected Unhealthy for 503");
        };
        assert_eq!(reason, "HTTP 503 Service Unavailable");
    }

    #[test]
    fn http_server_errors_500_includes_reason_phrase() {
        let c = http_server_errors();
        let HealthClassification::Unhealthy(reason) = classify_status::<_, ()>(&c, 500) else {
            panic!("expected Unhealthy for 500");
        };
        assert_eq!(reason, "HTTP 500 Internal Server Error");
    }

    #[test]
    fn http_server_errors_2xx_is_healthy() {
        let c = http_server_errors();
        assert!(matches!(
            classify_status::<_, ()>(&c, 200),
            HealthClassification::Healthy
        ));
    }

    #[test]
    fn http_server_errors_4xx_is_healthy() {
        let c = http_server_errors();
        assert!(matches!(
            classify_status::<_, ()>(&c, 404),
            HealthClassification::Healthy
        ));
    }

    #[test]
    fn http_server_errors_3xx_is_healthy() {
        let c = http_server_errors();
        assert!(matches!(
            classify_status::<_, ()>(&c, 301),
            HealthClassification::Healthy
        ));
    }

    // --- http_errors ---

    #[test]
    fn http_errors_marks_5xx_unhealthy() {
        let c = http_errors();
        let HealthClassification::Unhealthy(reason) = classify_status::<_, ()>(&c, 503) else {
            panic!("expected Unhealthy for 503");
        };
        assert_eq!(reason, "HTTP 503 Service Unavailable");
    }

    #[test]
    fn http_errors_marks_4xx_unhealthy() {
        let c = http_errors();
        let HealthClassification::Unhealthy(reason) = classify_status::<_, ()>(&c, 404) else {
            panic!("expected Unhealthy for 404");
        };
        assert_eq!(reason, "HTTP 404 Not Found");
    }

    #[test]
    fn http_errors_marks_3xx_unhealthy() {
        let c = http_errors();
        let HealthClassification::Unhealthy(reason) = classify_status::<_, ()>(&c, 301) else {
            panic!("expected Unhealthy for 301");
        };
        assert_eq!(reason, "HTTP 301 Moved Permanently");
    }

    #[test]
    fn http_errors_2xx_is_healthy() {
        let c = http_errors();
        assert!(matches!(
            classify_status::<_, ()>(&c, 200),
            HealthClassification::Healthy
        ));
        assert!(matches!(
            classify_status::<_, ()>(&c, 201),
            HealthClassification::Healthy
        ));
        assert!(matches!(
            classify_status::<_, ()>(&c, 204),
            HealthClassification::Healthy
        ));
    }

    // --- errors_only ---

    #[test]
    fn errors_only_all_status_codes_are_healthy() {
        let c = errors_only();
        for status in [200u16, 201, 204, 301, 400, 404, 500, 503] {
            assert!(
                matches!(
                    classify_status::<_, ()>(&c, status),
                    HealthClassification::Healthy
                ),
                "expected Healthy for {status}"
            );
        }
    }

    // --- usable directly in HealthReporterLayer::new ---

    #[test]
    fn classifiers_usable_in_health_reporter_layer() {
        use crate::{HealthReporterLayer, ReadinessSignal};

        let (signal, _indicator) = ReadinessSignal::pair("test");
        let _ = HealthReporterLayer::new(signal.clone(), http_server_errors());
        let _ = HealthReporterLayer::new(signal.clone(), http_errors());
        let _ = HealthReporterLayer::new(signal, errors_only());
    }

    // --- Clone ---

    #[test]
    fn classifiers_are_clone() {
        let _ = http_server_errors().clone();
        let _ = http_errors().clone();
        let _ = errors_only().clone();
    }

    // --- reason formatting ---

    #[test]
    fn format_reason_uses_canonical_phrase() {
        assert_eq!(
            format_reason(StatusCode::SERVICE_UNAVAILABLE),
            "HTTP 503 Service Unavailable"
        );
        assert_eq!(format_reason(StatusCode::NOT_FOUND), "HTTP 404 Not Found");
        assert_eq!(
            format_reason(StatusCode::INTERNAL_SERVER_ERROR),
            "HTTP 500 Internal Server Error"
        );
    }
}
