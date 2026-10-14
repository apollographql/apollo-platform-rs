//! Comparing `repository.toml` with the live repository

use super::api::{ADMINISTRATION_READ, Api, Read, VARIABLES_READ};
use super::file::RepositoryFile;
use super::report::{DriftKind, Report};
use miette::{Result, bail};
use serde_json::Value;

/// The repository variable the release workflows use to skip the release app's pushes.
const RELEASE_BOT_VARIABLE: &str = "RELEASE_BOT_LOGIN";

/// Compare `file` with the repository `api` reads.
///
/// # Errors
///
/// When GitHub can't be reached or the repository can't be read.
pub(crate) fn check(file: &RepositoryFile, api: &Api) -> Result<Report> {
    let mut report = Report::default();
    let Read::Found(repository) = api.repo("")? else {
        bail!("Can't read the repository: check the token and the repository name");
    };

    settings(file, &repository, &mut report)?;
    release_bot_variable(file, api, &mut report)?;
    Ok(report)
}

fn settings(file: &RepositoryFile, repository: &Value, report: &mut Report) -> Result<()> {
    let declared = serde_json::to_value(&file.settings).map_err(|e| miette::miette!(e))?;
    for (key, want) in declared.as_object().into_iter().flatten() {
        match repository.get(key) {
            // GitHub leaves some merge settings out unless the token can administer the repository.
            None => report.unverified(format!("setting {key}"), ADMINISTRATION_READ),
            Some(have) if have != want => {
                report
                    .drift(DriftKind::Setting, key, want.clone(), have.clone())
                    .critical = matches!(
                    key.as_str(),
                    "allow_merge_commit" | "allow_rebase_merge" | "squash_merge_commit_title"
                );
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn release_bot_variable(file: &RepositoryFile, api: &Api, report: &mut Report) -> Result<()> {
    let want = file.release_app_login();
    let have = match api.repo(&format!("/actions/variables/{RELEASE_BOT_VARIABLE}"))? {
        Read::Found(variable) => variable["value"].clone(),
        Read::NotFound => Value::Null,
        Read::Forbidden => {
            report.unverified(format!("variable {RELEASE_BOT_VARIABLE}"), VARIABLES_READ);
            return Ok(());
        }
    };
    if have != want {
        report.drift(DriftKind::Variable, RELEASE_BOT_VARIABLE, want, have);
    }
    Ok(())
}
