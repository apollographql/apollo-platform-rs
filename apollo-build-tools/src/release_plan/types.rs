//! Types for release planning

use crate::commits::BumpLevel;
use crate::workspace::Commit;
use colored::Colorize;
use semver::Version;
use serde::{Deserialize, Serialize};

/// A planned release for a single crate
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateRelease {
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
    pub fn tag(&self) -> String {
        format!("{}-v{}", self.name, self.new_version)
    }
}

/// Reason why a crate is being released
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ReleaseReason {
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
    FirstRelease,
}

impl ReleaseReason {
    /// Get a short description of the reason
    pub fn description(&self) -> String {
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
            ReleaseReason::FirstRelease => "initial release".to_string(),
        }
    }
}

/// Action to re-pin a dependency after release
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepinAction {
    /// Crate containing the dependency to re-pin
    pub crate_name: String,
    /// Name of the dependency being re-pinned
    pub dependency: String,
    /// New tag to pin to
    pub new_tag: String,
}

/// A complete release plan
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleasePlan {
    /// Primary crate being released (the one user requested)
    pub primary_crate: String,
    /// Primary crate's new version
    pub primary_version: Version,
    /// All crates to release, in topological order (dependencies first)
    pub releases: Vec<CrateRelease>,
    /// Crates that will have dependencies re-pinned but won't be released
    pub repin_only: Vec<RepinAction>,
}

impl ReleasePlan {
    /// Get the branch name for this release
    ///
    /// Format: `release/{primary_crate}-v{version}`
    pub fn branch_name(&self) -> String {
        format!("release/{}-v{}", self.primary_crate, self.primary_version)
    }

    /// Override the primary version and update all release versions accordingly
    ///
    /// This recalculates versions for all crates based on the new primary version.
    pub fn override_primary_version(&mut self, new_version: Version) {
        // Update primary version
        self.primary_version = new_version.clone();

        // Update all releases
        for release in &mut self.releases {
            if release.name == self.primary_crate {
                release.new_version = new_version.clone();
            } else {
                match &release.reason {
                    // For first releases, use the same version as primary
                    ReleaseReason::FirstRelease => {
                        release.new_version = new_version.clone();
                    }
                    // For dependency-only releases, use the same version as primary
                    ReleaseReason::UnpinnedDependency { .. } => {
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
                repin.new_tag = format!("{}-v{}", self.primary_crate, new_version);
            }
        }
    }

    /// Print a human-readable representation of the release plan
    pub fn print(&self) {
        println!("{}", "Release Plan".bold().underline());
        println!();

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

            let bump_str = match release.bump_type {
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
            reason: ReleaseReason::FirstRelease,
        };
        assert_eq!(release.tag(), "apollo-errors-v0.2.0");
    }

    #[test]
    fn test_release_plan_branch_name() {
        let plan = ReleasePlan {
            primary_crate: "apollo-errors".to_string(),
            primary_version: Version::new(0, 2, 0),
            releases: vec![],
            repin_only: vec![],
        };

        assert_eq!(plan.branch_name(), "release/apollo-errors-v0.2.0");
    }

    #[test]
    fn test_release_reason_description() {
        let first = ReleaseReason::FirstRelease;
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
                    reason: ReleaseReason::FirstRelease,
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
                    reason: ReleaseReason::FirstRelease,
                },
            ],
            repin_only: vec![],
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
}
