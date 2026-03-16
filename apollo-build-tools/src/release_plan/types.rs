//! Types for release planning

use crate::commits::BumpLevel;
use crate::workspace::{Commit, ExternalGitDep};
use colored::Colorize;
use semver::Version;
use serde::{Deserialize, Serialize};

/// A planned release for a single crate
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CrateRelease {
    /// Name of the crate
    pub name: String,
    /// Current version in Cargo.toml
    pub current_version: Version,
    /// New version to release
    pub new_version: Version,
    /// Type of version bump
    pub bump_type: BumpLevel,
    /// Why this crate is being released
    pub reason: ReleaseReason,
}

impl CrateRelease {
    /// Get the git tag for this release
    pub(crate) fn tag(&self) -> String {
        format!("{}@{}", self.name, self.new_version)
    }

    /// Get the actual version component that changed (by comparing versions)
    ///
    /// This differs from `bump_type` for pre-1.0 breaking changes:
    /// - `bump_type` is `Major` (semantic: breaking change)
    /// - `actual_bump()` returns `Minor` (what actually changed: 0.1.0 -> 0.2.0)
    pub(crate) fn actual_bump(&self) -> BumpLevel {
        if self.new_version.major > self.current_version.major {
            BumpLevel::Major
        } else if self.new_version.minor > self.current_version.minor {
            BumpLevel::Minor
        } else if self.new_version.patch > self.current_version.patch {
            BumpLevel::Patch
        } else {
            BumpLevel::None
        }
    }
}

/// Reason why a crate is being released
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) enum ReleaseReason {
    /// Has commits since last tag
    HasChanges {
        /// Commits that triggered this release
        commits: Vec<Commit>,
    },
    /// Has an unpinned dependency that is being released
    UnpinnedDependency {
        /// The dependency that triggered this release
        dependency: String,
    },
    /// First release (no previous tag)
    FirstRelease {
        /// Commits included in this first release
        commits: Vec<Commit>,
    },
    /// A pre-1.0 dependency got a minor bump, requiring this crate to release
    ///
    /// For pre-1.0 crates, minor bumps are semver-breaking (0.1 -> 0.2 breaks
    /// `"0.1"` requirements). Dependents must release with updated requirements
    /// so users can get the new dependency version.
    Pre1MinorDependency {
        /// The pre-1.0 dependency that got a minor bump
        dependency: String,
    },
}

impl ReleaseReason {
    /// Get a short description of the reason
    pub(crate) fn description(&self) -> String {
        match self {
            ReleaseReason::HasChanges { commits } => {
                let has_breaking = commits.iter().any(|c| c.breaking);
                let feat_count = commits
                    .iter()
                    .filter(|c| c.message.starts_with("feat"))
                    .count();
                let fix_count = commits
                    .iter()
                    .filter(|c| c.message.starts_with("fix"))
                    .count();

                if has_breaking {
                    "breaking changes".to_string()
                } else if feat_count > 0 {
                    format!("{} feature(s)", feat_count)
                } else if fix_count > 0 {
                    format!("{} fix(es)", fix_count)
                } else {
                    format!("{} commit(s)", commits.len())
                }
            }
            ReleaseReason::UnpinnedDependency { dependency } => {
                format!("dependency update ({})", dependency)
            }
            ReleaseReason::Pre1MinorDependency { dependency } => {
                format!("pre-1.0 minor bump ({})", dependency)
            }
            ReleaseReason::FirstRelease { commits } => {
                if commits.is_empty() {
                    "initial release".to_string()
                } else {
                    format!("initial release ({} commits)", commits.len())
                }
            }
        }
    }
}

/// Action to re-pin a dependency after release
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RepinAction {
    /// Crate containing the dependency to re-pin
    pub crate_name: String,
    /// Name of the dependency being re-pinned
    pub dependency: String,
    /// New tag to pin to
    pub new_tag: String,
}

