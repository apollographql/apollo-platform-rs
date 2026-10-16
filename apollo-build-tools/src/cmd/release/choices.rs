//! The questions `release plan` and `release start` ask, and the flags that answer them
//!
//! [`Choices`] walks the questions in the same order whether the answers come
//! from a person at a terminal or from flags, so the same answers give the same
//! plan either way.

use crate::commits::BumpLevel;
use crate::release_plan::{
    ReleasePlan, ReleaseReason, create_release_plan_with_additions,
    expand_plan_for_version_override,
};
use crate::support::interactive::{
    Interactivity, MissingAnswers, RelatedCrate, YesArg, find_related_crates_with_changes,
};
use crate::version::bump_version;
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use semver::Version;
use std::collections::{HashSet, VecDeque};
use std::str::FromStr;

/// The flags that answer the questions `release plan` and `release start` ask.
#[derive(Args, Debug, Default, Clone)]
pub(crate) struct ChoiceArgs {
    /// Release the crate at this version instead of asking for each crate's bump
    #[arg(long, value_name = "X.Y.Z", conflicts_with = "bump")]
    pub version: Option<Version>,

    /// Bump a crate by LEVEL (patch, minor or major). Without CRATE=, the crate
    /// being released. Repeat for each crate
    #[arg(long, value_name = "[CRATE=]LEVEL")]
    pub bump: Vec<BumpAnswer>,

    /// Include a related crate that has unreleased changes. Repeat for each crate
    #[arg(long, value_name = "CRATE")]
    pub include: Vec<String>,

    /// Leave out a related crate, or a crate the release could otherwise skip.
    /// Repeat for each crate
    #[arg(long, value_name = "CRATE")]
    pub exclude: Vec<String>,

    #[command(flatten)]
    pub yes: YesArg,
}

/// One `--bump` value: `minor` for the crate being released, or `crate=minor`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BumpAnswer {
    crate_name: Option<String>,
    level: BumpLevel,
}

impl FromStr for BumpAnswer {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (crate_name, level) = match value.split_once('=') {
            Some((name, level)) => (Some(name.to_string()), level),
            None => (None, value),
        };
        let level = match level {
            "patch" => BumpLevel::Patch,
            "minor" => BumpLevel::Minor,
            "major" => BumpLevel::Major,
            _ => return Err(format!("expected patch, minor or major, found `{level}`")),
        };
        Ok(Self { crate_name, level })
    }
}

/// Which version bump a crate in the plan gets, as asked about one crate.
pub(crate) struct BumpQuestion {
    pub crate_name: String,
    pub current_version: Version,
    pub suggested: BumpLevel,
    pub primary: bool,
    pub skip: Skip,
}

/// Whether a crate can be left out of the release, and where the option is offered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Skip {
    /// The release needs this crate.
    No,
    /// A crate never released before: leaving it out is offered first, as the default.
    Default,
    /// An optional crate: leaving it out is offered after the bumps.
    Offered,
}

impl BumpQuestion {
    /// The answer pressing Enter gives: `None` leaves the crate out.
    pub(crate) fn default_answer(&self) -> Option<BumpLevel> {
        (self.skip != Skip::Default).then_some(self.suggested)
    }

    fn flags(&self) -> String {
        let bump = format!("--bump {}=<patch|minor|major>", self.crate_name);
        match self.skip {
            Skip::No => bump,
            Skip::Default | Skip::Offered => format!("{bump} or --exclude {}", self.crate_name),
        }
    }
}

/// Asks a person the questions flags didn't answer.
pub(crate) trait Ask {
    /// Which of `related` to include; each is offered selected.
    fn include(&mut self, related: &[RelatedCrate]) -> Result<Vec<String>>;

    /// The bump for one crate, or `None` to leave it out.
    fn bump(&mut self, question: &BumpQuestion) -> Result<Option<BumpLevel>>;

    /// Called after the answer for `answered` changed `plan`: `added` and
    /// `removed` are the crates that answer brought in or made unnecessary.
    fn plan_changed(
        &mut self,
        _plan: &ReleasePlan,
        _answered: &str,
        _added: &[String],
        _removed: &[String],
    ) -> Result<()> {
        Ok(())
    }
}

