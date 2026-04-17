/// Normalizes an HTTP method to one of the well-known values or `"_OTHER"`.
///
/// Per OTel HTTP semantic conventions, `http.request.method` must be one of the
/// enumerated standard methods or `"_OTHER"` for non-standard ones.
pub fn normalize_method(method: &http::Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "CONNECT" => "CONNECT",
        "OPTIONS" => "OPTIONS",
        "TRACE" => "TRACE",
        "PATCH" => "PATCH",
        _ => "_OTHER",
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_method;

    #[test]
    fn standard_methods_pass_through() {
        for m in [
            "GET", "HEAD", "POST", "PUT", "DELETE", "CONNECT", "OPTIONS", "TRACE", "PATCH",
        ] {
            let method = m.parse().unwrap();
            assert_eq!(normalize_method(&method), m);
        }
    }

    #[test]
    fn non_standard_method_returns_other() {
        let method = "CUSTOM".parse().unwrap();
        assert_eq!(normalize_method(&method), "_OTHER");
    }
}