/// A dependency that will be pinned to an already-published version
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DependencyPin {
    /// Crate that has the dependency
    pub crate_name: String,
    /// Name of the dependency being pinned
    pub dependency: String,
    /// Version to pin to
    pub version: semver::Version,
}

/// A pinned dependency that has unreleased changes
///
/// This warns the user that they might want to release the dependency first,
/// especially if the releasing crate depends on the new (unreleased) functionality.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StaleDependency {
    /// Crate that has the pinned dependency
    pub crate_name: String,
    /// Name of the dependency with unreleased changes
    pub dependency: String,
    /// Tag the dependency is currently pinned to
    pub pinned_tag: String,
    /// Number of commits since the pinned tag
    pub commits_since: usize,
}

/// An unpinned dependency that has never been published
///
/// This is a blocking issue: the release cannot proceed because the dependency
/// doesn't exist in the registry. The user must release the dependency first.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct UnpublishedDependency {
    /// Crate that has the unpublished dependency
    pub crate_name: String,
    /// Name of the dependency that hasn't been published
    pub dependency: String,
}

/// A complete release plan
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ReleasePlan {
    /// Primary crate being released (the one user requested)
    pub primary_crate: String,
    /// Primary crate's new version
    pub primary_version: Version,
    /// All crates to release, in topological order (dependencies first)
    pub releases: Vec<CrateRelease>,
    /// Crates that will have dependencies re-pinned but won't be released
    pub repin_only: Vec<RepinAction>,
    /// Dependencies that will be pinned to their already-published versions
    pub dependency_pins: Vec<DependencyPin>,
    /// Pinned dependencies with unreleased changes (potential issues)
    pub stale_deps: Vec<StaleDependency>,
    /// Unpinned dependencies that have never been published (blocking issue)
    pub unpublished_deps: Vec<UnpublishedDependency>,
    /// External git dependencies that must be published first
    pub external_deps: Vec<ExternalGitDep>,
    /// Whether the primary crate has changes since last release
    pub primary_has_changes: bool,
    /// Last release tag for the primary crate (if any)
    pub primary_last_tag: Option<String>,
}

impl ReleasePlan {
    /// Get the branch name for this release
    ///
    /// Format: `release/{primary_crate}@{version}`
    pub(crate) fn branch_name(&self) -> String {
        format!("release/{}@{}", self.primary_crate, self.primary_version)
    }

    /// Check if the release has unpublished dependencies
    ///
    /// Returns true if any crate being released depends on an internal crate
    /// that has never been published. This is a blocking issue.
    pub(crate) fn has_unpublished_deps(&self) -> bool {
        !self.unpublished_deps.is_empty()
    }

    /// Override the primary version and update all release versions accordingly
    ///
    /// This recalculates versions for all crates based on the new primary version.
    pub(crate) fn override_primary_version(&mut self, new_version: Version) {
        // Update primary version
        self.primary_version = new_version.clone();

        // Update all releases
        for release in &mut self.releases {
            if release.name == self.primary_crate {
                release.new_version = new_version.clone();
            } else {
                match &release.reason {
                    // For first releases, use the same version as primary
                    ReleaseReason::FirstRelease { .. } => {
                        release.new_version = new_version.clone();
                    }
                    // For dependency-only releases, use the same version as primary
                    ReleaseReason::UnpinnedDependency { .. }
                    | ReleaseReason::Pre1MinorDependency { .. } => {
                        release.new_version = new_version.clone();
                    }
                    // For crates with their own changes, keep their calculated version
                    ReleaseReason::HasChanges { .. } => {}
                }
            }
        }

        // Update repin actions with new tags
        for repin in &mut self.repin_only {
            if repin.dependency == self.primary_crate {
                repin.new_tag = format!("{}@{}", self.primary_crate, new_version);
            }
        }
    }

