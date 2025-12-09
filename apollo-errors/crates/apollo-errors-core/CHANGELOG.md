# Changelog

All notable changes to **apollo-errors-core** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.0.1]

### ✨ Features

#### add error catalog with transparent variant expansion ([#99](https://github.com/apollographql/apollo-platform-rs/pull/99)) by @BrynCooke

Adds an `error_catalog()` function that returns all registered error types with their variants expanded. Transparent variants (which forward to other error types) are recursively resolved to show the actual error variants they represent.

New public types:

- `CatalogErrorEntry` - An error type entry with expanded variants
- `CatalogVariantEntry` - A flattened variant entry
- `RegularVariantMetadata` - Metadata for standard error variants
- `TransparentVariantMetadata` - Metadata for forwarding variants

The `VariantMetadata` type is now an enum distinguishing between regular and transparent variants.


