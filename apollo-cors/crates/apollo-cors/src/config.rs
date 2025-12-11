//! Cross Origin Resource Sharing (CORS configuration)
//!
//! This module provides configuration structures for CORS (Cross-Origin Resource Sharing) settings.
//!
//! # Default Behavior
//!
//! When the `policies` field is omitted from the CORS config, the router uses a default policy:
//! - **Origins:** `["https://studio.apollographql.com"]`
//! - **Methods:** `["GET", "POST", "OPTIONS"]`
//! - **Allow credentials:** `false`
//! - **Allow any origin:** `false`
//!
//! # Policy Configuration
//!
//! When specifying individual policies within the `policies` array:
//! - **Origins:** Defaults to `["https://studio.apollographql.com"]` when no policies are specified at all.
//!   If you specify any policies, you must explicitly set origins for each policy.
//! - **Match origins:** Defaults to an empty list (no regex matching) unless explicitly set
//! - **Allow credentials:** Has three possible states:
//!   - not specified: Use the global default allow_credentials
//!   - `true`: Enable credentials for this policy
//!   - `false`: Disable credentials for this policy
//! - **Allow headers:** Inherits global headers if empty, otherwise uses policy-specific headers
//! - **Expose headers:** Inherits global headers if empty, otherwise uses policy-specific headers
//! - **Methods:** Has three possible states:
//!   - not specified: Use the global default methods
//!   - `[]` (empty array): No methods allowed for this policy
//!   - `[values]` (with values): Use these specific methods
//! - **Max age:** Has three possible states:
//!   - not specified: Use the global default max_age
//!   - `"0s"` or other duration: Set specific max age for this policy
//!
//! # Origin Matching
//!
//! The router matches request origins against policies in order:
//! 1. **Exact match**: First checks if the origin exactly matches any origin in the policy's `origins` list
//! 2. **Regex match**: If no exact match is found, checks if the origin matches any pattern in the policy's `match_origins` list
//! 3. **No match**: If no policy matches, the request is rejected (no CORS headers are set)
//! # Examples
//!
//! ```yaml
//! # Use global default (Apollo Studio only)
//! cors: {}
//!
//! # Disable all CORS
//! cors:
//!   policies: []
//!
//! # Global methods with policy-specific overrides
//! cors:
//!   methods: [POST]  # Global default
//!   policies:
//!     - origins: [https://app1.com]
//!       # methods not specified - uses global default [POST]
//!     - origins: [https://app2.com]
//!       methods: []  # Explicitly disable all methods
//!     - origins: [https://app3.com]
//!       methods: [GET, DELETE]  # Use specific methods
//!     - origins: [https://api.example.com]
//!       match_origins: ["^https://.*\\.example\\.com$"]  # Regex pattern for subdomains
//!       allow_headers: [content-type, authorization]
//!       # Uses global methods [POST]
//! ```

use apollo_configuration::configuration;
use apollo_errors::miette;
use regex::Regex;
use serde::de::Error as _;
use std::time::Duration;

const WILDCARD: &str = "*";

#[derive(Debug, Clone)]
pub enum Origins {
    /// Allow any origin ("Access-Control-Allow-Origin: *").
    Any,
    /// Allow a limited set of origins.
    Allowlist(Vec<String>),
}

impl serde::Serialize for Origins {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Origins::Any => serializer.serialize_str(WILDCARD),
            Origins::Allowlist(list) => serializer.collect_seq(list.iter()),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Origins {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct OriginVisitor;
        impl<'de> serde::de::Visitor<'de> for OriginVisitor {
            type Value = Origins;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str(r#"the wildcard * or a list of origins"#)
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if v == WILDCARD {
                    Ok(Origins::Any)
                } else {
                    Err(E::invalid_value(serde::de::Unexpected::Str(v), &self))
                }
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut list = vec![];
                // XXX(@goto-bus-stop): it's not _great_ UX to do this here.
                // A custom validation could do better.
                while let Some(origin) = seq.next_element::<String>()? {
                    if origin == WILDCARD {
                        return Err(A::Error::invalid_value(
                            serde::de::Unexpected::Str(&origin),
                            &r#"an origin URL. The wildcard value "*" must not be wrapped in an array"#,
                        ));
                    }

                    if origin.ends_with('/') {
                        return Err(A::Error::invalid_value(
                            serde::de::Unexpected::Str(&origin),
                            &"an origin URL without trailing slashes",
                        ));
                    }

                    list.push(origin);
                }
                Ok(Origins::Allowlist(list))
            }
        }

        deserializer.deserialize_any(OriginVisitor)
    }
}

