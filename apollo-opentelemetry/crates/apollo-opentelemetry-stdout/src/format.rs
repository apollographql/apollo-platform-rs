//! Output format detection and configuration.

use std::io::IsTerminal;

/// Output format for stdout exporters.
#[derive(PartialEq, Eq, Default, Debug)]
pub enum OutputFormat {
    /// Detect format based on terminal: pretty if TTY, JSON otherwise.
    #[default]
    Auto,
    /// Human-readable colored output.
    Pretty,
    /// OTLP-compliant JSON (one object per line).
    Json,
}

impl OutputFormat {
    /// Resolve the actual format to use.
    ///
    /// For `Auto`, this checks if stdout is a TTY.
    pub fn resolve(self) -> ResolvedFormat {
        match self {
            OutputFormat::Auto => {
                if std::io::stdout().is_terminal() {
                    ResolvedFormat::Pretty
                } else {
                    ResolvedFormat::Json
                }
            }
            OutputFormat::Pretty => ResolvedFormat::Pretty,
            OutputFormat::Json => ResolvedFormat::Json,
        }
    }
}

/// Resolved output format after auto-detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedFormat {
    /// Human-readable colored output.
    Pretty,
    /// OTLP-compliant JSON.
    Json,
}

/// Check if ANSI color output should be used for stdout.
///
/// Returns false if:
/// - `NO_COLOR` environment variable is set (to any value)
/// - stdout is not a terminal
pub fn should_use_color_stdout() -> bool {
    std::env::var("NO_COLOR").is_err() && std::io::stdout().is_terminal()
}

/// Check if ANSI color output should be used for stderr.
///
/// Returns false if:
/// - `NO_COLOR` environment variable is set (to any value)
/// - stderr is not a terminal
pub fn should_use_color_stderr() -> bool {
    std::env::var("NO_COLOR").is_err() && std::io::stderr().is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_format_default_is_auto() {
        assert_eq!(OutputFormat::default(), OutputFormat::Auto);
    }

    #[test]
    fn pretty_resolves_to_pretty() {
        assert_eq!(OutputFormat::Pretty.resolve(), ResolvedFormat::Pretty);
    }

    #[test]
    fn json_resolves_to_json() {
        assert_eq!(OutputFormat::Json.resolve(), ResolvedFormat::Json);
    }
}
