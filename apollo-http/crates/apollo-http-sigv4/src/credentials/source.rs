use apollo_redaction::Redacted;

/// How AWS credentials should be resolved.
#[derive(Debug, Clone)]
pub(crate) enum CredentialsSource {
    /// Static credentials returned verbatim — never refreshed.
    Hardcoded {
        access_key_id: String,
        secret_access_key: Redacted<String>,
    },

    /// AWS default credential chain — environment variables, shared
    /// credentials file, IMDS, ECS task role, etc., in the standard order.
    /// When `profile_name` is `None` the chain uses default profile
    /// resolution.
    DefaultChain { profile_name: Option<String> },

    /// Assume an IAM role via STS. The STS call is authenticated by the AWS
    /// default credential chain.
    AssumeRole {
        role_arn: String,
        session_name: String,
        external_id: Option<String>,
    },
}
