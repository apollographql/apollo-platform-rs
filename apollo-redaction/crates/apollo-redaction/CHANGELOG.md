# Changelog

All notable changes to **apollo-redaction** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0]

### ✨ Features

#### implement `FromStr` for `Redacted<T>` ([#365](https://github.com/apollographql/apollo-platform-rs/pull/365)) by @goto-bus-stop

`Redacted<T>` can now be parsed from a string if the underlying type `T` implements `FromStr`.



## [0.0.3]

### Fixes

#### prevent value leakage in deserialization error messages ([#223](https://github.com/apollographql/apollo-platform-rs/pull/223)) by @BrynCooke

When deserializing a `Redacted<T>` value fails, the error message now only states `failed to parse 'X'`. This ensures no leakage of sensitive data in error messages.



## [0.0.1]

Initial release