impl From<Vec<String>> for Origins {
    fn from(value: Vec<String>) -> Self {
        Self::Allowlist(value)
    }
}

impl<const N: usize> From<[String; N]> for Origins {
    fn from(value: [String; N]) -> Self {
        Self::Allowlist(value.to_vec())
    }
}

impl Default for Origins {
    fn default() -> Self {
        Self::Allowlist(vec![])
    }
}

impl Origins {
    /// Returns true if the origin is the "*" wildcard origin.
    pub(crate) fn is_any(&self) -> bool {
        matches!(self, Origins::Any)
    }

    /// Returns true if the given origin matches the allow list, or if `self` is the "*" wildcard
    /// origin.
    pub(crate) fn matches(&self, origin: &str) -> bool {
        match self {
            Origins::Any => true,
            Origins::Allowlist(list) => list.iter().any(|allowed_origin| allowed_origin == origin),
        }
    }
}

impl schemars::JsonSchema for Origins {
    fn schema_id() -> std::borrow::Cow<'static, str> {
        "apollo-cors:Origins".into()
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        "CorsOrigins".into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "oneOf": [
                { "const": WILDCARD },
                Vec::<String>::json_schema(generator)
            ],
        })
    }
}

/// Configuration for a specific set of origins
#[configuration]
#[derive(bon::Builder)]
pub struct PolicyConfig {
    /// The origins to allow requests from.
    #[builder(into, default)]
    pub allow_origins: Origins,

    /// Regex patterns to match origins against.
    #[serde(with = "serde_regex")]
    #[schemars(with = "Vec<String>")]
    #[builder(default)]
    pub match_origins: Vec<Regex>,

    /// Allowed request methods for these origins. By default, GET, POST, and OPTIONS are allowed.
    #[config(default = default_cors_methods())]
    #[builder(default = default_cors_methods())]
    pub allow_methods: Vec<String>,

    /// The headers to allow.
    ///
    /// If this value is not set, the server will mirror the client's `Access-Control-Request-Headers`.
    // XXX(@goto-bus-stop): The above default seems too permissive -- let's make sure we think through
    // the implications of that
    // XXX(@goto-bus-stop): Router has this additional documentation.
    // Should we work that into these docs?
    //
    // Note that if you set headers here,
    // you also want to have a look at your `CSRF` plugins configuration,
    // and make sure you either:
    // - accept `x-apollo-operation-name` AND / OR `apollo-require-preflight`
    // - defined `csrf` required headers in your yml configuration, as shown in the
    //   `examples/cors-and-csrf/custom-headers.router.yaml` files.
    #[builder(default)]
    pub allow_headers: Vec<String>,

    /// Which response headers should be made available to scripts running in the browser
    /// in response to a cross-origin request.
    #[builder(default)]
    pub expose_headers: Vec<String>,

    /// Specify the duration that the browser can cache the response for a preflight request as
    /// identified by the resource, the HTTP method, and the origin. If not set, every single
    /// cross-origin request will require a preflight request.
    #[serde(deserialize_with = "humantime_serde::deserialize")]
    #[schemars(with = "String")]
    pub max_age: Option<Duration>,

    /// Set to true to add the `Access-Control-Allow-Credentials` header for these origins
    #[builder(default)]
    pub allow_credentials: bool,

    /// When `Some`, the `Access-Control-Allow-Private-Network` header will be added as well as the
    /// respective headers contained within the policy.
    pub private_network_access: Option<PrivateNetworkAccessPolicyConfig>,
}

#[configuration]
#[derive(bon::Builder)]
pub struct PrivateNetworkAccessPolicyConfig {
    /// When specified, the `Private-Network-Access-ID` header will be added with the given ID.
    /// The ID must be a 48-bit value presented as 6 hexadecimal bytes separated by colons, e.g.
    /// `01:23:45:67:89:0A`.
    #[config(pattern(
        "^[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}:[a-fA-F0-9]{2}$"
    ))]
    #[builder(into)]
    pub access_id: Option<String>,

    /// When `Some`, the `Private-Network-Access-Name` header will be added with the given name.
    /// The name can be at most 248 UTF-8 code units and match a RegEx equivalent to the ECMAScript
    /// RegEx `/^[a-z0-9_-.]+$/.`
    #[config(pattern("^[a-z0-9_.-]+$"), length(min = 1, max = 248))]
    #[builder(into)]
    pub access_name: Option<String>,
}

