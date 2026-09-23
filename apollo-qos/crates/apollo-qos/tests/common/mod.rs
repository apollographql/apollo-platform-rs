//! Helpers shared by this crate's integration tests.

/// Render a diagnostic without ANSI color codes and line wrapping for snapshots.
pub fn print_miette(diagnostic: &dyn miette::Diagnostic) -> String {
    struct Report<'a>(&'a dyn miette::Diagnostic);
    impl std::fmt::Display for Report<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            use miette::ReportHandler as _;
            miette::MietteHandlerOpts::new()
                .color(false)
                .wrap_lines(false)
                .build()
                .debug(self.0, f)
        }
    }
    Report(diagnostic).to_string()
}
