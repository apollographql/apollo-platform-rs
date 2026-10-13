//! Reads a YAML document into the JSON value that configuration is validated against, with the
//! rules `serde_yaml` 0.9 applied, from the events `saphyr` parses.

use std::fmt;

use jsonschema::paths::Location;
use saphyr_parser::Marker;
use saphyr_parser::Parser;
use saphyr_parser::ScanError;
use saphyr_parser::Span;
use serde_json::Value;

mod builder;
mod scalar;
#[cfg(test)]
mod tests;

pub(crate) use builder::ValueBuilder;

/// Why a document cannot be read as a configuration value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ReadError {
    /// The document is not YAML this crate reads, such as one with a duplicate key.
    Yaml(YamlReadError),
    /// The value at this location is `.inf`, `-.inf` or `.nan`, which JSON cannot hold.
    NonFinite(Location),
    /// The mapping at this location has a key that is not a string.
    NonStringKey(Location),
}

/// A document that is not YAML this crate reads, with `serde_yaml`'s wording.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct YamlReadError {
    message: String,
    /// Where the problem is, in characters of the source. A problem with the whole document
    /// points at where it was found.
    span: Span,
}

impl YamlReadError {
    /// An error whose message names the line and column of `at`, as `serde_yaml` did, except at
    /// the very start of the document.
    fn located(message: impl fmt::Display, at: Marker, span: Span) -> Self {
        let message = if at.line() == 1 && at.col() == 0 {
            message.to_string()
        } else {
            format!("{message} at line {} column {}", at.line(), at.col() + 1)
        };
        Self { message, span }
    }

    /// An error whose message does not name a position.
    fn unlocated(message: impl fmt::Display, span: Span) -> Self {
        Self {
            message: message.to_string(),
            span,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn span(&self) -> Span {
        self.span
    }
}

impl fmt::Display for YamlReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<ScanError> for YamlReadError {
    fn from(error: ScanError) -> Self {
        let marker = *error.marker();
        Self::unlocated(error, Span::new(marker, marker))
    }
}

/// Reads `source` as a configuration value. An empty document, or one that is only `null`,
/// reads as an empty object.
#[allow(dead_code)]
pub(crate) fn read(source: &str) -> Result<Value, ReadError> {
    let mut builder = ValueBuilder::new(source);
    Parser::new_from_str(source)
        .load(&mut builder, true)
        .map_err(|error| ReadError::Yaml(error.into()))?;
    builder.finish()
}
