# Changelog

All notable changes to **apollo-http-sigv4** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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


