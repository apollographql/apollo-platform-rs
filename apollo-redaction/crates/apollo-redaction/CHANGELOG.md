# Changelog

All notable changes to **apollo-redaction** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.0.1]

### ✨ Features

#### add additional redaction strategies ([#107](https://github.com/apollographql/apollo-platform-rs/pull/107)) by @BrynCooke

Adds new redaction strategies for common sensitive data patterns:

- `FullRedactor` - replaces entire value with asterisks (minimum 6)
- `PasswordRedactor` - fixed 8-asterisk output regardless of length
- `First4Redactor` - shows first 4 characters only
- `Last4Redactor` - shows last 4 characters only
- `CardRedactor` - redacts card numbers preserving format and last 4 digits
- `FixedRedactor<N>` - configurable version showing first N characters

#### Add redaction utility for sensitive data in error messages, debug logs, etc. ([#95](https://github.com/apollographql/apollo-platform-rs/pull/95)) by @goto-bus-stop


