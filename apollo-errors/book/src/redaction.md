# Error Redaction

Automatic and manual redaction of sensitive data in errors across all output formats.

## Why Redaction Matters

Errors can contain sensitive data that shouldn't be exposed to clients or logged in plaintext. apollo-errors-rs provides both automatic and manual redaction to protect sensitive information.

**Common sensitive data in errors:**
- Passwords, API keys, tokens
- PII (email addresses, phone numbers, SSNs)
- Internal paths, hostnames, IP addresses
- Database connection strings
- Stack traces with internal implementation details

## Automatic Redaction

Mark fields for automatic redaction:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum AuthError {
    #[error("Authentication failed")]
    #[diagnostic(code(apollo_router::auth::invalid_credentials))]
    InvalidCredentials {
        #[extension]
        username: String,

        #[extension]
        #[redact(password)]  // Automatically redacted
        password: String,

        #[extension]
        ip_address: String,
    },
}
```

**Redacted output:**

In all formats (GraphQL JSON, JSON, plain text, HTML), the `password` field appears as `********` while other fields remain visible.

**Redaction applies to:**
- Client error responses (all formats)
- Structured logs (if configured)
- Error introspection output
- Documentation generation

## Partial Redaction

Redact part of a field value:

```rust
use apollo_errors::Error;
use miette::Diagnostic;

#[derive(Debug, Diagnostic, Error)]
pub enum DatabaseError {
    #[error("Failed to connect to database")]
    #[diagnostic(code(apollo_router::database::connection_failed))]
    ConnectionFailed {
        #[extension]
        #[redact(url)]
        connection_string: String,

        #[extension]
        #[redact(email)]  // email@domain.com -> e***l@domain.com
        admin_email: String,

        #[extension]
        #[redact(ip)]  // 192.168.1.100 -> 192.168.*.*
        server_ip: String,
    },
}
```

**Partial redaction strategies:**

| Strategy | Input | Output | Use Case |
|----------|-------|--------|----------|
| `url` | `postgres://user:pass@host/db` | `****/db` | Connection strings, URLs |
| `email` | `admin@example.com` | `a***n@example.com` | Email addresses |
| `ip` | `192.168.1.100` | `192.168.*.*` | IP addresses |
| `last4` | `1234567890` | `******7890` | Credit cards, tokens |
| `first4` | `sk_live_abc123` | `sk_l***` | API keys |
| `card` | `4111-1111-1111-1111` | `************1111` | Credit cards (fixed length) |
| `fixed(n)` | `"password123"` (n=4) | `pass*******` | Show first n chars |


## Best Practices

**Always redact:**
- Passwords, API keys, tokens, secrets
- Authentication credentials
- Cryptographic material

**Consider redacting:**
- PII (emails, phone numbers, addresses)
- Internal system details (paths, hostnames)
- Database connection strings
- Stack traces in production

**Don't redact:**
- Error codes (needed for client handling)
- Generic error messages
- Field names, types
- Trace IDs, request IDs

**Use partial redaction when:**
- Debugging requires some context
- Supporting users who need to verify their input
- Balancing security and usability

## Related Documentation

- **[Macro Usage](./error-types.md)** - Defining errors with extension fields
- **[Output Formats](./formats.md)** - How redaction appears in different formats
- **[Introduction](./index.md)** - Main library documentation