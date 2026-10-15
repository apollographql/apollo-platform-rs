//! A real git repository with a local origin, for tests that need git's own
//! branch, merge and tag behaviour

use crate::services::fake::FakeMetadataOps;
use crate::services::{Context, CrateMeta, RealFileOps, RealGitOps};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A temporary directory holding a bare `origin` and a `work` clone of it.
pub(super) struct TestRepo {
    root: PathBuf,
}

impl TestRepo {
    pub(super) fn new() -> Self {
        Self::with_trunk("main")
    }

    /// A repository whose default branch is `trunk`.
    pub(super) fn with_trunk(trunk: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "apollo-release-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let repo = Self { root };
        repo.git_in(
            &repo.root,
            &[
                "init",
                "--bare",
                &format!("--initial-branch={trunk}"),
                "origin",
            ],
        );
        repo.git_in(&repo.root, &["clone", "origin", "work"]);
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.com"),
            ("commit.gpgsign", "false"),
            ("tag.gpgsign", "false"),
        ] {
            repo.git(&["config", key, value]);
        }
        repo
    }

    pub(super) fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    pub(super) fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.work(), args)
    }

    /// Run git in `work`, returning whether it succeeded.
    pub(super) fn try_git(&self, args: &[&str]) -> bool {
        Command::new("git")
            .current_dir(self.work())
            .args(args)
            .output()
            .expect("run git")
            .status
            .success()
    }

    fn git_in(&self, directory: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(directory)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    pub(super) fn write(&self, path: &str, content: &str) {
        let path = self.work().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    /// Commit everything with `message` and return the commit's SHA.
    pub(super) fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// Squash-merge `branch` into the checked-out branch, as GitHub does.
    pub(super) fn squash_merge(&self, branch: &str, title: &str) {
        self.git(&["merge", "--squash", branch]);
        self.git(&["commit", "-m", title]);
    }

    pub(super) fn changesets_on_disk(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.work().join("core/changesets"))
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .filter(|name| name.ends_with(".md"))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// A context that drives real git and files in `work`, faking cargo,
    /// GitHub and crate metadata.
    pub(super) fn context(&self) -> Context {
        let mut ctx = Context::test()
            .with_workspace_root(self.work())
            .with_github_repo("test/repo");
        ctx.git = Box::new(RealGitOps::new(self.work()));
        ctx.fs = Box::new(RealFileOps);
        ctx.metadata =
            Box::new(FakeMetadataOps::new().with_crate(CrateMeta::library("core", "core")));
        ctx
    }
}

impl Drop for TestRepo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
