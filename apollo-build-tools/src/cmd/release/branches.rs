//! Deleting a release's branches, locally and on origin

use crate::services::Context;
use crate::support::refusal::Refusal;
use crate::support::release_settings::ReleaseSettings;
use miette::Result;

/// Refuse `branch` when it is under `branches.long_lived_prefix`, so no release
/// command deletes a long-lived line, even one named on the command line.
pub(super) fn refuse_long_lived(branch: &str, settings: &ReleaseSettings) -> Result<()> {
    let prefix = &settings.branches.long_lived_prefix;
    if branch.starts_with(prefix.as_str()) {
        return Err(Refusal::new(
            "long_lived_branch",
            format!("{branch} is a long-lived line, and release commands never delete one"),
            format!(
                "Branches under branches.long_lived_prefix (\"{prefix}\") are never deleted. Name a release branch, such as release/<name>."
            ),
        )
        .into());
    }
    Ok(())
}

/// Deletes each branch that exists locally or remotely, returning how many
/// were fully deleted and a description of any failures.
pub(super) fn delete_branches(
    ctx: &Context,
    branches_to_delete: &[(&String, &str)],
) -> Result<(usize, Vec<(String, String)>)> {
    let mut deleted = 0;
    let mut failures: Vec<(String, String)> = Vec::new();

    for (branch, description) in branches_to_delete {
        let local_exists = ctx.git.branch_exists(branch)?;
        let remote_exists = ctx.git.remote_branch_exists(branch)?;

        if !local_exists && !remote_exists {
            continue;
        }

        let errors = attempt_delete(ctx, branch, local_exists, remote_exists);
        if errors.is_empty() {
            deleted += 1;
        } else {
            failures.push((format!("{} ({})", branch, description), errors.join("; ")));
        }
    }

    Ok((deleted, failures))
}

/// Deletes a branch locally and/or remotely, returning a description of any
/// failures (e.g. a branch protection rule rejecting the remote delete)
/// instead of swallowing them.
pub(super) fn attempt_delete(
    ctx: &Context,
    branch: &str,
    local_exists: bool,
    remote_exists: bool,
) -> Vec<String> {
    let mut errors = Vec::new();

    if local_exists && let Err(e) = ctx.git.delete_branch(branch) {
        errors.push(format!("local: {}", e));
    }

    if remote_exists && let Err(e) = ctx.git.delete_remote_branch(branch, false) {
        errors.push(format!("remote: {}", e));
    }

    errors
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
    fn test_delete_branches_reports_mixed_outcomes() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_remote_branches(vec!["release/a", "release/b"])
            .with_protected_remote_branches(vec!["release/b"]);
        let ctx = test_context(git);

        let a = "release/a".to_string();
        let b = "release/b".to_string();
        let c = "release/c".to_string();

        let branches_to_delete: Vec<(&String, &str)> =
            vec![(&a, "branch a"), (&b, "branch b"), (&c, "branch c")];

        let (deleted, failures) = delete_branches(&ctx, &branches_to_delete).unwrap();

        // `a` deletes cleanly, `b` is rejected, `c` doesn't exist so it's skipped.
        assert_eq!(deleted, 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].0.contains("release/b"));
    }

    #[test]
    fn test_attempt_delete_reports_protected_local_branch() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_branches(vec!["release/my-crate@1.0.0"])
            .with_protected_local_branches(vec!["release/my-crate@1.0.0"]);
        let ctx = test_context(git);

        let errors = attempt_delete(&ctx, "release/my-crate@1.0.0", true, false);

        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("local:"));
    }

    #[test]
    fn test_attempt_delete_reports_protected_remote_branch() {
        let git = FakeGitOps::new()
            .with_current_branch("main")
            .with_remote_branches(vec!["release/my-crate@1.0.0"])
            .with_protected_remote_branches(vec!["release/my-crate@1.0.0"]);
        let ctx = test_context(git);

        let errors = attempt_delete(&ctx, "release/my-crate@1.0.0", false, true);

        assert_eq!(errors.len(), 1);
        assert!(errors[0].starts_with("remote:"));
    }
}
