//! Validate licenses of publishable crates

use crate::services::Context;
use crate::support::config::{read_crates_io_license, read_crates_io_mit_crates};
use crate::support::license::validate_licenses;
use crate::workspace::Workspace;
use clap::Args;
use miette::Result;

/// Validate that every publishable crate carries a LICENSE file and the license
/// `.build-tools/config.toml` expects
///
/// Run in CI so a crate added without a LICENSE fails before a release is tagged.
#[derive(Args)]
pub(crate) struct LicensesCmd {}

impl LicensesCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();

        let Some(default_license) = read_crates_io_license(workspace_root, &*ctx.fs)? else {
            println!("No [crates_io] license in .build-tools/config.toml, nothing to check.");
            return Ok(());
        };
        let mit_crates = read_crates_io_mit_crates(workspace_root, &*ctx.fs)?;

        let workspace = Workspace::load_from_metadata(ctx)?;
        let mut names: Vec<&str> = workspace
            .crates
            .values()
            .filter(|c| c.is_publishable)
            .map(|c| c.name.as_str())
            .collect();
        names.sort_unstable();

        validate_licenses(
            &names,
            &workspace,
            workspace_root,
            &default_license,
            &mit_crates,
            &*ctx.fs,
        )?;

        println!(
            "All {} publishable crates have valid licenses.",
            names.len()
        );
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

    const CONFIG_TOML: &str = "version = 1\n[crates_io]\nlicense = \"Elastic-2.0\"\n";

    /// Files a workspace needs to pass the check, minus the crate LICENSE files.
    fn workspace_files() -> Vec<(&'static str, &'static str)> {
        vec![
            ("/test/workspace/.build-tools/config.toml", CONFIG_TOML),
            ("/test/workspace/LICENSE", "Elastic License 2.0 text"),
            (
                "/test/workspace/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            (
                "/test/workspace/crates/crate-a/Cargo.toml",
                "[package]\nname = \"crate-a\"\nlicense = { workspace = true }\n",
            ),
        ]
    }

    fn context(files: Vec<(&str, &str)>, metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::with_files(files),
            metadata,
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn passes_when_publishable_crate_has_license() {
        let mut files = workspace_files();
        files.push((
            "/test/workspace/crates/crate-a/LICENSE",
            "Elastic License 2.0 text",
        ));
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("crate-a", "crates/crate-a"));

        assert!(LicensesCmd {}.run(&context(files, metadata)).is_ok());
    }

    #[test]
    fn fails_when_publishable_crate_has_no_license() {
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("crate-a", "crates/crate-a"));

        let err = LicensesCmd {}
            .run(&context(workspace_files(), metadata))
            .unwrap_err()
            .to_string();
        assert!(err.contains("crates/crate-a/LICENSE"), "got: {err}");
    }

    #[test]
    fn ignores_crates_that_are_not_published() {
        let mut unpublished = CrateMeta::library("crate-b", "crates/crate-b");
        unpublished.is_publishable = false;

        let mut files = workspace_files();
        files.push((
            "/test/workspace/crates/crate-a/LICENSE",
            "Elastic License 2.0 text",
        ));
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate-a", "crates/crate-a"))
            .with_crate(unpublished);

        assert!(
            LicensesCmd {}.run(&context(files, metadata)).is_ok(),
            "a crate that is never published needs no LICENSE"
        );
    }

    #[test]
    fn skips_check_when_no_license_configured() {
        let files = vec![(
            "/test/workspace/Cargo.toml",
            "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
        )];
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("crate-a", "crates/crate-a"));

        assert!(
            LicensesCmd {}.run(&context(files, metadata)).is_ok(),
            "with no [crates_io] license in config.toml there is nothing to check"
        );
    }
}
