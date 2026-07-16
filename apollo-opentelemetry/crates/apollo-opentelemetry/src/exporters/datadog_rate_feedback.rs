//! HTTP client wrapper that extracts per-service sampling rates from Datadog agent
//! flush responses and writes them into a shared [`RateTable`].

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use http::{Request, Response};
use opentelemetry_http::{Bytes, HttpError};

use crate::providers::rate_table::RateTable;

/// Maximum bytes of a response body shown in the warning log when parsing fails.
const MAX_LOG_PREVIEW: usize = 256;

/// HTTP client that enables adaptive rate feedback on the native Datadog exporter.
///
/// Pass to [`DatadogPipelineBuilder::with_http_client`] when building the exporter.
///
/// [`DatadogPipelineBuilder::with_http_client`]:
///     opentelemetry_datadog::DatadogPipelineBuilder::with_http_client
#[derive(Debug)]
pub(crate) struct RateFeedbackClient {
    inner: reqwest::blocking::Client,
    rate_table: Arc<RateTable>,
}

impl RateFeedbackClient {
    pub(crate) fn new(rate_table: Arc<RateTable>) -> Self {
        Self {
            inner: reqwest::blocking::Client::new(),
            rate_table,
        }
    }
}

// Parses the rate_by_service map from a Datadog agent response body and writes it into table.
// Returns an error description on parse failure.
fn parse_and_update(body: &Bytes, table: &RateTable) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct AgentResponse {
        rate_by_service: HashMap<String, f64>,
    }

    let parsed: AgentResponse = serde_json::from_slice(body).map_err(|e| e.to_string())?;
    table.update(parsed.rate_by_service);
    Ok(())
}

impl opentelemetry_http::HttpClient for RateFeedbackClient {
    // Implement the trait method introduced by the async_trait macro expansion.
    // The expanded signature uses a lifetime-bounded boxed future; we match it
    // manually to avoid pulling in the async-trait proc-macro crate.
    fn send_bytes<'life0, 'async_trait>(
        &'life0 self,
        request: Request<Bytes>,
    ) -> Pin<Box<dyn Future<Output = Result<Response<Bytes>, HttpError>> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        let inner = self.inner.clone();
        let rate_table = self.rate_table.clone();
        Box::pin(async move {
            // Convert the request into a reqwest blocking request and execute it.
            let request: reqwest::blocking::Request = request.try_into()?;
            let mut response = inner.execute(request)?.error_for_status()?;
            let status = response.status();
            let headers = std::mem::take(response.headers_mut());
            let body: Bytes = response.bytes()?;

            // Try to parse the rate_by_service map from the response body.
            if let Err(reason) = parse_and_update(&body, &rate_table) {
                let preview = std::str::from_utf8(&body)
                    .unwrap_or("<non-UTF8 body>")
                    .chars()
                    .take(MAX_LOG_PREVIEW)
                    .collect::<String>();
                log::warn!(
                    "could not parse rate_by_service from Datadog agent response \
                     (existing rates retained): {reason}; body: {preview}"
                );
            }

            let mut http_response = Response::builder()
                .status(status)
                .body(body)
                .map_err(|e| Box::new(e) as HttpError)?;
            *http_response.headers_mut() = headers;
            Ok(http_response)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use opentelemetry_http::Bytes;

    use super::*;

    fn make_table() -> Arc<RateTable> {
        Arc::new(RateTable::new())
    }

    #[test]
    fn parses_rate_by_service_and_updates_table() {
        let table = make_table();
        let body = Bytes::from_static(
            br#"{"rate_by_service":{"service:myapp,env:":0.5,"service:,env:":1.0}}"#,
        );
        parse_and_update(&body, &table).unwrap();
        assert_eq!(table.rate_for_service("myapp"), Some(0.5));
        assert_eq!(table.rate_for_service("unknown"), Some(1.0));
    }

    #[test]
    fn returns_error_on_invalid_json() {
        let table = make_table();
        let body = Bytes::from_static(b"not json");
        assert!(parse_and_update(&body, &table).is_err());
    }

    #[test]
    fn returns_error_on_missing_field() {
        let table = make_table();
        let body = Bytes::from_static(br#"{"other_field":{}}"#);
        assert!(parse_and_update(&body, &table).is_err());
    }

    #[test]
    fn updates_table_with_empty_map() {
        let table = make_table();
        // First populate with a rate.
        let body1 = Bytes::from_static(br#"{"rate_by_service":{"service:myapp,env:":0.5}}"#);
        parse_and_update(&body1, &table).unwrap();
        assert_eq!(table.rate_for_service("myapp"), Some(0.5));

        // Then update with an empty map — rates should be cleared.
        let body2 = Bytes::from_static(br#"{"rate_by_service":{}}"#);
        parse_and_update(&body2, &table).unwrap();
        // Table was updated (TTL reset) but is now empty.
        assert!(table.rate_for_service("myapp").is_none());
    }

    #[test]
    fn retains_old_rates_when_parse_fails() {
        let table = make_table();
        let initial = Bytes::from_static(br#"{"rate_by_service":{"service:myapp,env:":0.9}}"#);
        parse_and_update(&initial, &table).unwrap();

        // Simulate a bad response — rates should be unchanged.
        let bad = Bytes::from_static(b"corrupted");
        assert!(parse_and_update(&bad, &table).is_err());
        assert_eq!(table.rate_for_service("myapp"), Some(0.9));
    }
}
