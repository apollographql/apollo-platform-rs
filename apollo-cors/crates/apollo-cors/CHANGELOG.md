# Changelog

All notable changes to **apollo-cors** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0]

### 🐛 Bug Fixes

#### name injected CORS configuration sources in validation errors ([#539](https://github.com/apollographql/apollo-platform-rs/pull/539)) by @BrynCooke

CORS errors identify the environment variable or CLI flag that supplied an invalid override.
Errors involving YAML settings point to their document locations.



## [0.1.0]

### 💥 Breaking Changes

#### remove `HeaderName` and `Method` types in favour of shared types from `apollo-configuration` ([#325](https://github.com/apollographql/apollo-platform-rs/pull/325)) by @BrynCooke

`apollo_cors::HeaderName` and `apollo_cors::Method` are now reexports of `apollo_configuration::types::HeaderName` and `apollo_configuration::types::Method`.



## [0.0.1]

### ✨ Features

#### Introduce apollo-cors ([#117](https://github.com/apollographql/apollo-platform-rs/pull/117)) by @goto-bus-stop

Introduces configuration and a tower layer implementation for selectively allowing cross-origin requests.


