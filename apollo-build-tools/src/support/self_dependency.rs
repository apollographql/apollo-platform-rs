//! Policy that no workspace crate depends on itself

use crate::services::MetadataOps;
use miette::{Result, bail};

/// Check that no workspace crate lists itself in any of its dependency tables.
///
/// `cargo publish` drops a path-only self-dependency, but once release tooling rewrites the
/// entry to carry a version, cargo requires the version being published to already be on the
/// registry, and the release fails part way through. Release commands call this before they
/// change anything.
///
/// All violations are reported together.
pub(crate) fn validate_no_self_dependencies(metadata: &dyn MetadataOps) -> Result<()> {
    let problems: Vec<String> = metadata
        .all_crates()?
        .iter()
        .flat_map(|c| {
            c.self_dependency_tables
                .iter()
                .map(move |table| format!("  - crate {} lists itself in [{table}]", c.name))
        })
        .collect();

    if !problems.is_empty() {
        bail!(
            "self-dependency check failed:\n{}\n\
             A crate must not depend on itself. To turn on a feature for integration tests, \
             declare the test as a [[test]] target with `required-features`; for unit tests, \
             use `cfg(test)`.",
            problems.join("\n")
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::{CrateMeta, FakeMetadataOps};

    #[test]
    fn passes_when_no_crate_depends_on_itself() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate-a", "crates/crate-a"))
            .with_crate(CrateMeta::library("crate-b", "crates/crate-b").with_dep("crate-a"));

        assert!(validate_no_self_dependencies(&metadata).is_ok());
    }

    #[test]
    fn fails_naming_the_crate_the_table_and_the_fix() {
        let metadata = FakeMetadataOps::new().with_crate(
            CrateMeta::library("crate-a", "crates/crate-a")
                .with_self_dependency("target.'cfg(unix)'.dev-dependencies"),
        );

        let err = validate_no_self_dependencies(&metadata)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("crate crate-a lists itself in [target.'cfg(unix)'.dev-dependencies]"),
            "got: {err}"
        );
        assert!(err.contains("required-features"), "got: {err}");
        assert!(err.contains("cfg(test)"), "got: {err}");
    }

    #[test]
    fn reports_every_violation_together() {
        let metadata = FakeMetadataOps::new()
            .with_crate(
                CrateMeta::library("crate-a", "crates/crate-a")
                    .with_self_dependency("dev-dependencies"),
            )
            .with_crate(
                CrateMeta::library("crate-b", "crates/crate-b")
                    .with_self_dependency("build-dependencies"),
            );

        let err = validate_no_self_dependencies(&metadata)
            .unwrap_err()
            .to_string();
        assert!(err.contains("crate-a lists itself in [dev-dependencies]"));
        assert!(err.contains("crate-b lists itself in [build-dependencies]"));
    }
}
