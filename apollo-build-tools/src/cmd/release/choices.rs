//! How `release start` shows its questions' effect on the plan

use miette::{IntoDiagnostic, Result};

/// Whether a release entry is a hard requirement rather than an optional inclusion
///
/// Crates pulled in as a prerequisite that must publish, or a dependent needed
/// for pre-1.0 semver compatibility, can't be skipped without leaving the
/// release in a broken/inconsistent state.
pub(super) fn is_mandatory_reason(reason: &crate::release_plan::ReleaseReason) -> bool {
    matches!(
        reason,
        crate::release_plan::ReleaseReason::Pre1MinorDependency { .. }
            | crate::release_plan::ReleaseReason::UnpinnedDependency { .. }
    )
}

/// Show feedback about crates added due to pre-1.0 minor cascade
pub(super) fn show_cascade_feedback(
    plan: &crate::release_plan::ReleasePlan,
    crate_names: &[String],
) -> Result<()> {
    use cliclack::log;

    println!();
    log::remark(format!(
        "Pre-1.0 minor bump cascades to {} additional crate(s):",
        crate_names.len()
    ))
    .into_diagnostic()?;

    for name in crate_names {
        if let Some(release) = plan.releases.iter().find(|r| &r.name == name) {
            let trigger = match &release.reason {
                crate::release_plan::ReleaseReason::Pre1MinorDependency { dependency } => {
                    dependency.as_str()
                }
                _ => "unknown",
            };
            println!(
                "   • {} {} → {} (via {})",
                name, release.current_version, release.new_version, trigger
            );
        } else {
            println!("   • {}", name);
        }
    }
    println!();

    Ok(())
}

/// Show feedback about crates dropped because a downgraded bump no longer
/// requires them to release alongside their dependency
pub(super) fn show_shrink_feedback(crate_names: &[String]) -> Result<()> {
    use cliclack::log;

    println!();
    log::remark(format!(
        "No longer required, removed from the release ({} crate(s)):",
        crate_names.len()
    ))
    .into_diagnostic()?;

    for name in crate_names {
        println!("   • {}", name);
    }
    println!();

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_mandatory_reason_pre1_cascade() {
        assert!(is_mandatory_reason(
            &crate::release_plan::ReleaseReason::Pre1MinorDependency {
                dependency: "dep".to_string(),
            }
        ));
    }

    #[test]
    fn test_is_mandatory_reason_unpinned_dependency() {
        assert!(is_mandatory_reason(
            &crate::release_plan::ReleaseReason::UnpinnedDependency {
                dependency: "dep".to_string(),
            }
        ));
    }

    #[test]
    fn test_is_mandatory_reason_has_changes_is_optional() {
        assert!(!is_mandatory_reason(
            &crate::release_plan::ReleaseReason::HasChanges { commits: vec![] }
        ));
    }

    #[test]
    fn test_is_mandatory_reason_first_release_is_optional() {
        assert!(!is_mandatory_reason(
            &crate::release_plan::ReleaseReason::FirstRelease { commits: vec![] }
        ));
    }

    #[test]
    fn test_show_shrink_feedback_does_not_error() {
        let result = show_shrink_feedback(&["crate-a".to_string(), "crate-b".to_string()]);
        assert!(result.is_ok());
    }
}
