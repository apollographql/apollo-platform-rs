# Changelog

All notable changes to **apollo-qos** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### make the layers themselves cloneable ([#238](https://github.com/apollographql/apollo-platform-rs/pull/238)) by @goto-bus-stop

For use with `axum` routers, the *layer* structures must be `Clone`, not just the tower services. Now, `ConcurrencyLimitLayer` and `RateLimitLayer` implement `Clone`.

#### introduce quality-of-service layers ([#220](https://github.com/apollographql/apollo-platform-rs/pull/220)) by @goto-bus-stop

Introduce the apollo-qos crate, initially providing:

- `TimeoutLayer`, aborting long-running requests
- `ConcurrencyLimitLayer`, protecting your service against excessive overall request volume
- `RateLimitLayer`, preventing abusive request volumes by individual clients