    /// Override a specific crate's version
    ///
    /// Updates the version for the named crate and adjusts related fields.
    pub(crate) fn override_crate_version(&mut self, crate_name: &str, new_version: Version) {
        // Update primary version if this is the primary crate
        if crate_name == self.primary_crate {
            self.primary_version = new_version.clone();
        }

        // Update the release entry
        for release in &mut self.releases {
            if release.name == crate_name {
                release.new_version = new_version.clone();
                break;
            }
        }

        // Update repin actions for this crate
        for repin in &mut self.repin_only {
            if repin.dependency == crate_name {
                repin.new_tag = format!("{}@{}", crate_name, new_version);
            }
        }
    }

    /// Print a human-readable representation of the release plan
    pub(crate) fn print(&self) {
        println!("{}", "Release Plan".bold().underline());
        println!();

        // Print unpublished dependencies (blocking issue)
        if !self.unpublished_deps.is_empty() {
            println!(
                "{}",
                "❌ Unpublished Dependencies (must release first):"
                    .red()
                    .bold()
            );
            println!();
            for dep in &self.unpublished_deps {
                println!(
                    "  {} depends on {} (never published)",
                    dep.crate_name.dimmed(),
                    dep.dependency.red().bold()
                );
            }
            println!();
            println!(
                "{}",
                "Release the dependencies listed above before proceeding.".dimmed()
            );
            println!();
        }

        // Print external dependencies that must be published first
        if !self.external_deps.is_empty() {
            println!(
                "{}",
                "⚠️  External Git Dependencies (publish first):"
                    .yellow()
                    .bold()
            );
            println!();
            for dep in &self.external_deps {
                let crates_display = if dep.crates.len() > 1 {
                    dep.crates.join(", ")
                } else {
                    dep.name.clone()
                };
                println!(
                    "  {} → {}",
                    crates_display.cyan(),
                    dep.publish_version().green()
                );
                println!("    git: {}", dep.git_url.dimmed());
                println!("    commit: {}", dep.short_commit().dimmed());
            }
            println!();
            println!(
                "{}",
                "Run `apollo-build-tools publish-external` for each before releasing.".dimmed()
            );
            println!();
        }

        // Print stale dependencies warning
        if !self.stale_deps.is_empty() {
            println!(
                "{}",
                "⚠️  Pinned Dependencies with Unreleased Changes:"
                    .yellow()
                    .bold()
            );
            println!();
            for stale in &self.stale_deps {
                println!(
                    "  {} → {} pinned to {} ({} commit(s) since)",
                    stale.crate_name.dimmed(),
                    stale.dependency.cyan(),
                    stale.pinned_tag.yellow(),
                    stale.commits_since
                );
            }
            println!();
            println!(
                "{}",
                "Consider releasing these dependencies first if you need their new changes."
                    .dimmed()
            );
            println!();
        }

        if self.releases.is_empty() {
            println!("No releases needed.");
            return;
        }

        // Print release items
        for (i, release) in self.releases.iter().enumerate() {
            let version_change = format!(
                "{} → {}",
                release.current_version.to_string().yellow(),
                release.new_version.to_string().green()
            );

            // Show the actual version component that changed (not the semantic bump_type)
            // For pre-1.0 breaking changes, bump_type is Major but actual bump is Minor
            let bump_str = match release.actual_bump() {
                BumpLevel::Major => "major".red(),
                BumpLevel::Minor => "minor".yellow(),
                BumpLevel::Patch => "patch".blue(),
                BumpLevel::None => "none".dimmed(),
            };

            let marker = if release.name == self.primary_crate {
                " ←".cyan().bold()
            } else {
                "".normal()
            };

            println!(
                "{}. {} {} ({}: {}){marker}",
                i + 1,
                release.name.bold(),
                version_change,
                bump_str,
                release.reason.description()
            );

            // Print commits if it has changes
            if let ReleaseReason::HasChanges { commits } = &release.reason {
                for commit in commits {
                    println!("   - {}", commit.message.dimmed());
                }
            }
        }

        println!();

        // Print re-pin actions if any
        if !self.repin_only.is_empty() {
            println!("{}", "Re-pin Only (no release):".bold().underline());
            for repin in &self.repin_only {
                println!(
                    "  {} → pin {} to {}",
                    repin.crate_name.dimmed(),
                    repin.dependency.cyan(),
                    repin.new_tag.green()
                );
            }
            println!();
        }

        // Print dependency pins (deps pinned to already-published versions)
        if !self.dependency_pins.is_empty() {
            println!(
                "{}",
                "Dependencies Pinned (already published):"
                    .bold()
                    .underline()
            );
            for pin in &self.dependency_pins {
                println!(
                    "  {} → {} v{}",
                    pin.crate_name.dimmed(),
                    pin.dependency.cyan(),
                    pin.version.to_string().green()
                );
            }
            println!();
        }

        // Print summary
        println!(
            "Total: {} crate(s) to release",
            self.releases.len().to_string().bold()
        );

        // Print branch name
        println!("Branch: {}", self.branch_name().cyan());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crate_release_tag() {
        let release = CrateRelease {
            name: "apollo-errors".to_string(),
            current_version: Version::new(0, 1, 0),
            new_version: Version::new(0, 2, 0),
            bump_type: BumpLevel::Minor,
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };
        assert_eq!(release.tag(), "apollo-errors@0.2.0");
    }

    #[test]
    fn test_actual_bump_major() {
        let release = CrateRelease {
            name: "test".to_string(),
            current_version: Version::new(1, 0, 0),
            new_version: Version::new(2, 0, 0),
            bump_type: BumpLevel::Major,
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };
        assert_eq!(release.actual_bump(), BumpLevel::Major);
    }

    #[test]
    fn test_actual_bump_minor() {
        let release = CrateRelease {
            name: "test".to_string(),
            current_version: Version::new(1, 0, 0),
            new_version: Version::new(1, 1, 0),
            bump_type: BumpLevel::Minor,
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };
        assert_eq!(release.actual_bump(), BumpLevel::Minor);
    }

    #[test]
    fn test_actual_bump_pre_1_0_breaking_change() {
        // Pre-1.0 breaking change: bump_type is Major but actual bump is Minor
        let release = CrateRelease {
            name: "test".to_string(),
            current_version: Version::new(0, 1, 0),
            new_version: Version::new(0, 2, 0),
            bump_type: BumpLevel::Major, // Semantic: breaking change
            reason: ReleaseReason::FirstRelease { commits: vec![] },
        };
        // Actual version component changed is minor (0.1 -> 0.2)
        assert_eq!(release.actual_bump(), BumpLevel::Minor);
    }

    #[test]
    fn test_release_plan_branch_name() {
        let plan = ReleasePlan {
            primary_crate: "apollo-errors".to_string(),
            primary_version: Version::new(0, 2, 0),
            releases: vec![],
            repin_only: vec![],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        assert_eq!(plan.branch_name(), "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_release_reason_description() {
        let first = ReleaseReason::FirstRelease { commits: vec![] };
        assert_eq!(first.description(), "initial release");

        let dep = ReleaseReason::UnpinnedDependency {
            dependency: "core".to_string(),
        };
        assert_eq!(dep.description(), "dependency update (core)");
    }

    #[test]
    fn test_override_primary_version_updates_first_releases() {
        let mut plan = ReleasePlan {
            primary_crate: "primary".to_string(),
            primary_version: Version::new(0, 0, 0),
            releases: vec![
                CrateRelease {
                    name: "dep-a".to_string(),
                    current_version: Version::new(0, 0, 0),
                    new_version: Version::new(0, 0, 0),
                    bump_type: BumpLevel::None,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
                CrateRelease {
                    name: "dep-b".to_string(),
                    current_version: Version::new(0, 0, 0),
                    new_version: Version::new(0, 0, 0),
                    bump_type: BumpLevel::None,
                    reason: ReleaseReason::UnpinnedDependency {
                        dependency: "dep-a".to_string(),
                    },
                },
                CrateRelease {
                    name: "primary".to_string(),
                    current_version: Version::new(0, 0, 0),
                    new_version: Version::new(0, 0, 0),
                    bump_type: BumpLevel::None,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
            ],
            repin_only: vec![],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        plan.override_primary_version(Version::new(0, 1, 0));

        // All crates should be updated to 0.1.0
        assert_eq!(plan.primary_version, Version::new(0, 1, 0));
        for release in &plan.releases {
            assert_eq!(
                release.new_version,
                Version::new(0, 1, 0),
                "Expected {} to have version 0.1.0",
                release.name
            );
        }
    }

    #[test]
    fn test_override_primary_version_preserves_has_changes_version() {
        let mut plan = ReleasePlan {
            primary_crate: "primary".to_string(),
            primary_version: Version::new(0, 0, 0),
            releases: vec![
                CrateRelease {
                    name: "dep-with-changes".to_string(),
                    current_version: Version::new(1, 0, 0),
                    new_version: Version::new(1, 1, 0),
                    bump_type: BumpLevel::Minor,
                    reason: ReleaseReason::HasChanges {
                        commits: vec![Commit::new("abc123", "feat: add feature", BumpLevel::Minor)],
                    },
                },
                CrateRelease {
                    name: "primary".to_string(),
                    current_version: Version::new(0, 0, 0),
                    new_version: Version::new(0, 0, 0),
                    bump_type: BumpLevel::None,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
            ],
            repin_only: vec![],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        plan.override_primary_version(Version::new(0, 1, 0));

        // Primary should be updated
        assert_eq!(plan.primary_version, Version::new(0, 1, 0));

        // Crate with HasChanges should keep its calculated version
        let dep = plan
            .releases
            .iter()
            .find(|r| r.name == "dep-with-changes")
            .unwrap();
        assert_eq!(dep.new_version, Version::new(1, 1, 0));

        // Primary should be updated
        let primary = plan.releases.iter().find(|r| r.name == "primary").unwrap();
        assert_eq!(primary.new_version, Version::new(0, 1, 0));
    }

    #[test]
    fn test_override_primary_version_updates_repin_actions() {
        let mut plan = ReleasePlan {
            primary_crate: "primary".to_string(),
            primary_version: Version::new(0, 0, 0),
            releases: vec![CrateRelease {
                name: "primary".to_string(),
                current_version: Version::new(0, 0, 0),
                new_version: Version::new(0, 0, 0),
                bump_type: BumpLevel::None,
                reason: ReleaseReason::FirstRelease { commits: vec![] },
            }],
            repin_only: vec![
                RepinAction {
                    crate_name: "consumer".to_string(),
                    dependency: "primary".to_string(),
                    new_tag: "primary@0.0.0".to_string(),
                },
                RepinAction {
                    crate_name: "other".to_string(),
                    dependency: "unrelated".to_string(),
                    new_tag: "unrelated@1.0.0".to_string(),
                },
            ],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        plan.override_primary_version(Version::new(0, 1, 0));

        // Repin for primary should be updated
        let primary_repin = plan
            .repin_only
            .iter()
            .find(|r| r.dependency == "primary")
            .unwrap();
        assert_eq!(primary_repin.new_tag, "primary@0.1.0");

        // Repin for unrelated should be unchanged
        let other_repin = plan
            .repin_only
            .iter()
            .find(|r| r.dependency == "unrelated")
            .unwrap();
        assert_eq!(other_repin.new_tag, "unrelated@1.0.0");
    }

    #[test]
    fn test_release_reason_description_commits_fallback() {
        // Test the fallback when commits don't start with feat/fix and aren't breaking
        let reason = ReleaseReason::HasChanges {
            commits: vec![
                Commit::new("abc", "chore: update deps", BumpLevel::None),
                Commit::new("def", "docs: update readme", BumpLevel::None),
            ],
        };

        assert_eq!(reason.description(), "2 commit(s)");
    }

    #[test]
    fn test_release_reason_description_breaking() {
        let reason = ReleaseReason::HasChanges {
            commits: vec![Commit::new(
                "abc",
                "feat!: breaking change",
                BumpLevel::Major,
            )],
        };

        assert_eq!(reason.description(), "breaking changes");
    }

    #[test]
    fn test_release_reason_description_features() {
        let reason = ReleaseReason::HasChanges {
            commits: vec![
                Commit::new("abc", "feat: add one", BumpLevel::Minor),
                Commit::new("def", "feat: add two", BumpLevel::Minor),
            ],
        };

        assert_eq!(reason.description(), "2 feature(s)");
    }

    #[test]
    fn test_release_reason_description_fixes() {
        let reason = ReleaseReason::HasChanges {
            commits: vec![Commit::new("abc", "fix: bug fix", BumpLevel::Patch)],
        };

        assert_eq!(reason.description(), "1 fix(es)");
    }

    #[test]
    fn test_release_plan_print_empty() {
        let plan = ReleasePlan {
            primary_crate: "test".to_string(),
            primary_version: Version::new(1, 0, 0),
            releases: vec![],
            repin_only: vec![],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        // Just verify it doesn't panic
        plan.print();
    }

    #[test]
    fn test_release_plan_print_with_releases() {
        let plan = ReleasePlan {
            primary_crate: "primary".to_string(),
            primary_version: Version::new(1, 0, 0),
            releases: vec![
                CrateRelease {
                    name: "dep".to_string(),
                    current_version: Version::new(0, 9, 0),
                    new_version: Version::new(1, 0, 0),
                    bump_type: BumpLevel::Major,
                    reason: ReleaseReason::HasChanges {
                        commits: vec![Commit::new("abc", "feat!: breaking", BumpLevel::Major)],
                    },
                },
                CrateRelease {
                    name: "primary".to_string(),
                    current_version: Version::new(0, 9, 0),
                    new_version: Version::new(1, 0, 0),
                    bump_type: BumpLevel::Major,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
            ],
            repin_only: vec![RepinAction {
                crate_name: "consumer".to_string(),
                dependency: "primary".to_string(),
                new_tag: "primary@1.0.0".to_string(),
            }],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        // Just verify it doesn't panic and exercises all branches
        plan.print();
    }

    #[test]
    fn test_release_plan_print_all_bump_types() {
        let plan = ReleasePlan {
            primary_crate: "primary".to_string(),
            primary_version: Version::new(1, 0, 0),
            releases: vec![
                CrateRelease {
                    name: "major-bump".to_string(),
                    current_version: Version::new(0, 9, 0),
                    new_version: Version::new(1, 0, 0),
                    bump_type: BumpLevel::Major,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
                CrateRelease {
                    name: "minor-bump".to_string(),
                    current_version: Version::new(1, 0, 0),
                    new_version: Version::new(1, 1, 0),
                    bump_type: BumpLevel::Minor,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
                CrateRelease {
                    name: "patch-bump".to_string(),
                    current_version: Version::new(1, 1, 0),
                    new_version: Version::new(1, 1, 1),
                    bump_type: BumpLevel::Patch,
                    reason: ReleaseReason::FirstRelease { commits: vec![] },
                },
                CrateRelease {
                    name: "primary".to_string(),
                    current_version: Version::new(0, 9, 0),
                    new_version: Version::new(1, 0, 0),
                    bump_type: BumpLevel::None,
                    reason: ReleaseReason::UnpinnedDependency {
                        dependency: "dep".to_string(),
                    },
                },
            ],
            repin_only: vec![],
            dependency_pins: vec![],
            stale_deps: vec![],
            unpublished_deps: vec![],
            external_deps: vec![],
            primary_has_changes: true,
            primary_last_tag: None,
        };

        // Just verify it doesn't panic
        plan.print();
    }
}
