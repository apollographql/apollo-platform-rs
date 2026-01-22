//! Tests for HTTP headers (http_header)

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{
    ErrorWithHeaders, InnerErrorWithHeaders, RateLimitStructError, TransparentWithHeaders,
};

#[test]
fn test_enum_multiple_headers() {
    let error = ErrorWithHeaders::RateLimitExceeded {
        retry_after: 60,
        remaining: 0,
    };

    let headers = error.http_headers();
    assert_eq!(headers.len(), 2);
    assert!(headers.contains(&("Retry-After", "60".to_string())));
    assert!(headers.contains(&("X-RateLimit-Remaining", "0".to_string())));
}

#[test]
fn test_enum_option_header_some() {
    let error = ErrorWithHeaders::QuotaWarning {
        remaining: Some(5),
    };

    let headers = error.http_headers();
    assert_eq!(headers.len(), 1);
    assert!(headers.contains(&("X-RateLimit-Remaining", "5".to_string())));
}

#[test]
fn test_enum_option_header_none() {
    let error = ErrorWithHeaders::QuotaWarning { remaining: None };

    let headers = error.http_headers();
    assert!(headers.is_empty());
}

#[test]
fn test_enum_no_headers() {
    let error = ErrorWithHeaders::NoHeaders;

    let headers = error.http_headers();
    assert!(headers.is_empty());
}

#[test]
fn test_struct_with_headers() {
    let error = RateLimitStructError {
        retry_after: 120,
        limit: 1000,
    };

    let headers = error.http_headers();
    assert_eq!(headers.len(), 1);
    assert!(headers.contains(&("Retry-After", "120".to_string())));
}

#[test]
fn test_transparent_inherits_headers() {
    let error = TransparentWithHeaders::Inner(InnerErrorWithHeaders::RateLimit { retry_after: 30 });

    let headers = error.http_headers();
    assert_eq!(headers.len(), 1);
    assert!(headers.contains(&("Retry-After", "30".to_string())));
}

#[test]
fn test_transparent_direct_no_headers() {
    let error = TransparentWithHeaders::Direct;

    let headers = error.http_headers();
    assert!(headers.is_empty());
}