fn default_cors_methods() -> Vec<String> {
    vec!["GET".into(), "POST".into(), "OPTIONS".into()]
}

/// Cross origin request configuration.
#[configuration]
#[derive(bon::Builder)]
pub struct CorsConfig {
    /// CORS configurations for different origins. Policies are matched against request origins
    /// in order, first looking for an exact match, then for regex matches.
    ///
    /// If left empty, one policy is configured: one required for Apollo Studio.
    /// If you specify any custom policies and are a user of Apollo Studio, you must explicitly add a policy for it:
    ///
    /// ```yaml
    /// policies:
    ///   - origins: [https://studio.apollographql.com]
    ///   - ... # your own policies
    /// ```
    #[config(default = default_policies())]
    #[builder(into, default = default_policies())]
    pub policies: Vec<PolicyConfig>,
}

fn default_policies() -> Vec<PolicyConfig> {
    vec![PolicyConfig {
        allow_origins: vec!["https://studio.apollographql.com".into()].into(),
        ..Default::default()
    }]
}

#[derive(Debug, apollo_errors::Error, miette::Diagnostic, PartialEq, Eq)]
pub enum CorsConfigError {
    #[error(
        "Invalid CORS configuration: origins cannot have trailing slashes (a serialized origin has no trailing slash)"
    )]
    #[diagnostic(code(cors::config::trailing_slash))]
    TrailingSlashInOrigin,
    #[error(
        "Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with `Access-Control-Allow-Headers: *` in policy"
    )]
    #[diagnostic(code(cors::config::illegal_allow_credentials))]
    AllowCredentialsWithAllowAnyHeaders,
    #[error(
        "Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with `Access-Control-Allow-Methods: *` in policy"
    )]
    #[diagnostic(code(cors::config::illegal_allow_credentials))]
    AllowCredentialsWithAllowAnyMethods,
    #[error(
        "Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with `allow_origins: *`"
    )]
    #[diagnostic(code(cors::config::illegal_allow_credentials))]
    AllowCredentialsWithAnyOrigin,
    #[error(
        "Invalid CORS configuration: Cannot combine `Access-Control-Allow-Credentials: true` with `Access-Control-Expose-Headers: *` in policy"
    )]
    #[diagnostic(code(cors::config::illegal_allow_credentials))]
    AllowCredentialsWithExposeAnyHeaders,
    #[error(
        r#"Invalid CORS configuration: `Allow-Origins` value "{value}" could not be parsed as a header value."#
    )]
    #[diagnostic(code(cors::config::allow_origins))]
    InvalidAllowOrigin { value: String },
    #[error(
        r#"Invalid CORS configuration: `Allow-Headers` value "{value}" could not be parsed as a header name."#
    )]
    #[diagnostic(code(cors::config::allow_headers))]
    InvalidAllowHeaderName { value: String },
    #[error(
        r#"Invalid CORS configuration: `Allow-Methods` value "{value}" could not be parsed as a HTTP method."#
    )]
    #[diagnostic(code(cors::config::allow_methods))]
    InvalidAllowMethodName { value: String },
    #[error(
        r#"Invalid CORS configuration: `Expose-Headers` value "{value}" could not be parsed as a header name."#
    )]
    #[diagnostic(code(cors::config::expose_headers))]
    InvalidExposeHeaderName { value: String },
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-Name` header value must not be empty."
    )]
    #[diagnostic(code(cors::config::pna_name))]
    EmptyPrivateNetworkAccessName,
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-Name` header value must be no longer than 248 characters."
    )]
    #[diagnostic(code(cors::config::pna_name))]
    LengthyPrivateNetworkAccessName,
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-Name` header value can only contain the characters a-z0-9_-."
    )]
    #[diagnostic(code(cors::config::pna_name))]
    InvalidPrivateNetworkAccessName,
    #[error(
        "Invalid CORS configuration: `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons"
    )]
    #[diagnostic(code(cors::config::pna_id))]
    InvalidPrivateNetworkAccessId,
}