/// Answers each question from its flag, from the person at the terminal, from
/// its default under `--yes`, or records the flag it needed.
pub(crate) struct Choices<'a> {
    args: &'a ChoiceArgs,
    interactivity: Interactivity,
    ask: &'a mut dyn Ask,
    /// The flags each unanswered question needed, in the order asked.
    missing: Vec<String>,
    /// Crates whose `--exclude` was used, to reject one that matched nothing.
    excluded: HashSet<String>,
    /// Crates a bump was asked for, to reject a `--bump` for any other.
    asked: HashSet<String>,
}

impl<'a> Choices<'a> {
    pub(crate) fn new(
        args: &'a ChoiceArgs,
        interactivity: Interactivity,
        ask: &'a mut dyn Ask,
    ) -> Self {
        Self {
            args,
            interactivity,
            ask,
            missing: Vec::new(),
            excluded: HashSet::new(),
            asked: HashSet::new(),
        }
    }

    /// Decide which related crates join `primary`'s release and plan it.
    pub(crate) fn plan(&mut self, workspace: &Workspace, primary: &str) -> Result<ReleasePlan> {
        if self.args.exclude.iter().any(|name| name == primary) {
            bail!("--exclude {primary}: {primary} is the crate being released");
        }
        if let Some(both) = self
            .args
            .include
            .iter()
            .find(|n| self.args.exclude.contains(n))
        {
            bail!("{both} is passed to both --include and --exclude");
        }
        let related = find_related_crates_with_changes(workspace, primary);
        if let Some(unknown) = self
            .args
            .include
            .iter()
            .find(|name| !related.iter().any(|r| &r.name == *name))
        {
            let names: Vec<_> = related.iter().map(|r| r.name.as_str()).collect();
            bail!(
                "--include {unknown}: {unknown} isn't a related crate with unreleased changes. Related crates: {}",
                if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                }
            );
        }

        let mut additional = self.args.include.clone();
        let unanswered: Vec<RelatedCrate> = related
            .into_iter()
            .filter(|r| {
                if self.args.exclude.contains(&r.name) {
                    self.excluded.insert(r.name.clone());
                    return false;
                }
                !self.args.include.contains(&r.name)
            })
            .collect();
        if !unanswered.is_empty() {
            let chosen = match self.interactivity {
                Interactivity::Prompt => self.ask.include(&unanswered)?,
                Interactivity::AcceptDefaults => {
                    unanswered.iter().map(|r| r.name.clone()).collect()
                }
                Interactivity::FlagsOnly => {
                    self.missing.extend(
                        unanswered
                            .iter()
                            .map(|r| format!("--include {0} or --exclude {0}", r.name)),
                    );
                    unanswered.iter().map(|r| r.name.clone()).collect()
                }
            };
            additional.extend(chosen);
        }

