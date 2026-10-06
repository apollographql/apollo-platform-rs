//! Real implementation of metadata operations using cargo_metadata

use crate::services::{CrateMeta, InternalDep, MetadataOps};
use cargo_metadata::{Dependency, DependencyKind, Metadata, MetadataCommand};
use miette::{IntoDiagnostic, Result};
use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::PathBuf;

/// Real implementation using cargo_metadata
pub(crate) struct RealMetadataOps {
    workspace_root: PathBuf,
}

impl RealMetadataOps {
    pub(crate) fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    fn load_metadata(&self) -> Result<Metadata> {
        MetadataCommand::new()
            .manifest_path(self.workspace_root.join("Cargo.toml"))
            .no_deps()
            .exec()
            .into_diagnostic()
    }
}

impl MetadataOps for RealMetadataOps {
    fn crate_paths(&self) -> Result<Vec<(String, PathBuf)>> {
        let metadata = self.load_metadata()?;
        let workspace_root = &metadata.workspace_root;

        let mut paths = Vec::new();
        for member_id in &metadata.workspace_members {
            if let Some(package) = metadata.packages.iter().find(|p| &p.id == member_id)
                && let Some(manifest_dir) = package.manifest_path.parent()
                && let Ok(rel_path) = manifest_dir.strip_prefix(workspace_root)
            {
                paths.push((package.name.to_string(), PathBuf::from(rel_path.as_str())));
            }
        }

        // Sort by path length descending for most-specific-first matching
        paths.sort_by_key(|(_, path)| Reverse(path.as_os_str().len()));
        Ok(paths)
    }

    fn proc_macro_crates(&self) -> Result<HashSet<String>> {
        let metadata = self.load_metadata()?;

        let proc_macros = metadata
            .workspace_members
            .iter()
            .filter_map(|member_id| {
                metadata
                    .packages
                    .iter()
                    .find(|p| &p.id == member_id)
                    .filter(|p| {
                        p.targets.iter().any(|t| {
                            t.kind
                                .iter()
                                .any(|k| matches!(k, cargo_metadata::TargetKind::ProcMacro))
                        })
                    })
                    .map(|p| p.name.to_string())
            })
            .collect();

        Ok(proc_macros)
    }

    fn all_crates(&self) -> Result<Vec<CrateMeta>> {
        let metadata = self.load_metadata()?;
        let workspace_root = metadata.workspace_root.as_std_path();

        // Get set of workspace member names for filtering dependencies
        let workspace_names: HashSet<String> = metadata
            .workspace_members
            .iter()
            .filter_map(|id| metadata.packages.iter().find(|p| &p.id == id))
            .map(|p| p.name.to_string())
            .collect();

        let mut crates = Vec::new();
        for member_id in &metadata.workspace_members {
            let Some(package) = metadata.packages.iter().find(|p| &p.id == member_id) else {
                continue;
            };

            let Some(manifest_dir) = package.manifest_path.parent() else {
                continue;
            };

            let path = manifest_dir
                .strip_prefix(workspace_root)
                .map(|p| PathBuf::from(p.as_str()))
                .unwrap_or_else(|_| manifest_dir.as_std_path().to_path_buf());

            let is_proc_macro = package.targets.iter().any(|t| {
                t.kind
                    .iter()
                    .any(|k| matches!(k, cargo_metadata::TargetKind::ProcMacro))
            });

            let is_binary = package.targets.iter().any(|t| {
                t.kind
                    .iter()
                    .any(|k| matches!(k, cargo_metadata::TargetKind::Bin))
            });

            // publish = false is represented as Some([]) in cargo_metadata
            let is_publishable = package.publish.as_deref() != Some(&[]);

            // Filter to internal dependencies only (exclude dev dependencies)
            let internal_deps: Vec<InternalDep> = package
                .dependencies
                .iter()
                .filter(|d| workspace_names.contains(&d.name))
                .filter(|d| d.kind != DependencyKind::Development)
                .map(|d| InternalDep {
                    name: d.name.clone(),
                    source: d.source.as_ref().map(|s| s.repr.clone()),
                })
                .collect();

            // `name` is the package a dependency resolves to, so a `package =` rename of this
            // crate still matches and another crate's dependency never does.
            let self_dependency_tables = package
                .dependencies
                .iter()
                .filter(|d| d.name == *package.name)
                .map(dependency_table)
                .collect();

            crates.push(CrateMeta {
                name: package.name.to_string(),
                version: package.version.to_string(),
                path,
                is_proc_macro,
                is_binary,
                is_publishable,
                internal_deps,
                self_dependency_tables,
            });
        }

        Ok(crates)
    }

