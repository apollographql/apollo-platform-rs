//! Preview changelog rollup

use crate::changelog_rollup::ChangelogRollup;
use crate::services::Context;
use crate::support::interactive;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub(crate) struct PreviewCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Version for the changelog header
    #[arg(long, default_value = "Unreleased")]
    pub version: String,
}

impl PreviewCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => {
                    bail!("No crate specified. Usage: changeset preview <CRATE>");
                }
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load_from_metadata(ctx)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let rollup = ChangelogRollup::new(ctx)?;
        let preview = rollup.preview(&full_crate_path, &self.version, &*ctx.fs)?;
        println!("{preview}");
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

    fn test_context(metadata: FakeMetadataOps, fs: FakeFileOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_preview_no_changesets() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let fs = FakeFileOps::new();

        let ctx = test_context(metadata, fs);
        let cmd = PreviewCmd {
            crate_name: Some("my-crate".to_string()),
            version: "1.0.0".to_string(),
        };

        // Should succeed with empty preview
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_preview_crate_not_found() {
        let metadata = FakeMetadataOps::new();
        let fs = FakeFileOps::new();

        let ctx = test_context(metadata, fs);
        let cmd = PreviewCmd {
            crate_name: Some("nonexistent".to_string()),
            version: "1.0.0".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not found"));
    }

    #[test]
    fn test_preview_with_changesets() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        let changeset = "---\ntype: feat\ndescription: new feature\n---\n";
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset,
        )]);

        let ctx = test_context(metadata, fs);
        let cmd = PreviewCmd {
            crate_name: Some("my-crate".to_string()),
            version: "2.0.0".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }
}