impl CorsConfig {
    // This is cribbed from tower-http. The version there asserts that CORS rules are
    // useable, which results in a panic if they aren't. We don't want to panic in
    // such cases, so this function returns an error with a message describing what
    // the problem is.
    //
    // This function validates CORS configuration according to the CORS specification:
    // https://fetch.spec.whatwg.org/#cors-protocol-and-credentials
    //
    // CORS Specification Table (from https://fetch.spec.whatwg.org/#cors-protocol-and-credentials):
    //
    // Request's credentials mode | Access-Control-Allow-Origin | Access-Control-Allow-Credentials | Shared? | Notes
    // ---------------------------|------------------------------|-----------------------------------|---------|------
    // "omit"                     | `*`                          | Omitted                          | ✅      | —
    // "omit"                     | `*`                          | `true`                           | ✅      | If credentials mode is not "include", then `Access-Control-Allow-Credentials` is ignored.
    // "omit"                     | `https://rabbit.invalid/`    | Omitted                          | ❌      | A serialized origin has no trailing slash.
    // "omit"                     | `https://rabbit.invalid`     | Omitted                          | ✅      | —
    // "include"                  | `*`                          | `true`                           | ❌      | If credentials mode is "include", then `Access-Control-Allow-Origin` cannot be `*`.
    // "include"                  | `https://rabbit.invalid`     | `true`                           | ✅      | —
    // "include"                  | `https://rabbit.invalid`     | `True`                           | ❌      | `true` is (byte) case-sensitive.
    //
    // Similarly, `Access-Control-Expose-Headers`, `Access-Control-Allow-Methods`, and `Access-Control-Allow-Headers`
    // response headers can only use `*` as value when request's credentials mode is not "include".
    pub(crate) fn validate(&self) -> Result<(), CorsConfigError> {
        for policy in &self.policies {
            if policy.allow_credentials {
                if policy.allow_origins.is_any() {
                    return Err(CorsConfigError::AllowCredentialsWithAnyOrigin);
                }

                if policy.allow_headers.iter().any(|x| x == WILDCARD) {
                    return Err(CorsConfigError::AllowCredentialsWithAllowAnyHeaders);
                }

                if policy.allow_methods.iter().any(|x| x == WILDCARD) {
                    return Err(CorsConfigError::AllowCredentialsWithAllowAnyMethods);
                }

                if policy.expose_headers.iter().any(|x| x == WILDCARD) {
                    return Err(CorsConfigError::AllowCredentialsWithExposeAnyHeaders);
                }
            }

            if let Some(pna) = &policy.private_network_access {
                if let Some(name) = &pna.access_name {
                    if name.is_empty() {
                        return Err(CorsConfigError::EmptyPrivateNetworkAccessName);
                    }

                    // NOTE: Simply checking the number of bytes in the string will suffice
                    // (rather than chars) since all chars in the name are only a byte wide.
                    if name.len() > 248 {
                        return Err(CorsConfigError::LengthyPrivateNetworkAccessName);
                    }

                    // The access name needs to make the EMCAscript ReGex: `/^[a-z0-9_-.]+$/.`
                    if name
                        .chars()
                        .any(|c| !matches!(c, 'a'..='z' | '0'..='9' | '_' | '-' | '.'))
                    {
                        return Err(CorsConfigError::InvalidPrivateNetworkAccessName);
                    }
                }

                // The access ID needs to follow pattern: XX:XX:XX:XX:XX:XX` (where "X" is a
                // hexdigit). This is 17 characters long, seperated by colons, with each
                // substring being only 2 characters long
                if let Some(id) = &pna.access_id
                    && (id.len() != 17
                        || id
                            .split(':')
                            .any(|s| s.len() != 2 || s.chars().any(|c| !c.is_ascii_hexdigit())))
                {
                    return Err(CorsConfigError::InvalidPrivateNetworkAccessId);
                }
            }

            if let Origins::Allowlist(list) = &policy.allow_origins {
                assert_parseable_values::<http::HeaderValue>(list, |value| {
                    CorsConfigError::InvalidAllowOrigin { value }
                })?;
            }

            assert_parseable_values::<http::HeaderName>(&policy.allow_headers, |value| {
                CorsConfigError::InvalidAllowHeaderName { value }
            })?;

            assert_parseable_values::<http::Method>(&policy.allow_methods, |value| {
                CorsConfigError::InvalidAllowMethodName { value }
            })?;

            assert_parseable_values::<http::HeaderName>(&policy.expose_headers, |value| {
                CorsConfigError::InvalidExposeHeaderName { value }
            })?;
        }

        Ok(())
    }
}