    fn repository_url(&self) -> Result<Option<String>> {
        let metadata = self.load_metadata()?;

        // Try workspace.metadata.release.repository
        if let Some(workspace_meta) = metadata.workspace_metadata.get("release")
            && let Some(repo) = workspace_meta.get("repository")
            && let Some(repo_str) = repo.as_str()
        {
            return Ok(Some(repo_str.to_string()));
        }

        Ok(None)
    }
}

/// The manifest table a dependency is declared in, as written in `Cargo.toml`
fn dependency_table(dependency: &Dependency) -> String {
    let kind = match dependency.kind {
        DependencyKind::Development => "dev-dependencies",
        DependencyKind::Build => "build-dependencies",
        _ => "dependencies",
    };
    match &dependency.target {
        Some(platform) => format!("target.'{platform}'.{kind}"),
        None => kind.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads `tests/fixtures/workspace`, which covers each dependency source
    fn fixture() -> RealMetadataOps {
        RealMetadataOps::new(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace"),
        )
    }

    /// The tables in which a crate of `tests/fixtures/self-dependency` lists itself
    fn self_dependency_tables(name: &str) -> Vec<String> {
        RealMetadataOps::new(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/self-dependency"),
        )
        .all_crates()
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
        .self_dependency_tables
    }

    #[test]
    fn test_no_self_dependency_in_fixture_workspace() {
        let crates = fixture().all_crates().unwrap();
        assert!(crates.iter().all(|c| c.self_dependency_tables.is_empty()));
    }

    #[test]
    fn test_self_dependency_in_dev_table() {
        assert_eq!(
            self_dependency_tables("fixture-dev-self"),
            ["dev-dependencies"]
        );
    }

    #[test]
    fn test_self_dependency_in_target_table() {
        assert_eq!(
            self_dependency_tables("fixture-target-self"),
            ["target.'cfg(unix)'.dev-dependencies"]
        );
    }

    #[test]
    fn test_self_dependency_through_package_rename() {
        assert_eq!(
            self_dependency_tables("fixture-renamed-self"),
            ["build-dependencies"]
        );
    }

    #[test]
    fn test_dependency_on_another_crate_is_not_a_self_dependency() {
        // fixture-other depends on fixture-dev-self under the key `fixture-other`
        assert!(self_dependency_tables("fixture-other").is_empty());
    }

    #[test]
    fn test_crate_paths() {
        let mut paths = fixture().crate_paths().unwrap();
        paths.sort();
        assert_eq!(
            paths,
            [
                ("fixture-app".to_string(), PathBuf::from("app")),
                ("fixture-core".to_string(), PathBuf::from("core")),
                ("fixture-macros".to_string(), PathBuf::from("macros")),
                ("fixture-plugin".to_string(), PathBuf::from("plugin")),
            ]
        );
    }

    #[test]
    fn test_proc_macro_crates() {
        let proc_macros = fixture().proc_macro_crates().unwrap();
        assert_eq!(proc_macros, HashSet::from(["fixture-macros".to_string()]));
    }

    #[test]
    fn test_repository_url() {
        assert_eq!(
            fixture().repository_url().unwrap().as_deref(),
            Some("https://github.com/example/fixture")
        );
    }

    #[test]
    fn test_all_crates_internal_dep_sources() {
        let crates = fixture().all_crates().unwrap();
        let internal_deps = |name: &str| {
            let meta = crates.iter().find(|c| c.name == name).unwrap();
            let mut deps: Vec<_> = meta
                .internal_deps
                .iter()
                .map(|d| (d.name.as_str(), d.source.as_deref()))
                .collect();
            deps.sort_unstable();
            deps
        };

        assert_eq!(crates.len(), 4);
        assert_eq!(
            internal_deps("fixture-app"),
            [("fixture-core", None), ("fixture-macros", None)]
        );
        assert_eq!(
            internal_deps("fixture-macros"),
            [(
                "fixture-core",
                Some("registry+https://github.com/rust-lang/crates.io-index")
            )]
        );
        // Only workspace members are internal; the external git dep is filtered out
        assert_eq!(
            internal_deps("fixture-plugin"),
            [(
                "fixture-core",
                Some("git+https://github.com/example/fixture?tag=fixture-core@0.1.0")
            )]
        );
    }
}
