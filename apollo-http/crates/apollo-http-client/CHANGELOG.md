# Changelog

All notable changes to **apollo-http-client** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### add apollo-http-client with hyper-based HTTP client and OTel metrics ([#343](https://github.com/apollographql/apollo-platform-rs/pull/343)) by @BrynCooke

Introduces `apollo-http-client`, a Tower `Service` for sending HTTP requests with
full OpenTelemetry instrumentation following the HTTP client semantic conventions.

Key capabilities:

- Supports HTTP/1.1, HTTP/2, TLS
- Connection pooling with configurable idle timeouts and keep-alive
- Spans and metrics according to OTel semantic convention, such as: `request.duration`, `open_connections`
- End-user configurability for optional OTel metrics and spans