        create_release_plan_with_additions(workspace, primary, &additional)
    }

    /// Set each crate's version in `plan`: `--version` for the crate being
    /// released, or a bump for every crate, which may add or drop crates.
    pub(crate) fn versions(&mut self, workspace: &Workspace, plan: &mut ReleasePlan) -> Result<()> {
        if let Some(version) = &self.args.version {
            plan.override_primary_version(version.clone());
            return Ok(());
        }

        // A bump can add crates that need asking about, or drop ones still queued.
        let mut pending: VecDeque<String> = plan.releases.iter().map(|r| r.name.clone()).collect();
        while let Some(crate_name) = pending.pop_front() {
            if !self.asked.insert(crate_name.clone()) {
                continue;
            }
            let question = question(plan, &crate_name);

            let Some(level) = self.answer(&question)? else {
                plan.releases.retain(|r| r.name != crate_name);
                continue;
            };

            let new_version = bump_version(&question.current_version, level);
            let (added, removed) =
                expand_plan_for_version_override(workspace, plan, &crate_name, new_version)?;
            pending.retain(|name| !removed.contains(name));
            pending.extend(added.iter().cloned());
            if self.interactivity.can_prompt() {
                self.ask.plan_changed(plan, &crate_name, &added, &removed)?;
            }
        }
        Ok(())
    }

    /// When the run can't ask, confirming needs `--yes`.
    pub(crate) fn require_confirmation(&mut self) {
        if self.interactivity == Interactivity::FlagsOnly {
            self.missing.push("--yes".to_string());
        }
    }

    /// Fail if a flag answered no question, or a question had no answer.
    pub(crate) fn finish(self) -> Result<()> {
        if let Some(name) = self
            .args
            .exclude
            .iter()
            .find(|n| !self.excluded.contains(*n))
        {
            bail!("--exclude {name}: {name} isn't a crate this release can leave out");
        }
        if let Some(bump) = self.args.bump.iter().find(|b| {
            b.crate_name
                .as_ref()
                .is_some_and(|name| !self.asked.contains(name))
        }) {
            let name = bump.crate_name.as_deref().unwrap_or_default();
            bail!("--bump {name}=…: {name} isn't in this release");
        }
        if self.missing.is_empty() {
            return Ok(());
        }
        // Every question recorded here, the confirmation included, has a default.
        Err(MissingAnswers {
            flags: self.missing,
            defaults: true,
        }
        .into())
    }

    fn answer(&mut self, question: &BumpQuestion) -> Result<Option<BumpLevel>> {
        let name = &question.crate_name;
        if self.args.exclude.contains(name) {
            if question.skip == Skip::No {
                bail!("--exclude {name}: the release can't leave {name} out");
            }
            self.excluded.insert(name.clone());
            return Ok(None);
        }
        let flagged = self.args.bump.iter().find(|b| match &b.crate_name {
            Some(crate_name) => crate_name == name,
            None => question.primary,
        });
        if let Some(bump) = flagged {
            return Ok(Some(bump.level));
        }
        match self.interactivity {
            Interactivity::Prompt => self.ask.bump(question),
            Interactivity::AcceptDefaults => Ok(question.default_answer()),
            Interactivity::FlagsOnly => {
                self.missing.push(question.flags());
                Ok(question.default_answer())
            }
        }
    }
}

fn question(plan: &ReleasePlan, crate_name: &str) -> BumpQuestion {
    let release = plan
        .releases
        .iter()
        .find(|r| r.name == crate_name)
        .expect("crate should be in releases");
    let primary = crate_name == plan.primary_crate;
    let skip = if primary || is_mandatory_reason(&release.reason) {
        Skip::No
    } else if matches!(release.reason, ReleaseReason::FirstRelease { .. }) {
        Skip::Default
    } else {
        Skip::Offered
    };
    BumpQuestion {
        crate_name: crate_name.to_string(),
        current_version: release.current_version.clone(),
        suggested: release.actual_bump(),
        primary,
        skip,
    }
}

/// Whether a release entry is a hard requirement rather than an optional inclusion
///
/// Crates pulled in as a prerequisite that must publish, or a dependent needed
/// for pre-1.0 semver compatibility, can't be skipped without leaving the
/// release in a broken/inconsistent state.
fn is_mandatory_reason(reason: &ReleaseReason) -> bool {
    matches!(
        reason,
        ReleaseReason::Pre1MinorDependency { .. } | ReleaseReason::UnpinnedDependency { .. }
    )
}

/// Asks with cliclack prompts and shows how each answer changed the plan.
pub(crate) struct TerminalAsk;

impl Ask for TerminalAsk {
    fn include(&mut self, related: &[RelatedCrate]) -> Result<Vec<String>> {
        let mut ms = cliclack::multiselect(format!(
            "Include related crates? ({} found with changes)",
            related.len()
        ));
        for rc in related {
            let commit_summary = if rc.commits.len() == 1 {
                format!("1 commit: {}", rc.commits[0])
            } else {
                format!("{} commits", rc.commits.len())
            };
            ms = ms.item(rc.name.clone(), &rc.name, commit_summary);
        }
        ms.initial_values(related.iter().map(|rc| rc.name.clone()).collect())
            .required(false)
            .interact()
            .into_diagnostic()
    }

