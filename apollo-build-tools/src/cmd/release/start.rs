//! Start a release
//!
//! Creates the main release branch and pushes it to origin. CI will then
//! automatically create the prep branch and open the PR.

use crate::cmd::release::choices::{ChoiceArgs, Choices, TerminalAsk};
use crate::cmd::release::names;
use crate::commits::BumpLevel;
use crate::policy;
use crate::release_plan::ReleasePlan;
use crate::services::{Context, GitOps};
use crate::support::config::{read_crates_io_license, read_crates_io_mit_crates};
use crate::support::interactive::{self, Interactivity, MissingAnswers};
use crate::support::license::validate_licenses;
use crate::support::release_settings::ReleaseSettings;
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use semver::Version;

/// Information about a release branch.
#[derive(Debug, Clone)]
pub(crate) struct ReleaseBranchInfo {
    /// The full branch name (e.g., `release/jolly-farmer`)
    pub branch_name: String,
}

impl ReleaseBranchInfo {
    /// Validates a `release/{slug}` branch name. Returns `None` if the name
    /// has a `-rc` or `-prep` suffix, or no `release/` prefix.
    pub(crate) fn parse(branch_name: &str) -> Option<Self> {
        let slug = branch_name.strip_prefix("release/")?;
        if slug.is_empty() || slug.ends_with("-rc") || slug.ends_with("-prep") {
            return None;
        }
        Some(Self {
            branch_name: branch_name.to_string(),
        })
    }

    /// Like [`Self::parse`], but strips a trailing `-rc` or `-prep` suffix first.
    pub(crate) fn from_any_branch(branch: &str) -> Option<Self> {
        Self::parse(Self::strip_rc_prep(branch))
    }

    fn strip_rc_prep(branch: &str) -> &str {
        branch
            .strip_suffix("-prep")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(branch)
    }

    /// The release's slug (e.g. `jolly-farmer`), which the release workflows take as input.
    pub(crate) fn slug(&self) -> &str {
        self.branch_name
            .strip_prefix("release/")
            .expect("parse checks the release/ prefix")
    }

    pub(crate) fn rc_branch_name(&self) -> String {
        format!("{}-rc", self.branch_name)
    }

    pub(crate) fn prep_branch_name(&self) -> String {
        format!("{}-prep", self.branch_name)
    }

    /// The branch the merge-back PR into main is opened from (e.g. `reconcile/jolly-farmer`).
    pub(crate) fn reconcile_branch_name(&self) -> String {
        self.branch_name.replacen("release/", "reconcile/", 1)
    }
}

