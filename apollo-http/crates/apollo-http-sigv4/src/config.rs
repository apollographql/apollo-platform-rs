//! Configuration for the SigV4 signing layer.

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use apollo_redaction::Redacted;

/// Configuration for the SigV4 signing layer.
///
/// ```yaml
/// region: us-east-1
/// service_name: appsync
/// credentials:
///   hardcoded:
///     access_key_id: "AKIAIOSFODNN7EXAMPLE"
///     secret_access_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY"
/// ```
#[non_exhaustive]
#[configuration(validate = validate_thresholds)]
pub struct SigV4Config {
    /// AWS region the signed request targets (for example `us-east-1`).
    #[config(required, validate = validate_non_empty_string)]
    pub(crate) region: String,

    /// AWS service name the signed request targets. Selects service-specific
    /// signing behaviour:
    ///
    /// - `vpc-lattice-svcs` — body is treated as an unsigned payload.
    /// - `appsync`, `s3` — an `x-amz-content-sha256` header is added with the
    ///   SHA-256 of the body.
    /// - any other value — no payload checksum header is added.
    #[config(required, validate = validate_service_name)]
    pub(crate) service_name: String,

    /// How credentials are resolved.
    #[config(required)]
    pub(crate) credentials: Credentials,

    /// Enable chunked SigV4 signing (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`) for
    /// bodies larger than `buffered_threshold`. When enabled, large request
    /// bodies are streamed as per-chunk-signed segments rather than being
    /// buffered in memory in full.
    ///
    /// Only Amazon S3 and MinIO are known to support this wire format. Leave
    /// this disabled for Cloudflare R2, DigitalOcean Spaces, Backblaze B2, and
    /// other S3-compatible providers that accept standard SigV4 body signing
    /// but not the `aws-chunked` re-framing.
    #[config(default = false)]
    pub(crate) chunked_signing: bool,

    /// Body size threshold in bytes above which chunked signing is used when
    /// `chunked_signing` is enabled. Bodies at or below this threshold are
    /// buffered in memory and hashed regardless of `chunked_signing`.
    #[config(default = 1_048_576)]
    pub(crate) buffered_threshold: u64,

    /// Chunk size in bytes for chunked signing mode. Must be at least 8 KiB
    /// per the SigV4 streaming specification and no larger than
    /// `buffered_threshold`.
    #[config(default = 65_536)]
    pub(crate) chunk_size: u64,
}

/// AWS credential source.
#[non_exhaustive]
#[configuration]
pub enum Credentials {
    /// Static credentials supplied directly in configuration. Never refreshed.
    Hardcoded(HardcodedCredentials),

    /// AWS default credential chain. Resolves credentials in the order
    /// defined by the [AWS documentation](https://docs.aws.amazon.com/sdkref/latest/guide/settings-reference.html#precedenceOfSettings).
    DefaultChain(DefaultChainCredentials),

    /// Assume an IAM role via STS. The STS call is authenticated by the
    /// default credential chain.
    AssumeRole(AssumeRoleCredentials),
}

/// Static AWS credentials.
#[non_exhaustive]
#[configuration]
pub struct HardcodedCredentials {
    /// AWS access key ID.
    #[config(required, validate = validate_non_empty_string)]
    pub(crate) access_key_id: String,

    /// AWS secret access key. Redacted from `Debug`, `Display`, and serde output.
    #[config(required, validate = validate_non_empty_redacted)]
    pub(crate) secret_access_key: Redacted<String>,
}

/// AWS default credential chain.
#[non_exhaustive]
#[configuration]
pub struct DefaultChainCredentials {
    /// Named AWS profile to resolve from the shared credentials file. When
    /// omitted, the default profile is used.
    #[config(validate = validate_optional_non_empty)]
    pub(crate) profile_name: Option<String>,
}

/// STS `AssumeRole` configuration.
#[non_exhaustive]
#[configuration]
pub struct AssumeRoleCredentials {
    /// ARN of the IAM role to assume.
    #[config(required, validate = validate_role_arn)]
    pub(crate) role_arn: String,

    /// Session name reported to STS.
    #[config(required, validate = validate_non_empty_string)]
    pub(crate) session_name: String,

    /// External ID required by some role trust policies.
    #[config(validate = validate_optional_non_empty)]
    pub(crate) external_id: Option<String>,
}

fn validate_non_empty_string(value: &str, mut errors: ErrorCollector<'_>) {
    if value.is_empty() {
        errors.report_simple("must be non-empty");
    }
}

fn validate_service_name(value: &str, mut errors: ErrorCollector<'_>) {
    if value.is_empty() {
        errors.report_simple("must be non-empty");
    } else if value == "vpc-lattice-svc" {
        errors.report_simple(
            "did you mean `vpc-lattice-svcs`? \
             The VPC Lattice signing service name ends in `svcs`",
        );
    }
}

fn validate_non_empty_redacted(value: &Redacted<String>, mut errors: ErrorCollector<'_>) {
    if value.unredact().is_empty() {
        errors.report_simple("must be non-empty");
    }
}