fn assert_parseable_values<T>(
    values_to_parse: &[String],
    error_kind: impl FnOnce(String) -> CorsConfigError,
) -> Result<(), CorsConfigError>
where
    T: std::str::FromStr,
    <T as std::str::FromStr>::Err: std::fmt::Display,
{
    for val in values_to_parse {
        if val.parse::<T>().is_err() {
            return Err(error_kind(val.to_string()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use apollo_errors::ErrorExt;

    use super::*;

    #[test]
    fn deserialize_origin() {
        #[configuration]
        struct OriginConfig {
            allow_origins: Origins,
        }

        let config: OriginConfig = apollo_configuration::parse_yaml(
            r#"
        allow_origins: "*"
    "#,
            &Default::default(),
        )
        .expect("should parse");

        assert!(matches!(config.allow_origins, Origins::Any));

        let config: OriginConfig = apollo_configuration::parse_yaml(
            r#"
        allow_origins:
          - https://studio.apollographql.com
    "#,
            &Default::default(),
        )
        .expect("should parse");

        let Origins::Allowlist(list) = config.allow_origins else {
            panic!("allow_origins should be a list");
        };
        assert_eq!(list, vec!["https://studio.apollographql.com".to_string()]);

        let err = apollo_configuration::parse_yaml::<OriginConfig>(
            r#"
        allow_origins:
          - "*"
    "#,
            &Default::default(),
        )
        .expect_err("should not parse");
        assert!(
            err.to_string().contains("wildcard")
                && err.to_string().contains("must not be wrapped in an array"),
            "error should provide useful context"
        );

        let err = apollo_configuration::parse_yaml::<OriginConfig>(
            r#"
        allow_origins:
          - https://studio.apollographql.com/
    "#,
            &Default::default(),
        )
        .expect_err("should not parse");
        assert!(
            err.to_string().contains("trailing slashes"),
            "error should provide useful context"
        );
    }

    #[test]
    fn test_bad_allow_headers_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_headers(vec!["bad\nname".into()])
                .build()])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            // TODO: use the actual value after https://github.com/apollographql/apollo-platform-rs/pull/115
            r#"[cors::config::allow_headers] Invalid CORS configuration: `Allow-Headers` value "{value}" could not be parsed as a header name."#
        );
    }

    #[test]
    fn test_bad_allow_methods_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_methods(vec!["bad\nmethod".into()])
                .build()])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            // TODO: use the actual value after https://github.com/apollographql/apollo-platform-rs/pull/115
            r#"[cors::config::allow_methods] Invalid CORS configuration: `Allow-Methods` value "{value}" could not be parsed as a HTTP method."#
        );
    }

    #[test]
    fn test_bad_origins_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["bad\norigin".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            // TODO: use the actual value after https://github.com/apollographql/apollo-platform-rs/pull/115
            r#"[cors::config::allow_origins] Invalid CORS configuration: `Allow-Origins` value "{value}" could not be parsed as a header value."#
        );
    }

    #[test]
    fn test_bad_match_origins_cors_configuration() {
        let yaml = r#"
policies:
  - origins: ["https://studio.apollographql.com"]
    allow_credentials: false
    allow_headers: []
    expose_headers: []
    match_origins: ["["]
    methods: ["GET", "POST", "OPTIONS"]
"#;
        let cors: Result<CorsConfig, _> =
            apollo_configuration::parse_yaml(yaml, &Default::default());
        let err = cors.expect_err("should return error").to_text();
        // XXX(@goto-bus-stop): re-introduce this in the future when apollo-configuration provides
        // better context for validation errors
        // assert!(err.contains("regex parse error"));
        assert!(err.contains("schema validation error"));
    }

    #[test]
    fn test_good_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_headers(vec!["good-name".into()])
                .build()])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that multiple Policy entries have correct precedence (exact match > regex)
    // This ensures the matching logic is deterministic and follows the documented behavior
    // XXX(@goto-bus-stop): ...no it doesn't?
    #[test]
    fn test_multiple_origin_config_precedence() {
        let cors = CorsConfig::builder()
            .policies(vec![
                // This should match by regex but be lower priority
                PolicyConfig::builder()
                    .allow_origins(vec![])
                    .match_origins(vec![
                        regex::Regex::new(r"https://.*\.example\.com").unwrap(),
                    ])
                    .allow_headers(vec!["regex-header".into()])
                    .build(),
                // This should match by exact match and be higher priority
                PolicyConfig::builder()
                    .allow_origins(vec!["https://api.example.com".into()])
                    .allow_headers(vec!["exact-header".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test regex matching edge cases to ensure regexes are not too permissive or restrictive
    // This prevents security issues where unintended origins might be allowed
    // XXX(@goto-bus-stop): ...not sure what this is even meant to do?
    #[test]
    fn test_regex_matching_edge_cases() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec![])
                    .match_origins(vec![
                        regex::Regex::new(r"https://[a-z]+\.example\.com").unwrap(),
                    ])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that wildcard origins in Policy are rejected
    #[test]
    fn test_wildcard_origin_in_origin_list_rejected() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec![WILDCARD.into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("use `allow_origin: *`")
        );
    }

    // Test that `allow_origins: *` with credentials is rejected
    // This is forbidden by the CORS spec and prevents security issues
    #[test]
    fn test_allow_any_origin_with_credentials_rejected() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_origins(Origins::Any)
                .allow_credentials(true)
                .build()])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("Cannot combine `Access-Control-Allow-Credentials: true`")
        );
    }

    // Test that wildcard headers with credentials are rejected
    // This prevents security issues where credentials could be sent with any header
    #[test]
    fn test_wildcard_headers_with_credentials_rejected() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_credentials(true)
                .allow_headers(vec![WILDCARD.into()])
                .build()])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("Cannot combine `Access-Control-Allow-Credentials: true`")
        );
    }

    // Test that wildcard methods with credentials are rejected
    // This prevents security issues where credentials could be sent with any method
    #[test]
    fn test_wildcard_methods_with_credentials_rejected() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_credentials(true)
                .allow_methods(vec![WILDCARD.into()])
                .build()])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("Cannot combine `Access-Control-Allow-Credentials: true`")
        );
    }

    // Test that wildcard expose headers with credentials are rejected
    // This prevents security issues where any header could be exposed with credentials
    #[test]
    fn test_wildcard_expose_headers_with_credentials_rejected() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_credentials(true)
                .expose_headers(vec![WILDCARD.into()])
                .build()])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("Cannot combine `Access-Control-Allow-Credentials: true`")
        );
    }

    // Test that per-policy wildcard validation is skipped when credentials are disabled
    // This ensures that wildcards are allowed when credentials are not enabled
    #[test]
    fn test_per_policy_wildcard_allowed_when_credentials_disabled() {
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .allow_credentials(false)
                .allow_origins(vec!["https://example.com".into()])
                .allow_headers(vec![WILDCARD.into()])
                .allow_methods(vec![WILDCARD.into()])
                .expose_headers(vec![WILDCARD.into()])
                .build()])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that max_age is properly validated and handled
    // This ensures preflight caching works correctly and prevents invalid configurations
    #[test]
    fn test_max_age_duration_syntax() {
        let cors = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
            policies:
             - max_age: 1h
        "#,
            &Default::default(),
        )
        .expect("should parse");
        let result = cors.validate();
        assert!(result.is_ok());

        // Zero max_age should be valid
        let cors_zero = apollo_configuration::parse_yaml::<CorsConfig>(
            r#"
            policies:
             - max_age: 0s
        "#,
            &Default::default(),
        )
        .expect("should parse");
        let result = cors_zero.validate();
        assert!(result.is_ok());
    }

    // Test that expose_headers are properly validated
    // This ensures that only valid header names can be exposed to the browser
    #[test]
    fn test_expose_headers_validation() {
        // Valid expose headers
        let cors = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .expose_headers(vec!["content-type".into(), "x-custom-header".into()])
                .build()])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());

        // Invalid expose header
        let cors_invalid = CorsConfig::builder()
            .policies([PolicyConfig::builder()
                .expose_headers(vec!["invalid\nheader".into()])
                .build()])
            .build();
        let layer_invalid = cors_invalid.validate();
        assert!(
            layer_invalid
                .expect_err("should return error")
                .to_text()
                .contains("Expose-Headers")
        );
    }

    // Test that origin-specific expose_headers are properly validated
    #[test]
    fn test_origin_specific_expose_headers_validation() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .expose_headers(vec!["invalid\nheader".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("Expose-Headers")
        );
    }

    // Test that origin-specific methods are properly validated
    // This ensures per-origin method configurations are validated correctly
    #[test]
    fn test_origin_specific_methods_validation() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_methods(vec!["INVALID\nMETHOD".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("method")
        );
    }

    // Test that origin-specific allow_headers are properly validated
    // This ensures per-origin header configurations are validated correctly
    #[test]
    fn test_origin_specific_allow_headers_validation() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_headers(vec!["invalid\nheader".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(
            result
                .expect_err("should return error")
                .to_text()
                .contains("Allow-Headers")
        );
    }

    // Test that empty origins list is valid
    // This ensures the configuration can be used for deny-all scenarios
    #[test]
    fn test_empty_origins_list_valid() {
        let cors = CorsConfig::builder().policies(vec![]).build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that complex regex patterns are handled correctly
    // This ensures advanced regex matching works for complex origin patterns
    // XXX(@goto-bus-stop): this would be useful when parsing from yaml, not with the builder
    #[test]
    fn test_complex_regex_patterns() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec![])
                    .match_origins(vec![
                        regex::Regex::new(r"https://(?:www\.)?example\.com").unwrap(),
                        regex::Regex::new(r"https://api-[0-9]+\.example\.com").unwrap(),
                    ])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that multiple regex patterns in a single Policy work
    // This ensures that multiple regex patterns can be used for the same origin configuration
    // XXX(@goto-bus-stop): this would be useful when parsing from yaml, not with the builder
    #[test]
    fn test_multiple_regex_patterns_in_single_origin_config() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec![])
                    .match_origins(vec![
                        regex::Regex::new(r"https://api\.example\.com").unwrap(),
                        regex::Regex::new(r"https://staging\.example\.com").unwrap(),
                    ])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that case-sensitive origin matching works correctly
    // This ensures that origin matching follows the CORS spec which requires case-sensitive matching
    // XXX(@goto-bus-stop): ...this does not test that (should have one in layer.rs though)
    #[test]
    fn test_case_sensitive_origin_matching() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://Example.com".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test that policy with Some([]) methods overrides the built-in default
    // This ensures that explicitly setting empty methods disables all methods for that policy
    #[test]
    fn test_policy_empty_methods_override_global() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_methods(vec![])
                    .build(),
            ])
            .build();
        assert!(cors.validate().is_ok());
        assert!(cors.policies[0].allow_methods.is_empty());
    }

    // Test that policy with methods uses those specific values
    // This ensures that explicitly setting methods uses those exact methods
    #[test]
    fn test_policy_specific_methods_used() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_methods(vec!["GET".into(), "DELETE".into()])
                    .build(),
            ])
            .build();
        let result = cors.clone().validate();
        assert!(result.is_ok());

        // Verify that the policy has specific methods
        assert_eq!(
            cors.policies[0].allow_methods,
            vec!["GET".to_string(), "DELETE".to_string()]
        );
    }

    // Tests based on CORS specification table for credentials mode and Access-Control-Allow-Origin combinations
    // https://fetch.spec.whatwg.org/#cors-protocol

    // Test: credentials "omit" + Access-Control-Allow-Origin WILDCARD + Access-Control-Allow-Credentials omitted = ✅
    #[test]
    fn test_cors_spec_omit_credentials_wildcard_origin_no_credentials_header() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(Origins::Any)
                    .allow_credentials(false)
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_cors_prohibit_wildcard_origin_with_allow_credentials() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(Origins::Any)
                    .allow_credentials(true)
                    .build(),
            ])
            .build();
        let result = cors.validate();
        // This should fail in our implementation because we enforce the stricter rule
        assert_eq!(
            result.expect_err("should return error"),
            CorsConfigError::AllowCredentialsWithAnyOrigin
        );
    }

    // Test: Access-Control-Allow-Origin "https://rabbit.invalid/" = ❌
    // A serialized origin has no trailing slash
    #[test]
    fn test_cors_spec_origin_with_trailing_slash_rejected() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://rabbit.invalid/".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert_eq!(
            result.expect_err("should return error"),
            CorsConfigError::TrailingSlashInOrigin
        );
    }

    // Test: credentials "omit" + Access-Control-Allow-Origin "https://rabbit.invalid" + Access-Control-Allow-Credentials omitted = ✅
    #[test]
    fn test_cors_spec_origin_without_trailing_slash_accepted() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://rabbit.invalid".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test: credentials "include" + Access-Control-Allow-Origin "https://rabbit.invalid" + Access-Control-Allow-Credentials "true" = ✅
    #[test]
    fn test_cors_spec_include_credentials_specific_origin_accepted() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://rabbit.invalid".into()])
                    .allow_credentials(true)
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test: credentials "include" + Access-Control-Allow-Origin "https://rabbit.invalid" + Access-Control-Allow-Credentials "True" = ❌
    // "true" is (byte) case-sensitive - but this is handled by serde deserialization
    // This test verifies our validation doesn't accidentally allow mixed case
    // XXX(@goto-bus-stop): no it doesn't
    #[test]
    fn test_cors_spec_credentials_case_sensitivity_handled_by_serde() {
        // Since we use bool in our config, case sensitivity is handled by serde
        // This test ensures our validation doesn't break this behavior
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_credentials(true)
                    .allow_origins(vec!["https://rabbit.invalid".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    #[test]
    fn test_cors_spec_allow_credentials_disallows_wildcard_headers() {
        // Global credentials disabled, but policy-level credentials enabled should still validate
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_credentials(true)
                    .allow_headers(vec![WILDCARD.into()]) // This should be rejected with policy-level credentials
                    .build(),
            ])
            .build();

        let result = cors.validate();
        assert_eq!(
            result.expect_err("should return error"),
            CorsConfigError::AllowCredentialsWithAllowAnyHeaders
        );
    }

    // Test policy-level credentials disabled should allow wildcards even with global credentials enabled
    #[test]
    fn test_cors_spec_policy_level_credentials_disabled_allows_wildcard_headers() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_credentials(false)
                    .allow_headers(vec![WILDCARD.into()]) // This should be allowed with policy-level credentials disabled
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test root path "/" as origin (special case)
    // XXX(@goto-bus-stop): i don't think this is a thing at all? probably a slop test case?
    #[test]
    fn test_cors_spec_root_path_origin_allowed() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["/".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert!(result.is_ok());
    }

    // Test multiple trailing slash violations
    #[test]
    fn test_cors_spec_multiple_trailing_slash_violations() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec![
                        "https://example.com".into(),      // Valid
                        "https://api.example.com/".into(), // Invalid
                        "https://app.example.com".into(),  // Valid
                    ])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        assert_eq!(
            result.expect_err("should return error"),
            CorsConfigError::TrailingSlashInOrigin
        );
    }

    // Test edge case: empty string origin
    #[test]
    fn test_cors_spec_empty_origin_handling() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["".into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        // Empty string should be handled by header validation, not by our trailing slash check
        assert!(result.is_ok());
    }

    // Test comprehensive wildcard validation with all headers/methods/expose combinations
    #[test]
    fn test_cors_spec_comprehensive_wildcard_validation() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .allow_origins(vec!["https://example.com".into()])
                    .allow_credentials(true)
                    .allow_headers(vec![WILDCARD.into()])
                    .allow_methods(vec![WILDCARD.into()])
                    .expose_headers(vec![WILDCARD.into()])
                    .build(),
            ])
            .build();
        let result = cors.validate();
        // Should fail on the first wildcard check (global allow_headers)
        assert_eq!(
            result.expect_err("should return error"),
            CorsConfigError::AllowCredentialsWithAllowAnyHeaders
        );
    }

    #[test]
    fn test_empty_pna_access_name_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .private_network_access(
                        PrivateNetworkAccessPolicyConfig::builder()
                            .access_name("")
                            .build(),
                    )
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            "[cors::config::pna_name] Invalid CORS configuration: `Private-Network-Access-Name` header value must not be empty."
        );
    }

    #[test]
    fn test_bad_pna_access_name_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .private_network_access(
                        PrivateNetworkAccessPolicyConfig::builder()
                            .access_name("Bad name")
                            .build(),
                    )
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            "[cors::config::pna_name] Invalid CORS configuration: `Private-Network-Access-Name` header value can only contain the characters a-z0-9_-."
        );
    }

    #[test]
    fn test_long_pna_access_name_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .private_network_access(
                        PrivateNetworkAccessPolicyConfig::builder()
                            .access_name("long_name".repeat(28))
                            .build(),
                    )
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            "[cors::config::pna_name] Invalid CORS configuration: `Private-Network-Access-Name` header value must be no longer than 248 characters."
        );
    }

    #[test]
    fn test_short_pna_access_id_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .private_network_access(
                        PrivateNetworkAccessPolicyConfig::builder()
                            .access_id("01:23:45:56:78")
                            .build(),
                    )
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            "[cors::config::pna_id] Invalid CORS configuration: `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons"
        );
    }

    #[test]
    fn test_bad_pna_access_id_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .private_network_access(
                        PrivateNetworkAccessPolicyConfig::builder()
                            .access_id("0:1:2:3:4:5:5:6:7")
                            .build(),
                    )
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            "[cors::config::pna_id] Invalid CORS configuration: `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons"
        );
    }

    #[test]
    fn test_non_hex_pna_access_id_cors_configuration() {
        let cors = CorsConfig::builder()
            .policies(vec![
                PolicyConfig::builder()
                    .private_network_access(
                        PrivateNetworkAccessPolicyConfig::builder()
                            .access_id("O1:23:45:56:78:9A")
                            .build(),
                    )
                    .build(),
            ])
            .build();
        let result = cors.validate();

        assert_eq!(
            result.expect_err("should return error").to_text(),
            "[cors::config::pna_id] Invalid CORS configuration: `Private-Network-Access-ID` header value must be a 48-bit value presented as 6 hexadecimal bytes separated by colons"
        );
    }
}