    fn bump(&mut self, question: &BumpQuestion) -> Result<Option<BumpLevel>> {
        let prompt = if question.primary {
            format!("{} (primary)", question.crate_name)
        } else {
            question.crate_name.clone()
        };
        let mut selector = cliclack::select(prompt);
        if question.skip == Skip::Default {
            selector = selector.item(None, "Skip", "Don't release this crate");
        }
        for (level, label) in [
            (BumpLevel::Patch, "Patch"),
            (BumpLevel::Minor, "Minor"),
            (BumpLevel::Major, "Major"),
        ] {
            let new_version = bump_version(&question.current_version, level);
            let hint = format!("{} → {}", question.current_version, new_version);
            selector = selector.item(Some(level), label, hint);
        }
        if question.skip == Skip::Offered {
            selector = selector.item(None, "Skip", "Don't release this crate");
        }
        let selected = selector
            .initial_value(question.default_answer())
            .interact()
            .into_diagnostic()?;
        if selected.is_none() {
            cliclack::log::info(format!(
                "Skipped {} (removed from release)",
                question.crate_name
            ))
            .into_diagnostic()?;
        }
        Ok(selected)
    }

    fn plan_changed(
        &mut self,
        plan: &ReleasePlan,
        answered: &str,
        added: &[String],
        removed: &[String],
    ) -> Result<()> {
        if !removed.is_empty() {
            show_shrink_feedback(removed)?;
        }
        if !added.is_empty() {
            show_cascade_feedback(plan, added)?;
        }
        if answered == plan.primary_crate {
            show_remaining(plan)?;
        }
        Ok(())
    }
}

/// After the primary crate's answer, list the other crates in the release and why.
fn show_remaining(plan: &ReleasePlan) -> Result<()> {
    let remaining: Vec<_> = plan
        .releases
        .iter()
        .filter(|r| r.name != plan.primary_crate)
        .collect();
    if remaining.is_empty() {
        return Ok(());
    }

    eprintln!();
    cliclack::log::remark(format!(
        "Release includes {} additional crate(s):",
        remaining.len()
    ))
    .into_diagnostic()?;
    for release in &remaining {
        let reason = match &release.reason {
            ReleaseReason::HasChanges { commits } if commits.is_empty() => "has changes".into(),
            ReleaseReason::HasChanges { commits } => format!("{} commit(s)", commits.len()),
            ReleaseReason::FirstRelease { .. } => "first release".into(),
            ReleaseReason::UnpinnedDependency { dependency } => {
                format!("unpinned dep: {dependency}")
            }
            ReleaseReason::Pre1MinorDependency { dependency } => {
                format!("pre-1.0 cascade: {dependency}")
            }
        };
        eprintln!(
            "   • {} {} → {} ({})",
            release.name, release.current_version, release.new_version, reason
        );
    }
    eprintln!();
    Ok(())
}

/// Show feedback about crates added due to pre-1.0 minor cascade
fn show_cascade_feedback(plan: &ReleasePlan, crate_names: &[String]) -> Result<()> {
    eprintln!();
    cliclack::log::remark(format!(
        "Pre-1.0 minor bump cascades to {} additional crate(s):",
        crate_names.len()
    ))
    .into_diagnostic()?;

    for name in crate_names {
        if let Some(release) = plan.releases.iter().find(|r| &r.name == name) {
            let trigger = match &release.reason {
                ReleaseReason::Pre1MinorDependency { dependency } => dependency.as_str(),
                _ => "unknown",
            };
            eprintln!(
                "   • {} {} → {} (via {})",
                name, release.current_version, release.new_version, trigger
            );
        } else {
            eprintln!("   • {}", name);
        }
    }
    eprintln!();

    Ok(())
}

/// Show feedback about crates dropped because a downgraded bump no longer
/// requires them to release alongside their dependency
fn show_shrink_feedback(crate_names: &[String]) -> Result<()> {
    eprintln!();
    cliclack::log::remark(format!(
        "No longer required, removed from the release ({} crate(s)):",
        crate_names.len()
    ))
    .into_diagnostic()?;

    for name in crate_names {
        eprintln!("   • {}", name);
    }
    eprintln!();

    Ok(())
}

#[cfg(test)]
mod tests;
