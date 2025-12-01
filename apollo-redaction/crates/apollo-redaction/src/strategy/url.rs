use crate::RedactionStrategy;
use std::fmt;

/// Redact URLs, removing the scheme, hostname, port, and auth information.
///
/// ```rust
/// use apollo_redaction::Redacted;
/// use apollo_redaction::strategy::UrlHostRedactor;
///
/// fn url(input: &str) -> String {
///     Redacted::<_, UrlHostRedactor>::new(input).to_string()
/// }
///
/// assert_eq!(url("https://example.com/api/secret"), "****/api/secret");
/// assert_eq!(url("https://example.com"), "****");
/// assert_eq!(url("postgres://user:pass@host/db"), "****/db");
/// ```
#[derive(Default, Clone)]
pub struct UrlHostRedactor;

impl<T: AsRef<str>> RedactionStrategy<T> for UrlHostRedactor {
    fn display(&self, value: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        redact_url(value.as_ref(), f)
    }
}

fn redact_url(url: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    // For URLs/connection strings, redact everything before the path, show path
    if let Some(pos) = url.find("://") {
        if let Some(slash_pos) = url[pos + 3..].find('/') {
            let path_start = pos + 3 + slash_pos;
            write!(f, "****{}", &url[path_start..])
        } else {
            write!(f, "****") // Just domain, no path
        }
    } else {
        write!(f, "[REDACTED: invalid URL]")
    }
}
