//! Show dependency graph

use crate::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use miette::Result;

#[derive(Args)]
pub(crate) struct DepsCmd {
    /// The crate to show dependencies for (or all if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Show reverse dependencies (dependents)
    #[arg(long)]
    pub reverse: bool,
}

impl DepsCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace = Workspace::load_from_metadata(ctx)?;

        if let Some(name) = &self.crate_name {
            let crate_info = workspace
                .get_crate(name)
                .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", name))?;

            if self.reverse {
                // Find crates that depend on this crate
                println!("Crates that depend on {}:", name);
                for dep_crate in workspace.crates.values() {
                    if dep_crate.internal_deps.contains_key(name) {
                        println!("  - {}", dep_crate.name);
                    }
                }
            } else {
                // Show this crate's dependencies
                println!("Dependencies of {}:", name);
                for (dep_name, state) in &crate_info.internal_deps {
                    let state_str = if state.is_unpinned() {
                        " (unpinned)"
                    } else {
                        ""
                    };
                    println!("  - {}{}", dep_name, state_str);
                }
            }
        } else {
            // Print all crates with their dependencies
            let mut crates: Vec<_> = workspace.crates.values().collect();
            crates.sort_by(|a, b| a.name.cmp(&b.name));

            for krate in crates {
                println!("{} v{}", krate.name, krate.version);
                for (dep_name, state) in &krate.internal_deps {
                    let state_str = if state.is_unpinned() {
                        " (unpinned)"
                    } else {
                        ""
                    };
                    println!("  - {}{}", dep_name, state_str);
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::CrateMeta;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_deps_all_crates() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate-a", "crate-a"))
            .with_crate(CrateMeta::library("crate-b", "crate-b").with_dep("crate-a"));

        let ctx = test_context(metadata);
        let cmd = DepsCmd {
            crate_name: None,
            reverse: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_deps_specific_crate() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate-a", "crate-a"))
            .with_crate(CrateMeta::library("crate-b", "crate-b").with_dep("crate-a"));

        let ctx = test_context(metadata);
        let cmd = DepsCmd {
            crate_name: Some("crate-b".to_string()),
            reverse: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_deps_reverse() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate-a", "crate-a"))
            .with_crate(CrateMeta::library("crate-b", "crate-b").with_dep("crate-a"));

        let ctx = test_context(metadata);
        let cmd = DepsCmd {
            crate_name: Some("crate-a".to_string()),
            reverse: true,
        };

        // Should show crate-b as a dependent of crate-a
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_deps_crate_not_found() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("existing", "existing"));

        let ctx = test_context(metadata);
        let cmd = DepsCmd {
            crate_name: Some("nonexistent".to_string()),
            reverse: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not found"));
    }

    #[test]
    fn test_deps_empty_workspace() {
        let metadata = FakeMetadataOps::new();

        let ctx = test_context(metadata);
        let cmd = DepsCmd {
            crate_name: None,
            reverse: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }
}
