use opentelemetry::{Array, KeyValue, StringValue, Value};

/// Collects all values of a named header into an OTel array attribute.
///
/// Returns `None` if the header is absent or all values are non-UTF-8.
///
/// The attribute key is `{prefix}.{name}`, e.g. `"http.request.header.content-type"`.
pub fn header_attr(prefix: &str, headers: &http::HeaderMap, name: &str) -> Option<KeyValue> {
    let values: Vec<StringValue> = headers
        .get_all(name)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(|s| StringValue::from(s.to_owned()))
        .collect();
    (!values.is_empty()).then(|| {
        KeyValue::new(
            format!("{prefix}.{name}"),
            Value::Array(Array::String(values)),
        )
    })
}

#[cfg(test)]
mod tests {
    use http::HeaderMap;
    use opentelemetry::{Array, Value};

    use super::header_attr;

    #[test]
    fn absent_header_returns_none() {
        let headers = HeaderMap::new();
        assert!(header_attr("http.request.header", &headers, "content-type").is_none());
    }

    #[test]
    fn single_value_returns_array_attribute() {
        let mut headers = HeaderMap::new();
        headers.insert("content-type", "application/json".parse().unwrap());
        let kv = header_attr("http.request.header", &headers, "content-type").unwrap();
        assert_eq!(kv.key.as_str(), "http.request.header.content-type");
        assert_eq!(
            kv.value,
            Value::Array(Array::String(vec!["application/json".into()]))
        );
    }

    #[test]
    fn multiple_values_collected_into_array() {
        let mut headers = HeaderMap::new();
        headers.append("accept", "text/html".parse().unwrap());
        headers.append("accept", "application/json".parse().unwrap());
        let kv = header_attr("http.request.header", &headers, "accept").unwrap();
        assert_eq!(
            kv.value,
            Value::Array(Array::String(vec![
                "text/html".into(),
                "application/json".into()
            ]))
        );
    }

    #[test]
    fn non_utf8_values_filtered_out() {
        let mut headers = HeaderMap::new();
        // Valid UTF-8 value
        headers.append("x-custom", "valid".parse().unwrap());
        // Invalid UTF-8 value (raw bytes)
        headers.append(
            "x-custom",
            http::header::HeaderValue::from_bytes(&[0x80, 0x81]).unwrap(),
        );
        let kv = header_attr("http.request.header", &headers, "x-custom").unwrap();
        assert_eq!(kv.value, Value::Array(Array::String(vec!["valid".into()])));
    }

    #[test]
    fn all_non_utf8_values_returns_none() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-custom",
            http::header::HeaderValue::from_bytes(&[0x80]).unwrap(),
        );
        assert!(header_attr("http.request.header", &headers, "x-custom").is_none());
    }
}
