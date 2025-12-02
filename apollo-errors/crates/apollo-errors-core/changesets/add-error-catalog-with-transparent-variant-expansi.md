---
type: feat
description: add error catalog with transparent variant expansion
---

Adds an `error_catalog()` function that returns all registered error types with their variants expanded. Transparent variants (which forward to other error types) are recursively resolved to show the actual error variants they represent.

New public types:
- `CatalogErrorEntry` - An error type entry with expanded variants
- `CatalogVariantEntry` - A flattened variant entry
- `RegularVariantMetadata` - Metadata for standard error variants
- `TransparentVariantMetadata` - Metadata for forwarding variants

The `VariantMetadata` type is now an enum distinguishing between regular and transparent variants.