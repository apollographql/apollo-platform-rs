//! Crates affected by a change to the root manifest's `[workspace.dependencies]`

use crate::services::Context;
use miette::{IntoDiagnostic, Result};
use std::collections::HashSet;

const ROOT_MANIFEST: &str = "Cargo.toml";

/// Find the workspace crates that inherit (`workspace = true`) a `[workspace.dependencies]`
/// entry that was added, removed or changed since `base_ref`.
///
/// Only normal and build dependencies count, including target-specific ones: dev-dependencies
/// can't affect a crate's public API. Returns a sorted list, empty when the root `Cargo.toml`
/// didn't change.
pub(crate) fn crates_inheriting_changed_dependencies(
    ctx: &Context,
    base_ref: &str,
) -> Result<Vec<String>> {
    if !ctx
        .git
        .changed_files(base_ref)?
        .iter()
        .any(|f| f == ROOT_MANIFEST)
    {
        return Ok(Vec::new());
    }

    let workspace_root = ctx.workspace_root();
    let base = workspace_dependencies(&ctx.git.show_file(base_ref, ROOT_MANIFEST)?)?;
    let head = workspace_dependencies(&ctx.fs.read(&workspace_root.join(ROOT_MANIFEST))?)?;
    let changed: HashSet<&String> = base
        .keys()
        .chain(head.keys())
        .filter(|name| base.get(*name) != head.get(*name))
        .collect();
    if changed.is_empty() {
        return Ok(Vec::new());
    }

    let mut crates = Vec::new();
    for (crate_name, crate_path) in ctx.metadata.crate_paths()? {
        let manifest = ctx
            .fs
            .read(&workspace_root.join(crate_path).join(ROOT_MANIFEST))?;
        if inherited_dependencies(&manifest)?
            .iter()
            .any(|name| changed.contains(name))
        {
            crates.push(crate_name);
        }
    }
    crates.sort();
    Ok(crates)
}

fn workspace_dependencies(manifest: &str) -> Result<toml::Table> {
    let manifest: toml::Table = toml::from_str(manifest).into_diagnostic()?;
    Ok(manifest
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|d| d.as_table())
        .cloned()
        .unwrap_or_default())
}

/// Names of the normal and build dependencies a crate manifest inherits from the workspace
fn inherited_dependencies(manifest: &str) -> Result<Vec<String>> {
    const TABLES: [&str; 2] = ["dependencies", "build-dependencies"];

    let manifest: toml::Table = toml::from_str(manifest).into_diagnostic()?;
    let targets = manifest
        .get("target")
        .and_then(|t| t.as_table())
        .into_iter()
        .flat_map(|targets| targets.values());
    let scopes = std::iter::once(&manifest).chain(targets.filter_map(|t| t.as_table()));

    Ok(scopes
        .flat_map(|scope| {
            TABLES
                .iter()
                .filter_map(|table| scope.get(*table)?.as_table())
        })
        .flat_map(|table| table.iter())
        .filter(|(_, spec)| spec.get("workspace").and_then(|w| w.as_bool()) == Some(true))
        .map(|(name, _)| name.clone())
        .collect())
}

/// Root manifests for tests of a PR that bumps the `http` workspace dependency
#[cfg(test)]
pub(crate) mod fixture {
    pub(crate) const BASE_ROOT_MANIFEST: &str = r#"
[workspace.dependencies]
http = "1"
serde = "1"
"#;

    pub(crate) const HTTP_BUMPED_ROOT_MANIFEST: &str = r#"
[workspace.dependencies]
http = "2"
serde = "1"
"#;

    /// A crate manifest that inherits `http` from the workspace
    pub(crate) const INHERITS_HTTP_MANIFEST: &str = "[dependencies]\nhttp = { workspace = true }\n";
}

#[cfg(test)]
mod tests {
    use super::fixture::*;
    use super::*;
    use crate::services::{
        CrateMeta, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps,
    };

    fn affected(changed_files: &[&str], head_root: &str) -> Vec<String> {
        let git = FakeGitOps::new()
            .with_changed_files(changed_files.iter().copied())
            .with_file_content("origin/main", "Cargo.toml", BASE_ROOT_MANIFEST);
        let fs = FakeFileOps::with_files([
            ("/test/workspace/Cargo.toml", head_root),
            (
                "/test/workspace/uses-http/Cargo.toml",
                INHERITS_HTTP_MANIFEST,
            ),
            (
                "/test/workspace/uses-serde/Cargo.toml",
                "[dependencies]\nserde.workspace = true\n",
            ),
            (
                "/test/workspace/dev-only/Cargo.toml",
                "[dev-dependencies]\nhttp = { workspace = true }\n",
            ),
            (
                "/test/workspace/targeted/Cargo.toml",
                "[target.'cfg(unix)'.dependencies]\nhttp = { workspace = true }\n",
            ),
        ]);
        let metadata = ["uses-http", "uses-serde", "dev-only", "targeted"]
            .into_iter()
            .fold(FakeMetadataOps::new(), |m, name| {
                m.with_crate(CrateMeta::library(name, name))
            });
        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );
        crates_inheriting_changed_dependencies(&ctx, "origin/main").unwrap()
    }

    #[test]
    fn bumped_workspace_dependency_affects_crates_inheriting_it() {
        let crates = affected(&["Cargo.toml", "Cargo.lock"], HTTP_BUMPED_ROOT_MANIFEST);
        assert_eq!(crates, ["targeted", "uses-http"]);
    }

    #[test]
    fn unchanged_workspace_dependencies_affect_no_crate() {
        let crates = affected(&["Cargo.toml"], BASE_ROOT_MANIFEST);
        assert!(crates.is_empty(), "{crates:?}");
    }

    #[test]
    fn root_manifest_not_changed_affects_no_crate() {
        let crates = affected(&["Cargo.lock"], HTTP_BUMPED_ROOT_MANIFEST);
        assert!(crates.is_empty(), "{crates:?}");
    }
}
