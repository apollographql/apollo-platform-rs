//! Validators for [`std::path::PathBuf`] configuration fields.

use std::path::PathBuf;

use crate::ErrorCollector;

/// Validates that a path exists and is a regular file (not a directory or special device).
///
/// ```
/// use apollo_configuration::configuration;
/// use apollo_configuration::types::is_file;
///
/// #[configuration]
/// struct TlsConfig {
///     #[config(required, validate = is_file)]
///     certificate: std::path::PathBuf,
/// }
/// ```
pub fn is_file(path: &PathBuf, mut errors: ErrorCollector<'_>) {
    match std::fs::metadata(path) {
        Err(err) => {
            errors.report_simple(format!("'{}' is not accessible: {err}", path.display()));
        }
        Ok(meta) if !meta.is_file() => {
            errors.report_simple(format!("'{}' is not a file", path.display()));
        }
        Ok(_) => {}
    }
}

/// Validates that a path exists and is a directory.
///
/// ```
/// use apollo_configuration::configuration;
/// use apollo_configuration::types::is_dir;
///
/// #[configuration]
/// struct Config {
///     #[config(required, validate = is_dir)]
///     config_dir: std::path::PathBuf,
/// }
/// ```
pub fn is_dir(path: &PathBuf, mut errors: ErrorCollector<'_>) {
    match std::fs::metadata(path) {
        Err(err) => {
            errors.report_simple(format!("'{}' is not accessible: {err}", path.display()));
        }
        Ok(meta) if !meta.is_dir() => {
            errors.report_simple(format!("'{}' is not a directory", path.display()));
        }
        Ok(_) => {}
    }
}

/// Validates that a file is non-empty (has at least one byte).
///
/// Combine with [`is_file`] to also assert the path is a regular file:
///
/// ```
/// use apollo_configuration::{all, configuration};
/// use apollo_configuration::types::{is_file, non_empty};
///
/// #[configuration]
/// struct Config {
///     #[config(required, validate = all!(is_file, non_empty))]
///     certificate: std::path::PathBuf,
/// }
/// ```
pub fn non_empty(path: &PathBuf, mut errors: ErrorCollector<'_>) {
    match std::fs::metadata(path) {
        Err(err) => {
            errors.report_simple(format!("'{}' is not accessible: {err}", path.display()));
        }
        Ok(meta) if meta.len() == 0 => {
            errors.report_simple(format!("'{}' must not be empty", path.display()));
        }
        Ok(_) => {}
    }
}

/// Returns a validator that checks a path has the given file extension.
///
/// Designed to be combined with other validators using [`all!`](crate::all):
///
/// ```
/// use apollo_configuration::{all, configuration};
/// use apollo_configuration::types::{has_extension, is_file};
///
/// #[configuration]
/// struct TlsConfig {
///     #[config(required, validate = all!(is_file, has_extension("pem")))]
///     certificate: std::path::PathBuf,
/// }
/// ```
pub fn has_extension(ext: &'static str) -> impl Fn(&PathBuf, ErrorCollector<'_>) {
    move |path, mut errors| {
        if path.extension().and_then(|e| e.to_str()) != Some(ext) {
            errors.report_simple(format!("'{}' must have a .{ext} extension", path.display()));
        }
    }
}
