//! List pending changesets

use crate::changelog_rollup::ChangelogCollector;
use crate::services::Context;
use crate::support::interactive;
use crate::workspace::Workspace;
use clap::Args;
use miette::{Result, bail};

#[derive(Args)]
pub(crate) struct ListCmd {
    /// Name of the crate (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,
}

impl ListCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => {
                    bail!("No crate specified. Usage: changeset list <CRATE>");
                }
            },
        };

        // Validate crate exists and get its path
        let workspace = Workspace::load_from_metadata(ctx)?;
        let crate_info = workspace
            .get_crate(&crate_name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;
        let full_crate_path = workspace_root.join(&crate_info.path);

        let collector = ChangelogCollector::with_context(ctx);
        let entries = collector.collect(&full_crate_path, &*ctx.fs)?;

        if entries.is_empty() {
            println!("No pending changesets found.");
        } else {
            println!("Pending changesets ({}):\n", entries.len());
            for entry in entries {
                println!(
                    "  📄 {} ({})",
                    entry.file_path.file_name().unwrap().to_string_lossy(),
                    entry.change_type.section_title()
                );
                if let Some(ref pr) = entry.pr {
                    let authors = pr.authors.join(", ");
                    if let Some(pr_number) = pr.number {
                        println!("     PR #{} by {}", pr_number, authors);
                    } else {
                        let short_hash = &pr.commit_hash[..7.min(pr.commit_hash.len())];
                        println!("     commit {} by {}", short_hash, authors);
                    }
                    if pr.is_cherry_pick {
                        println!("     🍒 Cherry-picked");
                    }
                } else {
                    println!("     (uncommitted)");
                }
                println!();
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
    fn test_list_no_changesets() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));
        let fs = FakeFileOps::new();

        let ctx = test_context(metadata, fs);
        let cmd = ListCmd {
            crate_name: Some("my-crate".to_string()),
        };

        // Should succeed even with no changesets
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_list_crate_not_found() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("other-crate", "other-crate"));
        let fs = FakeFileOps::new();

        let ctx = test_context(metadata, fs);
        let cmd = ListCmd {
            crate_name: Some("nonexistent-crate".to_string()),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("not found"));
    }

    #[test]
    fn test_list_with_changesets() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("my-crate", "my-crate"));

        // Create a changeset file in the fake filesystem
        let changeset_content = "---\ntype: feat\ndescription: add feature\n---\n\nDetails";
        let fs = FakeFileOps::with_files([(
            "/test/workspace/my-crate/changesets/feature.md",
            changeset_content,
        )]);

        let ctx = test_context(metadata, fs);
        let cmd = ListCmd {
            crate_name: Some("my-crate".to_string()),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }
}