fn validate_optional_non_empty(value: &Option<String>, mut errors: ErrorCollector<'_>) {
    if let Some(s) = value.as_deref()
        && s.is_empty()
    {
        errors.report_simple("if specified, must be non-empty");
    }
}

fn validate_role_arn(value: &str, mut errors: ErrorCollector<'_>) {
    if value.is_empty() {
        errors.report_simple("must be non-empty");
    } else if !value.starts_with("arn:") {
        errors.report_simple(format!(
            "must be a valid AWS IAM role ARN starting with `arn:`, got `{value}`"
        ));
    } else if value.split(':').count() < 6 {
        errors.report_simple(format!(
            "must be a valid AWS IAM role ARN of the form \
             `arn:partition:iam::account-id:role/name`, got `{value}`"
        ));
    }
}

fn validate_thresholds(config: &SigV4Config, mut errors: ErrorCollector<'_>) {
    if config.chunked_signing && config.service_name != "s3" {
        errors.report_simple(
            "chunked_signing is only supported for service_name \"s3\"; \
             Cloudflare R2, DigitalOcean Spaces, Backblaze B2, and other \
             S3-compatible providers do not accept the aws-chunked wire format",
        );
    }

    // 8 KiB is the minimum chunk size per the SigV4 streaming specification
    // (AWS S3 rejects smaller chunks). Must equal MIN_CHUNK_SIZE in the
    // signing layer.
    const MIN_CHUNK: u64 = 8 * 1024;

    if config.chunk_size < MIN_CHUNK {
        errors.report_simple(format!(
            "chunk_size must be at least {MIN_CHUNK} bytes (8 KiB) per the SigV4 streaming spec"
        ));
    }
    if config.buffered_threshold < config.chunk_size {
        errors.report_simple(format!(
            "buffered_threshold ({}) must be at least chunk_size ({})",
            config.buffered_threshold, config.chunk_size
        ));
    }
    // The signing layer uses chunk_size as a buffer capacity (usize). Reject
    // values that would truncate on this platform.
    if config.chunk_size > usize::MAX as u64 {
        errors.report_simple(format!(
            "chunk_size ({}) exceeds the maximum supported value on this platform ({})",
            config.chunk_size,
            usize::MAX,
        ));
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;
    use indoc::indoc;

    use super::*;

    fn parse(yaml: &str) -> SigV4Config {
        parse_yaml(yaml, &Default::default()).expect("valid config")
    }

    #[test]
    fn hardcoded_credentials_parse() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKIDEXAMPLE
                secret_access_key: secret-value
        "#};
        let config = parse(yaml);
        assert_eq!(config.region, "us-east-1");
        assert_eq!(config.service_name, "appsync");
        let Credentials::Hardcoded(creds) = &config.credentials else {
            panic!(
                "expected hardcoded credentials, got {:?}",
                config.credentials
            );
        };
        assert_eq!(creds.access_key_id, "AKIDEXAMPLE");
        assert_eq!(creds.secret_access_key.unredact(), "secret-value");
    }

    #[test]
    fn default_chain_credentials_parse_without_profile() {
        let yaml = indoc! {r#"
            region: us-west-2
            service_name: lambda
            credentials:
              default_chain: {}
        "#};
        let config = parse(yaml);
        let Credentials::DefaultChain(creds) = &config.credentials else {
            panic!("expected default chain, got {:?}", config.credentials);
        };
        assert_eq!(creds.profile_name, None);
    }

    #[test]
    fn default_chain_credentials_parse_with_profile() {
        let yaml = indoc! {r#"
            region: us-west-2
            service_name: lambda
            credentials:
              default_chain:
                profile_name: my-profile
        "#};
        let config = parse(yaml);
        let Credentials::DefaultChain(creds) = &config.credentials else {
            panic!("expected default chain, got {:?}", config.credentials);
        };
        assert_eq!(creds.profile_name.as_deref(), Some("my-profile"));
    }

    #[test]
    fn assume_role_credentials_parse() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: arn:aws:iam::123456789012:role/MyRole
                session_name: my-session
                external_id: UniqueExternalId
        "#};
        let config = parse(yaml);
        let Credentials::AssumeRole(creds) = &config.credentials else {
            panic!("expected assume role, got {:?}", config.credentials);
        };
        assert_eq!(creds.role_arn, "arn:aws:iam::123456789012:role/MyRole");
        assert_eq!(creds.session_name, "my-session");
        assert_eq!(creds.external_id.as_deref(), Some("UniqueExternalId"));
    }

    #[test]
    fn assume_role_external_id_is_optional() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: arn:aws:iam::123456789012:role/MyRole
                session_name: my-session
        "#};
        let config = parse(yaml);
        let Credentials::AssumeRole(creds) = &config.credentials else {
            panic!("expected assume role, got {:?}", config.credentials);
        };
        assert_eq!(creds.external_id, None);
    }

    #[test]
    fn missing_region_is_rejected() {
        let yaml = indoc! {r#"
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
        "#};
        let err = parse_yaml::<SigV4Config>(yaml, &Default::default())
            .expect_err("missing region must fail");
        let rendered = format!("{err:?}");
        assert!(
            rendered.contains("region"),
            "error should mention the missing field, got: {rendered}"
        );
    }

    #[test]
    fn missing_service_name_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
        "#};
        let err = parse_yaml::<SigV4Config>(yaml, &Default::default())
            .expect_err("missing service_name must fail");
        let rendered = format!("{err:?}");
        assert!(
            rendered.contains("service_name"),
            "error should mention the missing field, got: {rendered}"
        );
    }

    #[test]
    fn missing_credentials_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
        "#};
        let err = parse_yaml::<SigV4Config>(yaml, &Default::default())
            .expect_err("missing credentials must fail");
        let rendered = format!("{err:?}");
        assert!(
            rendered.contains("credentials"),
            "error should mention the missing field, got: {rendered}"
        );
    }

    fn expect_validation_error(yaml: &str, expected_substring: &str) {
        let err = parse_yaml::<SigV4Config>(yaml, &Default::default())
            .expect_err("validation must reject this config");
        let rendered = format!("{err:?}");
        assert!(
            rendered.contains(expected_substring),
            "error should mention {expected_substring:?}, got: {rendered}"
        );
    }

    #[test]
    fn empty_region_is_rejected() {
        let yaml = indoc! {r#"
            region: ""
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
        "#};
        expect_validation_error(yaml, "region");
    }

    #[test]
    fn empty_service_name_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: ""
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
        "#};
        expect_validation_error(yaml, "service_name");
    }

    #[test]
    fn vpc_lattice_svc_typo_is_rejected() {
        // "vpc-lattice-svc" (missing trailing 's') is a common typo for the
        // VPC Lattice signing service name "vpc-lattice-svcs". The wrong name
        // silently disables UNSIGNED-PAYLOAD signing, causing VPC Lattice to
        // reject requests with an auth error.
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: vpc-lattice-svc
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
        "#};
        expect_validation_error(yaml, "service_name");
    }

    #[test]
    fn empty_access_key_id_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: ""
                secret_access_key: secret
        "#};
        expect_validation_error(yaml, "access_key_id");
    }

    #[test]
    fn empty_secret_access_key_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: ""
        "#};
        expect_validation_error(yaml, "secret_access_key");
    }

    #[test]
    fn empty_profile_name_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              default_chain:
                profile_name: ""
        "#};
        expect_validation_error(yaml, "profile_name");
    }

    #[test]
    fn empty_role_arn_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: ""
                session_name: my-session
        "#};
        expect_validation_error(yaml, "role_arn");
    }

    #[test]
    fn malformed_role_arn_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: just-some-string
                session_name: my-session
        "#};
        expect_validation_error(yaml, "role_arn");
    }

    #[test]
    fn truncated_role_arn_is_rejected() {
        // Starts with "arn:" but lacks the required partition:service:region:account:resource
        // segments — would fail at STS otherwise.
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: arn:aws:iam
                session_name: my-session
        "#};
        expect_validation_error(yaml, "role_arn");
    }

    #[test]
    fn empty_session_name_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: arn:aws:iam::123456789012:role/MyRole
                session_name: ""
        "#};
        expect_validation_error(yaml, "session_name");
    }

    #[test]
    fn empty_external_id_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              assume_role:
                role_arn: arn:aws:iam::123456789012:role/MyRole
                session_name: my-session
                external_id: ""
        "#};
        expect_validation_error(yaml, "external_id");
    }

    #[test]
    fn chunked_signing_on_non_s3_service_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
            chunked_signing: true
        "#};
        expect_validation_error(yaml, "chunked_signing");
    }

    #[test]
    fn chunked_signing_on_s3_is_accepted() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: s3
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
            chunked_signing: true
        "#};
        let config = parse(yaml);
        assert!(config.chunked_signing);
    }

    #[test]
    fn chunk_size_below_minimum_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
            chunk_size: 4096
        "#};
        expect_validation_error(yaml, "chunk_size");
    }

    #[test]
    fn buffered_threshold_below_chunk_size_is_rejected() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
            chunk_size: 65536
            buffered_threshold: 8192
        "#};
        expect_validation_error(yaml, "buffered_threshold");
    }

    #[test]
    fn threshold_defaults_are_applied_when_omitted() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: secret
        "#};
        let config = parse(yaml);
        assert_eq!(config.buffered_threshold, 1_048_576);
        assert_eq!(config.chunk_size, 65_536);
    }

    #[test]
    fn secret_access_key_is_redacted_in_debug_output() {
        let yaml = indoc! {r#"
            region: us-east-1
            service_name: appsync
            credentials:
              hardcoded:
                access_key_id: AKID
                secret_access_key: super-secret-value
        "#};
        let config = parse(yaml);
        let debug = format!("{:?}", config.credentials);
        assert!(
            !debug.contains("super-secret-value"),
            "secret leaked through Debug: {debug}"
        );
        assert!(
            debug.contains("REDACTED"),
            "expected REDACTED marker in {debug}"
        );
    }

    #[test]
    fn json_schema_snapshot() {
        insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<SigV4Config>());
    }
}
