---
type: feat
description: add additional redaction strategies
---

Adds new redaction strategies for common sensitive data patterns:

- `FullRedactor` - replaces entire value with asterisks (minimum 6)
- `PasswordRedactor` - fixed 8-asterisk output regardless of length
- `First4Redactor` - shows first 4 characters only
- `Last4Redactor` - shows last 4 characters only
- `CardRedactor` - redacts card numbers preserving format and last 4 digits
- `FixedRedactor<N>` - configurable version showing first N characters