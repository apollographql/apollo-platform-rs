//! The check `release start` and `release ship` make before they change anything

use super::api::{ADMINISTRATION_READ, Api, Read, repo};
use super::check::check;
use super::file::{MergeMethod, RepositoryFile, release_contract};
use super::report::DriftKind;
use crate::services::Context;
use crate::support::config::CONFIG_FILE;
use miette::{Diagnostic, Result, bail};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use thiserror::Error;

/// The repository allows merges that would put commit subjects no check
/// validated into release planning. The release commands exit 2 on it.
#[derive(Debug, Error, Diagnostic)]
#[error("The repository's merge settings don't match what releases need:\n{}", .0.join("\n"))]
#[diagnostic(
    code(policy_drift),
    help(
        "Fix these in the repository's settings, or have an admin run `apollo-build-tools policy apply`."
    )
)]
pub(crate) struct PolicyDrift(Vec<String>);

/// What the preflight found.
#[derive(Debug, Default, PartialEq)]
struct Findings {
    /// Merge settings releases can't work with.
    refusals: Vec<String>,
    warnings: Vec<String>,
}

/// Check the merge settings releases depend on, as `policy check --partial-ok`
/// sees them with the caller's token, and print a warning for anything else
/// that differs from `config.toml`'s `[policy]` section or can't be read.
/// Without that section, it only warns. `release_branch` is the branch the
/// release uses, which needn't exist yet.
///
/// # Errors
///
/// [`PolicyDrift`] when the trunk or `release_branch` allows a merge other
/// than a squash with the PR title, and an error when GitHub or the file
/// can't be read.
pub(crate) fn release_preflight(ctx: &Context, release_branch: &str) -> Result<()> {
    let findings = preflight_findings(ctx, release_branch)?;
    for warning in &findings.warnings {
        eprintln!("warning: {warning}");
    }
    if !findings.refusals.is_empty() {
        return Err(PolicyDrift(findings.refusals).into());
    }
    Ok(())
}

fn preflight_findings(ctx: &Context, release_branch: &str) -> Result<Findings> {
    let Some(file) = RepositoryFile::load_declared(ctx.workspace_root(), ctx.fs.as_ref())? else {
        let missing = if ctx.fs.exists(&ctx.workspace_root().join(CONFIG_FILE)) {
            format!("{CONFIG_FILE} has no [policy] section")
        } else {
            format!("{CONFIG_FILE} not found")
        };
        return Ok(Findings {
            warnings: vec![format!(
                "{missing}, so the repository's merge settings weren't checked"
            )],
            ..Findings::default()
        });
    };
    findings(
        &file,
        &Api::new(ctx.github.as_ref(), repo(ctx)),
        release_branch,
    )
}

fn findings(file: &RepositoryFile, api: &Api, release_branch: &str) -> Result<Findings> {
    let mut findings = Findings::default();
    let Read::Found(repository) = api.repo("")? else {
        bail!("Can't read the repository: check the token and the repository name");
    };
    let contract = release_contract();
    for (key, want) in &contract {
        match repository.get(*key) {
            None => findings.warnings.push(format!(
                "can't read setting {key} (needs {ADMINISTRATION_READ}); the scheduled policy check verifies it"
            )),
            Some(have) if have != want => findings
                .refusals
                .push(format!("setting {key} is {have}, and releases need {want}")),
            Some(_) => {}
        }
    }

    let trunk = repository["default_branch"].as_str().unwrap_or_default();
    for branch in [trunk, release_branch] {
        match api.repo(&format!("/rules/branches/{branch}"))? {
            Read::Found(rules) => {
                if let Some(methods) = non_squash_methods(&rules) {
                    findings.refusals.push(format!(
                        "pull requests into {branch} may be merged with {methods}, and releases need squash only"
                    ));
                }
            }
            Read::NotFound | Read::Forbidden => findings
                .warnings
                .push(format!("can't read the rules for {branch}")),
        }
    }

    // The contract settings were compared above, whatever the file declares.
    let is_contract = |key: &str| contract.iter().any(|(contract, _)| *contract == key);
    let report = check(file, api)?;
    let drift = report
        .items
        .iter()
        .filter(|drift| !(drift.kind == DriftKind::Setting && is_contract(&drift.name)))
        .count();
    let unread = report
        .unverified
        .iter()
        .filter(|unverified| {
            !unverified
                .item
                .strip_prefix("setting ")
                .is_some_and(is_contract)
        })
        .count();
    if drift > 0 {
        findings.warnings.push(format!(
            "the repository's GitHub rules differ from {CONFIG_FILE} in {}; run `apollo-build-tools policy check` to see them",
            items(drift)
        ));
    }
    if unread > 0 {
        findings.warnings.push(format!(
            "{} of the repository's GitHub rules couldn't be read with this token",
            items(unread)
        ));
    }
    Ok(findings)
}

fn items(count: usize) -> String {
    match count {
        1 => "1 item".into(),
        count => format!("{count} items"),
    }
}

/// The merge methods other than squash that the effective `rules` allow, or
/// `None` when they allow squash only or leave merge methods to the repository
/// settings. Each ruleset's `pull_request` rule narrows what the others allow.
fn non_squash_methods(rules: &Value) -> Option<String> {
    let mut allowed: Option<BTreeSet<MergeMethod>> = None;
    for rule in rules.as_array().into_iter().flatten() {
        if rule["type"] != "pull_request" {
            continue;
        }
        // A rule without the parameter, from before GitHub added it, allows every method.
        let methods: BTreeSet<MergeMethod> =
            serde_json::from_value(rule["parameters"]["allowed_merge_methods"].clone())
                .unwrap_or_else(|_| {
                    [MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase].into()
                });
        allowed = Some(match allowed {
            Some(allowed) => allowed.intersection(&methods).copied().collect(),
            None => methods,
        });
    }
    let others: Vec<String> = allowed?
        .into_iter()
        .filter(|method| *method != MergeMethod::Squash)
        .map(|method| json!(method).as_str().unwrap_or_default().to_string())
        .collect();
    (!others.is_empty()).then(|| others.join(" or "))
}

#[cfg(test)]
mod tests;