/// The next RC number of `version`: one past the highest RC tagged for `primary_crate`, or
/// `prerelease.first` when it has none. `crates` are the workspace's crate names, so a tag
/// of another crate whose name ends with `primary_crate`'s isn't mistaken for its RC.
pub(crate) fn next_rc_number(
    primary_crate: &str,
    version: &Version,
    git: &dyn GitOps,
    settings: &ReleaseSettings,
    crates: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<u32> {
    let rc_glob = settings.tags.name(
        primary_crate,
        format!("{version}-{}.*", settings.prerelease.identifier),
    );
    let crates: Vec<String> = crates.into_iter().map(|c| c.as_ref().to_string()).collect();
    let highest = git
        .tags(&rc_glob)?
        .iter()
        .filter_map(|tag| settings.tags.version(primary_crate, tag, &crates))
        .filter_map(|tagged| Version::parse(tagged).ok())
        .filter(|tagged| Version::new(tagged.major, tagged.minor, tagged.patch) == *version)
        .filter_map(|tagged| settings.prerelease.number(&tagged))
        .max();
    Ok(highest.map_or(settings.prerelease.first, |number| number + 1))
}

/// Start a release
///
/// This creates the main release branch and pushes it to origin.
/// CI will automatically create the prep branch and open the PR.
#[derive(Args)]
pub(crate) struct StartCmd {
    /// Primary crate to release (asked for in a terminal if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Git ref to create the release from (default: the trunk, `main` unless configured)
    #[arg(long, value_name = "REF")]
    pub git_ref: Option<String>,

    /// Dry-run mode: create local branch but skip push
    #[arg(long)]
    pub dry_run: bool,

    /// Force release even if there are no changes since the last release
    #[arg(long)]
    pub force: bool,

    #[command(flatten)]
    pub choices: ChoiceArgs,
}

impl StartCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let release_branch = generate_unique_branch_name(ctx)?;
        policy::release_preflight(ctx, &release_branch)?;

        let interactivity = Interactivity::detect(ctx, self.choices.yes.yes);
        if interactivity.can_prompt() {
            self.run_interactive(ctx, release_branch)
        } else {
            self.run_non_interactive(ctx, interactivity, release_branch)
        }
    }

    /// Interactive release flow with beautiful CLI UI
    fn run_interactive(&self, ctx: &Context, release_branch: String) -> Result<()> {
        use cliclack::{intro, log, outro, outro_cancel, spinner};

        let interactivity = Interactivity::Prompt;
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => interactive::select_crate(interactivity, ctx.workspace_root(), &*ctx.fs)?,
        };

        // Show intro banner
        intro(format!("Release: {}", crate_name)).into_diagnostic()?;

        if self.dry_run {
            log::warning("[dry-run] No changes will be made").into_diagnostic()?;
        }

        // Fetch latest from origin with spinner
        let sp = spinner();
        sp.start("Fetching latest from origin...");
        ctx.git.fetch()?;
        sp.stop("Fetched latest refs");

        // Load workspace with spinner
        let sp = spinner();
        sp.start("Loading workspace...");
        let workspace = Workspace::load_from_metadata(ctx)?;
        let crate_count = workspace.crates.len();
        sp.stop(format!("Found {} crates", crate_count));

        let mut ask = TerminalAsk;
        let mut choices = Choices::new(&self.choices, interactivity, &mut ask);
        let plan = choices.plan(&workspace, &crate_name)?;

        let sp = spinner();
        sp.start("Analyzing changes...");
        // Validate that the crate has changes (unless --force is used)
        if !plan.primary_has_changes {
            sp.stop("No changes found");
            if self.force {
                log::warning(format!(
                    "Crate '{}' has no changes since last release ({}), but --force was specified",
                    crate_name,
                    plan.primary_last_tag.as_ref().unwrap()
                ))
                .into_diagnostic()?;
            } else {
                outro_cancel(format!(
                    "Crate '{}' has no changes since last release ({}). Use --force to release anyway.",
                    crate_name,
                    plan.primary_last_tag.as_ref().unwrap()
                ))
                .into_diagnostic()?;
                return Ok(());
            }
        }

        let commit_count: usize = plan
            .releases
            .iter()
            .map(|r| {
                workspace
                    .get_crate(&r.name)
                    .map(|c| c.commits_since_tag.len())
                    .unwrap_or(0)
            })
            .sum();
        sp.stop(format!(
            "Found {} commits across {} crates",
            commit_count,
            plan.releases.len()
        ));

        // Show commits for each crate
        for release in &plan.releases {
            if let Some(crate_info) = workspace.get_crate(&release.name) {
                let commits: Vec<_> = crate_info
                    .commits_since_tag
                    .iter()
                    .filter(|c| c.bump_type > BumpLevel::None)
                    .collect();
                if !commits.is_empty() {
                    println!();
                    println!("   {}:", release.name);
                    for commit in commits {
                        println!("      • {}", commit.message);
                    }
                }
            }
        }
        println!();

        // Check for unpublished dependencies (blocking issue)
        if plan.has_unpublished_deps() {
            log::error("Cannot proceed: unpublished dependencies detected").into_diagnostic()?;
            println!();
            for dep in &plan.unpublished_deps {
                println!(
                    "   {} depends on {} (never published)",
                    dep.crate_name, dep.dependency
                );
            }
            println!();
            let unique_deps: std::collections::HashSet<_> = plan
                .unpublished_deps
                .iter()
                .map(|d| &d.dependency)
                .collect();
            let dep_list: Vec<_> = unique_deps.into_iter().collect();
            outro_cancel(format!(
                "Release the following crate(s) first: {}",
                dep_list.into_iter().cloned().collect::<Vec<_>>().join(", ")
            ))
            .into_diagnostic()?;
            return Ok(());
        }

        // Check licenses (blocking issue)
        if let Err(err) = validate_plan_licenses(ctx, &workspace, &plan) {
            log::error(format!("{err}")).into_diagnostic()?;
            outro_cancel("Fix the licenses above before starting the release").into_diagnostic()?;
            return Ok(());
        }

        let mut plan = plan;
        choices.versions(&workspace, &mut plan)?;
        choices.finish()?;

        // Display final release plan
        log::info("Final Release Plan").into_diagnostic()?;
        self.print_plan_table(&plan);

        // Confirm before triggering
        let proceed = if self.dry_run {
            true // Skip confirmation in dry-run
        } else {
            interactivity.confirm("Proceed with release?", true)?
        };

        if !proceed {
            outro_cancel("Release cancelled").into_diagnostic()?;
            return Ok(());
        }

        let info = ReleaseBranchInfo::parse(&release_branch)
            .ok_or_else(|| miette::miette!("Generated invalid branch name: {}", release_branch))?;

        let releases_input = plan
            .releases
            .iter()
            .map(|r| format!("{}@{}", r.name, r.new_version))
            .collect::<Vec<_>>()
            .join(",");

        if self.dry_run {
            log::warning(format!(
                "[dry-run] Would trigger workflow to create branch '{}' from '{}'",
                release_branch,
                self.source_ref(ctx)?
            ))
            .into_diagnostic()?;
        } else {
            let sp = spinner();
            sp.start(format!(
                "Triggering release workflow for {}...",
                release_branch
            ));
            self.dispatch_prep(ctx, &info, &releases_input)?;
            sp.stop(format!(
                "Workflow triggered — branch {} will be created by CI",
                release_branch
            ));
        }

        // Show next steps
        log::step(format!("Branch: {}", release_branch)).into_diagnostic()?;
        log::step(format!("Prep:   {}", info.prep_branch_name())).into_diagnostic()?;

        let next_steps = format!(
            "Next steps:\n\
             │\n\
             │  1. Wait for CI to create the prep branch and PR\n\
             │  2. Review and approve the PR\n\
             │  3. Cherry-pick fixes if needed: git cherry-pick <commit> && git push\n\
             │  4. Create RC: apollo-build-tools release rc {}\n\
             │  5. Merge PR when ready to publish",
            release_branch
        );

        outro(next_steps).into_diagnostic()?;

        Ok(())
    }

    /// Release flow that takes every answer from flags, or their defaults under `--yes`
    pub(super) fn run_non_interactive(
        &self,
        ctx: &Context,
        interactivity: Interactivity,
        release_branch: String,
    ) -> Result<()> {
        let crate_name = self
            .crate_name
            .as_ref()
            .ok_or_else(|| MissingAnswers::required("<CRATE>"))?;

        // Fetch latest from origin
        ctx.git.fetch()?;

        // Load workspace
        let workspace = Workspace::load_from_metadata(ctx)?;

        let mut ask = TerminalAsk;
        let mut choices = Choices::new(&self.choices, interactivity, &mut ask);
        let plan = choices.plan(&workspace, crate_name)?;

        // Validate that the crate has changes (unless --force is used)
        if !plan.primary_has_changes && !self.force {
            bail!(
                "Crate '{}' has no changes since last release ({}). Use --force to release anyway.",
                crate_name,
                plan.primary_last_tag.as_ref().unwrap()
            );
        }

        // Check for unpublished dependencies (blocking issue)
        if plan.has_unpublished_deps() {
            let unique_deps: std::collections::HashSet<_> = plan
                .unpublished_deps
                .iter()
                .map(|d| &d.dependency)
                .collect();
            let dep_list: Vec<_> = unique_deps.into_iter().cloned().collect();
            bail!(
                "Cannot proceed: {} depends on unpublished crate(s): {}. Release them first.",
                crate_name,
                dep_list.join(", ")
            );
        }

        // Check licenses (blocking issue)
        validate_plan_licenses(ctx, &workspace, &plan)?;

        let mut plan = plan;
        choices.versions(&workspace, &mut plan)?;
        if !self.dry_run {
            choices.require_confirmation();
        }
        choices.finish()?;

        let releases_input = plan
            .releases
            .iter()
            .map(|r| format!("{}@{}", r.name, r.new_version))
            .collect::<Vec<_>>()
            .join(",");

        if self.dry_run {
            println!(
                "[dry-run] Would trigger workflow to create branch: {}",
                release_branch
            );
            println!("  Source: {}", self.source_ref(ctx)?);
        } else {
            let info = ReleaseBranchInfo::parse(&release_branch).ok_or_else(|| {
                miette::miette!("Generated invalid branch name: {}", release_branch)
            })?;
            self.dispatch_prep(ctx, &info, &releases_input)?;
            println!("Release workflow triggered: {}", release_branch);
        }

        Ok(())
    }

    /// Dispatch `release-prep.yml`, which creates the release branch from `--ref` and opens its
    /// prep PR.
    fn dispatch_prep(
        &self,
        ctx: &Context,
        info: &ReleaseBranchInfo,
        releases_input: &str,
    ) -> Result<()> {
        ctx.github.workflow_run(
            "release-prep.yml",
            &[
                ("release", info.slug()),
                ("releases", releases_input),
                ("ref", &self.source_ref(ctx)?),
            ],
        )
    }

    /// The ref the release branch is created from: `--git-ref`, or the trunk.
    fn source_ref(&self, ctx: &Context) -> Result<String> {
        match &self.git_ref {
            Some(git_ref) => Ok(git_ref.clone()),
            None => Ok(ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
                .branches
                .trunk),
        }
    }

    /// Print release plan as a formatted table with commits
    fn print_plan_table(&self, plan: &crate::release_plan::ReleasePlan) {
        use crate::release_plan::ReleaseReason;

        println!();

        for release in &plan.releases {
            let bump_str = match release.actual_bump() {
                BumpLevel::Major => "major",
                BumpLevel::Minor => "minor",
                BumpLevel::Patch => "patch",
                BumpLevel::None => "none",
            };
            let is_primary = release.name == plan.primary_crate;
            let marker = if is_primary { " ◀" } else { "" };

            // Crate header with version info
            println!(
                "   {} {} → {} ({}){}",
                release.name, release.current_version, release.new_version, bump_str, marker
            );

            // Show commits or reason
            match &release.reason {
                ReleaseReason::HasChanges { commits } | ReleaseReason::FirstRelease { commits } => {
                    if commits.is_empty() {
                        println!("      • initial release");
                    } else {
                        for commit in commits {
                            println!("      • {}", commit.message);
                        }
                    }
                }
                ReleaseReason::UnpinnedDependency { dependency } => {
                    println!("      • dependency update: {}", dependency);
                }
                ReleaseReason::Pre1MinorDependency { dependency } => {
                    println!("      • pre-1.0 minor bump: {}", dependency);
                }
            }
            println!();
        }

        println!();
    }
}

