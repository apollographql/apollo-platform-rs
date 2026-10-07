# Changelog

All notable changes to **apollo-http-sigv4** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.2]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.3.0]

### 🐛 Bug Fixes

#### name injected SigV4 configuration sources in validation errors ([#539](https://github.com/apollographql/apollo-platform-rs/pull/539)) by @BrynCooke

Errors involving `service_name`, `body_signing`, `chunk_size`, and `threshold` name the
environment variable or CLI flag that supplied an invalid override.

#### hide the AWS secret access key in configuration errors ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

Configuration error snippets now hide the AWS secret access key.



## [0.1.1]

### ✨ Features

#### add chunked SigV4 signing for large S3 uploads ([#494](https://github.com/apollographql/apollo-platform-rs/pull/494)) by @BrynCooke

`SigV4SigningLayer` can now stream large request bodies to S3 using
`STREAMING-AWS4-HMAC-SHA256-PAYLOAD` rather than buffering the entire body
in memory. Enable it with `body_signing: chunked` in `SigV4Config`:

```yaml
region: us-east-1
service_name: s3
credentials:
  default_chain: {}
body_signing:
  chunked:
    threshold: "4 MiB"   # bodies larger than this stream as signed chunks
    chunk_size: "256 KiB" # size of each chunk
```

Bodies at or below `threshold` (default `"1 MiB"`) continue to use buffered
signing. Only Amazon S3 and MinIO accept the `aws-chunked` wire format;
other S3-compatible providers (Cloudflare R2, DigitalOcean Spaces, Backblaze
B2) do not support it.

#### add OTel span and counter metric for SigV4 signing attempts ([#492](https://github.com/apollographql/apollo-platform-rs/pull/492)) by @BrynCooke

`apollo-http-sigv4` now emits a span and a counter metric for every signing
attempt.

**Span** `apollo.sigv4.signing` — present on every attempt, carries
`apollo.sigv4.signing.service` and `cloud.region`. Failed attempts additionally
set `error.type` (`credential_error` for credential resolution failures,
`signing_error` for all other failures).

**Counter** `apollo.sigv4.signing.requests` (unit: `{request}`) — incremented on
every attempt, carries `apollo.sigv4.signing.service`. Failed attempts
additionally set `error.type` with the same values as the span.


### 📚 Documentation

#### expand crate-level docs with a Quick start example; document chunked signing wire headers and the S3 multipart workaround for unknown-size bodies ([#494](https://github.com/apollographql/apollo-platform-rs/pull/494)) by @BrynCooke



## [0.1.0]

### ✨ Features

#### add Tower middleware for AWS SigV4 request signing ([#451](https://github.com/apollographql/apollo-platform-rs/pull/451)) by @BrynCooke

`SigV4SigningLayer` signs outbound HTTP requests with AWS SigV4 so callers can
authenticate to AppSync, API Gateway, Lambda function URLs, VPC Lattice and
other AWS services without implementing the signing protocol themselves:

```yaml
region: us-east-1
service_name: appsync
credentials:
  default_chain: {}
```

Credentials can be hardcoded, resolved from the AWS default credential chain,
or assumed via STS. The layer auto-selects between buffered and chunked
signing based on the body's reported size: small known-size bodies are hashed
in memory and signed in one shot; larger known-size bodies use
`STREAMING-AWS4-HMAC-SHA256-PAYLOAD` and re-frame the body on the wire as
per-chunk-signed segments without holding the full body in memory. Bodies
whose size can't be determined upfront are rejected — SigV4 needs the body
size up front in both modes.

Service-specific payload behaviour is built in: `vpc-lattice-svcs` treats the
body as an unsigned payload, `appsync` and `s3` add the `x-amz-content-sha256`
header, and all other services use the default. Signing must be the innermost
middleware in the Tower stack — any header or body modification after signing
invalidates the signature — and compression layers must run outside (before)
signing so the signature covers the compressed bytes.


