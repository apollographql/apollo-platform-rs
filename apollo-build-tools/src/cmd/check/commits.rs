//! Validate commits

use crate::commits::CommitValidator;
use crate::services::Context;
use clap::Args;
use miette::Result;

#[derive(Args)]
pub(crate) struct CommitsCmd {
    /// Base ref to compare against
    #[arg(long, default_value = "origin/main")]
    pub base: String,
}

impl CommitsCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let validator = CommitValidator::with_context(ctx);
        validator.validate_commits(&self.base)?;
        println!("All commits follow conventional commit format.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(git: FakeGitOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_commits_all_valid() {
        let git = FakeGitOps::new().with_log_commits(vec![
            ("abc123", "feat: add new feature"),
            ("def456", "fix: resolve bug"),
        ]);

        let ctx = test_context(git);
        let cmd = CommitsCmd {
            base: "origin/main".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commits_invalid_format() {
        let git = FakeGitOps::new().with_log_commits(vec![
            ("abc123", "feat: valid commit"),
            ("def456", "invalid commit message"),
        ]);

        let ctx = test_context(git);
        let cmd = CommitsCmd {
            base: "origin/main".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("conventional commit")
        );
    }

    #[test]
    fn test_commits_skip_merge_commits() {
        let git = FakeGitOps::new().with_log_commits(vec![
            ("abc123", "feat: valid commit"),
            ("def456", "Merge branch 'main' into feature"),
        ]);

        let ctx = test_context(git);
        let cmd = CommitsCmd {
            base: "origin/main".to_string(),
        };

        // Merge commits should be skipped
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commits_empty() {
        let git = FakeGitOps::new().with_log_commits(Vec::<(&str, &str)>::new());

        let ctx = test_context(git);
        let cmd = CommitsCmd {
            base: "origin/main".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_commits_breaking_change() {
        let git = FakeGitOps::new().with_log_commits(vec![("abc123", "feat!: breaking change")]);

        let ctx = test_context(git);
        let cmd = CommitsCmd {
            base: "origin/main".to_string(),
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }
}
