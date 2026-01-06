//! Tests for configuration value types.

use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;

// Duration tests

#[configuration]
struct DurationConfig {
    #[config(required)]
    timeout: Duration,
}

#[test]
fn duration_parses() {
    let config: DurationConfig = parse_yaml("timeout: 30s", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(30));

    let config: DurationConfig = parse_yaml("timeout: 5m", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(300));

    let config: DurationConfig = parse_yaml("timeout: 1h30m", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_secs(5400));

    let config: DurationConfig = parse_yaml("timeout: 100ms", &Default::default()).unwrap();
    assert_eq!(config.timeout, Duration::from_millis(100));
}

#[test]
fn duration_rejects_invalid() {
    parse_yaml::<DurationConfig>("timeout: not-a-duration", &Default::default())
        .expect_err("should reject invalid duration");
}

// IP address tests

#[configuration]
struct IpConfig {
    #[config(required)]
    address: IpAddr,
    #[config(required)]
    v4_address: Ipv4Addr,
    #[config(required)]
    v6_address: Ipv6Addr,
}

#[test]
fn ip_addresses_parse() {
    let config: IpConfig = parse_yaml(
        r#"
        address: 192.168.1.1
        v4_address: 10.0.0.1
        v6_address: "::1"
        "#,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(config.address, IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)));
    assert_eq!(config.v4_address, Ipv4Addr::new(10, 0, 0, 1));
    assert_eq!(config.v6_address, Ipv6Addr::LOCALHOST);
}

// URL tests

use apollo_configuration::types::url::Url;

#[configuration]
struct UrlConfig {
    #[config(required)]
    endpoint: Url,
}

#[test]
fn url_parses() {
    let config: UrlConfig =
        parse_yaml("endpoint: https://example.com/api", &Default::default()).unwrap();
    assert_eq!(config.endpoint.host_str(), Some("example.com"));
    assert_eq!(config.endpoint.path(), "/api");
}

// HTTP type tests

use apollo_configuration::types::http::{HeaderName, HeaderValue, Method, Uri};

#[configuration]
struct HttpConfig {
    #[config(required)]
    method: Method,
    #[config(required)]
    uri: Uri,
    #[config(required)]
    header_name: HeaderName,
    #[config(required)]
    header_value: HeaderValue,
}

#[test]
fn http_types_parse() {
    let config: HttpConfig = parse_yaml(
        r#"
        method: POST
        uri: /api/v1/data
        header_name: content-type
        header_value: application/json
        "#,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(config.method, Method::POST);
    assert_eq!(config.uri.path(), "/api/v1/data");
    assert_eq!(config.header_name.as_str(), "content-type");
    assert_eq!(config.header_value.to_str().unwrap(), "application/json");
}

// Regex tests

use apollo_configuration::types::regex::Regex;

#[configuration]
struct RegexConfig {
    #[config(required)]
    pattern: Regex,
}

#[test]
fn regex_parses() {
    let config: RegexConfig = parse_yaml(r#"pattern: "^[a-z]+$""#, &Default::default()).unwrap();
    assert!(config.pattern.is_match("hello"));
    assert!(!config.pattern.is_match("Hello123"));
}

#[test]
fn regex_rejects_invalid() {
    parse_yaml::<RegexConfig>(r#"pattern: "[invalid""#, &Default::default())
        .expect_err("should reject invalid regex");
}

// Box<T> tests

#[configuration]
struct BoxedConfig {
    #[config(required)]
    inner: Box<DurationConfig>,
}

#[test]
fn boxed_config_parses() {
    let config: BoxedConfig = parse_yaml(
        r#"
        inner:
          timeout: 10s
        "#,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(config.inner.timeout, Duration::from_secs(10));
}

// Arc<T> tests

#[configuration]
struct ArcConfig {
    #[config(required)]
    shared: Arc<DurationConfig>,
}

#[test]
fn arc_config_parses() {
    let config: ArcConfig = parse_yaml(
        r#"
        shared:
          timeout: 20s
        "#,
        &Default::default(),
    )
    .unwrap();

    assert_eq!(config.shared.timeout, Duration::from_secs(20));
}
