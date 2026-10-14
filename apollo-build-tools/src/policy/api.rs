//! Reads from the GitHub REST API

use crate::services::{ApiResponse, GithubOps};
use miette::{Result, miette};
use serde_json::Value;

pub(crate) const ADMINISTRATION_READ: &str = "Administration: read";
pub(crate) const VARIABLES_READ: &str = "Variables: read";

/// The result of one read.
pub(crate) enum Read {
    Found(Value),
    NotFound,
    /// The token lacks a permission for it.
    Forbidden,
}

/// GitHub reads scoped to one repository.
pub(crate) struct Api<'a> {
    github: &'a dyn GithubOps,
    repo: &'a str,
}

impl<'a> Api<'a> {
    /// `repo` is `owner/name`, or `{owner}/{repo}` for gh to fill in from the checkout.
    pub(crate) fn new(github: &'a dyn GithubOps, repo: &'a str) -> Self {
        Self { github, repo }
    }

    /// Read a path under `repos/<repo>`, such as `/rulesets`.
    pub(crate) fn repo(&self, path: &str) -> Result<Read> {
        self.get(&format!("repos/{}{path}", self.repo))
    }

    pub(crate) fn get(&self, path: &str) -> Result<Read> {
        match self.github.api_get(path)? {
            ApiResponse::Found(body) => Ok(Read::Found(body)),
            ApiResponse::Status { status: 404, .. } => Ok(Read::NotFound),
            ApiResponse::Status {
                status: 403,
                message,
            } if !is_rate_limit(&message) => Ok(Read::Forbidden),
            ApiResponse::Status { status, message } => Err(miette!(
                "GitHub answered HTTP {status} reading {path}: {message}"
            )),
        }
    }
}

/// GitHub also answers 403 when the rate limit is hit, which no permission fixes.
fn is_rate_limit(message: &str) -> bool {
    message.to_lowercase().contains("rate limit")
}
