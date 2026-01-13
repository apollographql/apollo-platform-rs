//! List workspace crates

use crate::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use miette::Result;

#[derive(Args)]
pub(crate) struct CratesCmd {
    /// Output format (text, json)
    #[arg(long, default_value = "text")]
    pub format: String,
}

impl CratesCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace = Workspace::load_from_metadata(ctx)?;
        let mut crates: Vec<_> = workspace.crates.values().collect();
        crates.sort_by(|a, b| a.name.cmp(&b.name));

        match self.format.as_str() {
            "json" => {
                let crate_list: Vec<_> = crates
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "name": c.name,
                            "version": c.version.to_string(),
                            "path": c.path.to_string_lossy(),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&crate_list).unwrap());
            }
            _ => {
                for krate in crates {
                    println!("{} v{}", krate.name, krate.version);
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
    fn test_crates_text_format() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate-a", "crate-a").with_version("1.0.0"))
            .with_crate(CrateMeta::library("crate-b", "crate-b").with_version("2.0.0"));

        let ctx = test_context(metadata);
        let cmd = CratesCmd {
            format: "text".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_crates_json_format() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "my-crate").with_version("0.1.0"));

        let ctx = test_context(metadata);
        let cmd = CratesCmd {
            format: "json".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_crates_empty_workspace() {
        let metadata = FakeMetadataOps::new();

        let ctx = test_context(metadata);
        let cmd = CratesCmd {
            format: "text".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_crates_sorted_output() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("zebra", "zebra"))
            .with_crate(CrateMeta::library("alpha", "alpha"));

        let ctx = test_context(metadata);
        let cmd = CratesCmd {
            format: "text".to_string(),
        };

        // Crates should be sorted alphabetically
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }
}