/// Check every crate in the plan carries the license `.build-tools/config.toml` expects.
///
/// Publishing rejects a crate whose LICENSE file or license field is wrong, so the
/// release is blocked here rather than after tags have been pushed.
fn validate_plan_licenses(ctx: &Context, workspace: &Workspace, plan: &ReleasePlan) -> Result<()> {
    let workspace_root = ctx.workspace_root();
    let Some(default_license) = read_crates_io_license(workspace_root, &*ctx.fs)? else {
        return Ok(());
    };
    let mit_crates = read_crates_io_mit_crates(workspace_root, &*ctx.fs)?;
    let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();

    validate_licenses(
        &names,
        workspace,
        workspace_root,
        &default_license,
        &mit_crates,
        &*ctx.fs,
    )
}

/// Generate a unique release branch name that doesn't yet exist on the remote.
fn generate_unique_branch_name(ctx: &Context) -> Result<String> {
    for _ in 0..20 {
        let name = names::generate();
        if !ctx.git.remote_branch_exists(&name)? {
            return Ok(name);
        }
    }
    bail!("Could not generate a unique release branch name after 20 attempts");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_plan::create_release_plan;
    use crate::services::CrateMeta;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::support::config::Config;
    use crate::workspace::fixtures;

    #[test]
    fn test_release_branch_info_parse_random_format() {
        let info = ReleaseBranchInfo::parse("release/jolly-farmer").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_release_branch_info_parse_with_dashes() {
        let info = ReleaseBranchInfo::parse("release/my-cool-branch").unwrap();
        assert_eq!(info.branch_name, "release/my-cool-branch");
    }

    #[test]
    fn test_release_branch_info_parse_invalid_rc_suffix() {
        assert!(ReleaseBranchInfo::parse("release/jolly-farmer-rc").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_prep_suffix() {
        assert!(ReleaseBranchInfo::parse("release/jolly-farmer-prep").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_prefix() {
        assert!(ReleaseBranchInfo::parse("feature/jolly-farmer").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_empty_slug() {
        assert!(ReleaseBranchInfo::parse("release/").is_none());
    }

    #[test]
    fn test_rc_branch_name() {
        let info = ReleaseBranchInfo::parse("release/jolly-farmer").unwrap();
        assert_eq!(info.rc_branch_name(), "release/jolly-farmer-rc");
    }

    #[test]
    fn test_prep_branch_name() {
        let info = ReleaseBranchInfo::parse("release/jolly-farmer").unwrap();
        assert_eq!(info.prep_branch_name(), "release/jolly-farmer-prep");
    }

    #[test]
    fn test_next_rc_number_no_existing_tags() {
        let version = Version::new(0, 2, 0);
        let git = FakeGitOps::new();

        let rc_num = next_rc_number(
            "apollo-errors",
            &version,
            &git,
            &ReleaseSettings::default(),
            ["apollo-errors"],
        )
        .unwrap();
        assert_eq!(rc_num, 1);
    }

    #[test]
    fn test_next_rc_number_with_existing_tags() {
        let version = Version::new(0, 2, 0);
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0-rc.1".to_string(),
            "apollo-errors@0.2.0-rc.2".to_string(),
            "apollo-errors@0.2.0-rc.3".to_string(),
        ]);

        let rc_num = next_rc_number(
            "apollo-errors",
            &version,
            &git,
            &ReleaseSettings::default(),
            ["apollo-errors"],
        )
        .unwrap();
        assert_eq!(rc_num, 4);
    }

    #[test]
    fn test_next_rc_number_ignores_other_crate_tags() {
        let version = Version::new(0, 2, 0);
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0-rc.1".to_string(),
            "other-crate@0.2.0-rc.5".to_string(),
            "apollo-errors@0.3.0-rc.10".to_string(),
        ]);

        let rc_num = next_rc_number(
            "apollo-errors",
            &version,
            &git,
            &ReleaseSettings::default(),
            ["apollo-errors", "other-crate"],
        )
        .unwrap();
        assert_eq!(rc_num, 2);
    }

    #[test]
    fn test_next_rc_number_under_a_version_first_template_keeps_its_own_crate() {
        let settings = Config::parse(indoc::indoc! {r#"
            version = 1

            [tags]
            template = "v{version}-{crate}"
        "#})
        .unwrap()
        .release_settings();
        let version = Version::new(0, 2, 0);
        let crates = ["crate", "my-crate"];

        // "my-crate"'s RC tag also fits the template for "crate", as "0.2.0-rc.1-my". With
        // the workspace's crate names, it isn't counted as one of "crate"'s RCs.
        let git = FakeGitOps::new().with_tags(["v0.2.0-rc.1-my-crate"]);
        assert_eq!(
            next_rc_number("crate", &version, &git, &settings, crates).unwrap(),
            1
        );
        assert_eq!(
            next_rc_number("my-crate", &version, &git, &settings, crates).unwrap(),
            2
        );
    }

    #[test]
    fn test_next_rc_number_follows_the_configured_tags_and_prerelease() {
        let settings = Config::parse(indoc::indoc! {r#"
            version = 1

            [tags]
            template = "v{version}-{crate}"

            [prerelease]
            identifier = "beta"
            first = 0
        "#})
        .unwrap()
        .release_settings();
        let version = Version::new(0, 2, 0);

        let none = FakeGitOps::new().with_tags(["apollo-errors@0.2.0-rc.4"]);
        assert_eq!(
            next_rc_number(
                "apollo-errors",
                &version,
                &none,
                &settings,
                ["apollo-errors"]
            )
            .unwrap(),
            0
        );

        let some = FakeGitOps::new().with_tags(["v0.2.0-beta.0-apollo-errors"]);
        assert_eq!(
            next_rc_number(
                "apollo-errors",
                &version,
                &some,
                &settings,
                ["apollo-errors"]
            )
            .unwrap(),
            1
        );
    }

    #[test]
    fn test_from_any_branch_base_branch() {
        let info = ReleaseBranchInfo::from_any_branch("release/jolly-farmer").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_any_branch_rc_suffix() {
        let info = ReleaseBranchInfo::from_any_branch("release/jolly-farmer-rc").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_any_branch_prep_suffix() {
        let info = ReleaseBranchInfo::from_any_branch("release/jolly-farmer-prep").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_any_branch_invalid() {
        assert!(ReleaseBranchInfo::from_any_branch("not-a-release-branch").is_none());
    }

    /// Context for the license gate, with `.build-tools/config.toml` expecting Elastic-2.0.
    fn license_context(files: Vec<(&str, &str)>) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::with_files(files),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    fn license_files() -> Vec<(&'static str, &'static str)> {
        vec![
            (
                "/test/workspace/.build-tools/config.toml",
                "version = 1\n[crates_io]\nlicense = \"Elastic-2.0\"\n",
            ),
            ("/test/workspace/LICENSE", "Elastic License 2.0 text"),
            (
                "/test/workspace/Cargo.toml",
                "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
            ),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nlicense = { workspace = true }\n",
            ),
        ]
    }

    #[test]
    fn test_validate_plan_licenses_passes_when_license_present() {
        let workspace = fixtures::single_crate_with_changes();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();
        let mut files = license_files();
        files.push((
            "/test/workspace/crates/my-crate/LICENSE",
            "Elastic License 2.0 text",
        ));

        let result = validate_plan_licenses(&license_context(files), &workspace, &plan);
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn test_validate_plan_licenses_fails_when_license_missing() {
        let workspace = fixtures::single_crate_with_changes();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        let err = validate_plan_licenses(&license_context(license_files()), &workspace, &plan)
            .unwrap_err()
            .to_string();
        assert!(err.contains("crates/my-crate/LICENSE"), "got: {err}");
    }

    #[test]
    fn test_validate_plan_licenses_skips_when_no_license_configured() {
        let workspace = fixtures::single_crate_with_changes();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();
        let files = vec![(
            "/test/workspace/Cargo.toml",
            "[workspace.package]\nlicense = \"Elastic-2.0\"\n",
        )];

        assert!(
            validate_plan_licenses(&license_context(files), &workspace, &plan).is_ok(),
            "with no [crates_io] license in config.toml there is nothing to check"
        );
    }

    fn start_cmd(crate_name: &str) -> StartCmd {
        StartCmd {
            crate_name: Some(crate_name.to_string()),
            git_ref: None,
            dry_run: true,
            force: true,
            choices: ChoiceArgs::default(),
        }
    }

    /// Context whose workspace holds a single crate at `crates/my-crate`.
    fn start_context(files: Vec<(&str, &str)>) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::with_files(files),
            FakeMetadataOps::new().with_crate(
                CrateMeta::library("my-crate", "crates/my-crate").with_version("0.1.0"),
            ),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_start_blocks_when_a_crate_has_no_license() {
        let err = start_cmd("my-crate")
            .run_non_interactive(
                &start_context(license_files()),
                Interactivity::AcceptDefaults,
                "release/jolly-farmer".into(),
            )
            .unwrap_err()
            .to_string();
        assert!(err.contains("crates/my-crate/LICENSE"), "got: {err}");
    }

    #[test]
    fn test_start_proceeds_when_licenses_are_valid() {
        let mut files = license_files();
        files.push((
            "/test/workspace/crates/my-crate/LICENSE",
            "Elastic License 2.0 text",
        ));

        let result = start_cmd("my-crate").run_non_interactive(
            &start_context(files),
            Interactivity::AcceptDefaults,
            "release/jolly-farmer".into(),
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn test_start_without_a_terminal_suggests_yes() {
        let mut files = license_files();
        files.push((
            "/test/workspace/crates/my-crate/LICENSE",
            "Elastic License 2.0 text",
        ));
        let cmd = StartCmd {
            dry_run: false,
            ..start_cmd("my-crate")
        };

        let error = cmd
            .run_non_interactive(
                &start_context(files),
                Interactivity::FlagsOnly,
                "release/jolly-farmer".into(),
            )
            .unwrap_err();

        let missing = error
            .downcast_ref::<MissingAnswers>()
            .expect("missing answers");
        assert_eq!(
            missing.flags,
            ["--bump my-crate=<patch|minor|major>", "--yes"]
        );
        assert_eq!(
            miette::Diagnostic::help(missing).unwrap().to_string(),
            "Or pass --yes to accept the answer each question suggests."
        );
    }
}
