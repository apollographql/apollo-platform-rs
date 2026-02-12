# Changelog

All notable changes to **apollo-opentelemetry-test** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### add assert_log_contains macro for substring matching ([#236](https://github.com/apollographql/apollo-platform-rs/pull/236)) by @BrynCooke

The new `assert_log_contains!` macro allows matching log messages by substring
rather than requiring exact matches. This is useful when log messages contain
dynamic content like timestamps or IDs but you want to verify a specific part
of the message.

#### add test utilities for OpenTelemetry with snapshot assertions ([#232](https://github.com/apollographql/apollo-platform-rs/pull/232)) by @BrynCooke

Provides `TelemetryContext` for capturing spans, metrics, and logs in isolated
test environments. Includes assertion macros (`assert_span!`, `assert_log!`,
`assert_metric!`) and snapshot testing support via insta.


