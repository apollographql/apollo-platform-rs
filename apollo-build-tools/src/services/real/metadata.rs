//! Real implementation of metadata operations using cargo_metadata

use crate::services::{CrateMeta, InternalDep, MetadataOps};
use cargo_metadata::{DependencyKind, Metadata, MetadataCommand};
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

            crates.push(CrateMeta {
                name: package.name.to_string(),
                version: package.version.to_string(),
                path,
                is_proc_macro,
                is_binary,
                is_publishable,
                internal_deps,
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
