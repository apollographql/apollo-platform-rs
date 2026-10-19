//! The GitHub API calls `policy` makes, and the actor IDs rulesets refer to

use super::file::BypassActor;
use crate::services::{ApiResponse, Context, GithubOps, WriteMethod};
use miette::{Result, bail, miette};
use serde_json::Value;
use std::cell::OnceCell;
use std::collections::BTreeMap;

pub(crate) const ADMINISTRATION_READ: &str = "Administration: read";
pub(crate) const ADMINISTRATION_WRITE: &str = "Administration: write";
pub(crate) const CHECKS_READ: &str = "Checks: read";
pub(crate) const CONTENTS_WRITE: &str = "Contents: write";
pub(crate) const PULL_REQUESTS_READ: &str = "Pull requests: read";
pub(crate) const STATUSES_READ: &str = "Commit statuses: read";
pub(crate) const VARIABLES_READ: &str = "Variables: read";
pub(crate) const VARIABLES_WRITE: &str = "Variables: write";

/// The result of one read.
pub(crate) enum Read {
    Found(Value),
    NotFound,
    /// The token lacks a permission for it.
    Forbidden,
}

/// Each merge setting's REST key, which `GET /repos/{owner}/{repo}` returns only
/// to a token with Contents: write, paired with the GraphQL `repository` field
/// that returns the same value with read access.
const MERGE_SETTINGS: [(&str, &str); 8] = [
    ("allow_auto_merge", "autoMergeAllowed"),
    ("allow_merge_commit", "mergeCommitAllowed"),
    ("allow_rebase_merge", "rebaseMergeAllowed"),
    ("allow_squash_merge", "squashMergeAllowed"),
    ("allow_update_branch", "allowUpdateBranch"),
    ("delete_branch_on_merge", "deleteBranchOnMerge"),
    ("squash_merge_commit_title", "squashMergeCommitTitle"),
    ("squash_merge_commit_message", "squashMergeCommitMessage"),
];

const MERGE_SETTINGS_QUERY: &str =
    "query RepositoryMergeSettings($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    autoMergeAllowed mergeCommitAllowed rebaseMergeAllowed squashMergeAllowed
    allowUpdateBranch deleteBranchOnMerge squashMergeCommitTitle squashMergeCommitMessage
  }
}";

const BYPASS_COUNTS_QUERY: &str = "query RulesetBypassCounts($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    rulesets(first: 100, includeParents: false) {
      nodes { name bypassActors(first: 100) { totalCount nodes { __typename } } }
    }
  }
}";

// Asked on its own, so that a token GitHub refuses `viewer` to still gets the bypass counts.
const VIEWER_QUERY: &str = "query Viewer { viewer { login } }";

/// How a live ruleset identifies a bypass actor.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ActorRef {
    pub actor_type: String,
    pub id: Option<u64>,
}

impl ActorRef {
    pub(crate) fn from_live(entry: &Value) -> Self {
        Self {
            actor_type: entry["actor_type"].as_str().unwrap_or_default().to_string(),
            id: entry["actor_id"].as_u64(),
        }
    }
}

/// The repository the `policy` commands act on: `--github-repo` when given.
pub(crate) fn repo(ctx: &Context) -> &str {
    // gh fills in {owner}/{repo} from the checkout's remote.
    ctx.github_repo.as_deref().unwrap_or("{owner}/{repo}")
}

/// GitHub reads scoped to one repository.
pub(crate) struct Api<'a> {
    github: &'a dyn GithubOps,
    repo: &'a str,
    /// `owner/name` as GitHub reported it, for GraphQL, which gh doesn't fill in.
    full_name: OnceCell<String>,
}

impl<'a> Api<'a> {
    /// `repo` is `owner/name`, or `{owner}/{repo}` for gh to fill in from the checkout.
    pub(crate) fn new(github: &'a dyn GithubOps, repo: &'a str) -> Self {
        Self {
            github,
            repo,
            full_name: OnceCell::new(),
        }
    }

    /// Read a path under `repos/<repo>`, such as `/rulesets`.
    pub(crate) fn repo(&self, path: &str) -> Result<Read> {
        self.get(&format!("repos/{}{path}", self.repo))
    }

    /// The repository (`GET /repos/{owner}/{repo}`), with any of the merge
    /// `settings` REST left out read from GraphQL instead. A setting is still
    /// missing when neither returned it.
    ///
    /// # Errors
    ///
    /// When the repository can't be read, or GitHub answers with an error
    /// other than a missing permission.
    pub(crate) fn repository(&self, settings: &[&str]) -> Result<Value> {
        let mut repository = self.read_repository()?;
        let hidden: Vec<(&str, &str)> = MERGE_SETTINGS
            .into_iter()
            .filter(|(key, _)| settings.contains(key) && repository.get(key).is_none())
            .collect();
        if !hidden.is_empty() {
            let data = self.graphql(MERGE_SETTINGS_QUERY)?;
            for (key, field) in hidden {
                let value = &data["repository"][field];
                if !value.is_null() {
                    repository[key] = value.clone();
                }
            }
        }
        Ok(repository)
    }

    /// Each repository ruleset's bypass entry count, by name. A ruleset is left
    /// out when GitHub didn't return its count.
    ///
    /// # Errors
    ///
    /// When GitHub answers with an error other than a missing permission.
    pub(crate) fn bypass_counts(&self) -> Result<BTreeMap<String, u64>> {
        let data = self.graphql(BYPASS_COUNTS_QUERY)?;
        Ok(data["repository"]["rulesets"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|ruleset| {
                let actors = &ruleset["bypassActors"];
                // A hidden entry comes back as a null node, so the nodes still count them.
                let count = actors["totalCount"]
                    .as_u64()
                    .or_else(|| Some(actors["nodes"].as_array()?.len() as u64))?;
                Some((ruleset["name"].as_str()?.to_string(), count))
            })
            .collect())
    }

    /// The login of whoever the token belongs to, or `None` when GitHub didn't
    /// return it.
    ///
    /// # Errors
    ///
    /// When GitHub answers with an error other than a missing permission.
    pub(crate) fn viewer(&self) -> Result<Option<String>> {
        let data = self.graphql(VIEWER_QUERY)?;
        Ok(data["viewer"]["login"].as_str().map(str::to_string))
    }

    /// `GET /repos/{owner}/{repo}`, noting the `owner/name` it reports.
    fn read_repository(&self) -> Result<Value> {
        let Read::Found(repository) = self.repo("")? else {
            bail!("Can't read the repository: check the token and the repository name");
        };
        if let Some(full_name) = repository["full_name"].as_str() {
            let _ = self.full_name.set(full_name.to_string());
        }
        Ok(repository)
    }

    /// The repository as `owner/name`, asking GitHub when it's `{owner}/{repo}`.
    fn full_name(&self) -> Result<&str> {
        if !self.repo.contains('{') {
            return Ok(self.repo);
        }
        if self.full_name.get().is_none() {
            self.read_repository()?;
        }
        self.full_name
            .get()
            .map(String::as_str)
            .ok_or_else(|| miette!("GitHub didn't return the repository's name"))
    }

    /// Run a GraphQL query, passing the repository as `$owner` and `$name`, and
    /// return its `data`, which is null when the token can't read it.
    ///
    /// # Errors
    ///
    /// When GitHub can't find the repository, or answers with an error other
    /// than a missing permission.
    fn graphql(&self, query: &str) -> Result<Value> {
        let (owner, name) = self.full_name()?.split_once('/').unwrap_or_default();
        match self
            .github
            .graphql(query, &[("owner", owner), ("name", name)])?
        {
            ApiResponse::Found(body) => {
                if let Some(error) = body["errors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|error| {
                        error["type"] == "NOT_FOUND"
                            && error["path"] == serde_json::json!(["repository"])
                    })
                {
                    bail!(
                        "GitHub answered a GraphQL query with: {}",
                        error["message"].as_str().unwrap_or("repository not found")
                    );
                }
                Ok(body["data"].clone())
            }
            ApiResponse::Status {
                status: 403,
                message,
            } if !is_rate_limit(&message) => Ok(Value::Null),
            ApiResponse::Status { status, message } => Err(miette!(
                "GitHub answered HTTP {status} to a GraphQL query: {message}"
            )),
        }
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

    /// Send `body` with `method` to a path under `repos/<repo>`, such as `/rulesets`.
    ///
    /// # Errors
    ///
    /// When GitHub can't be reached or answers with an HTTP error. A 401, 403
    /// or 404 comes with help naming `permission`, the one the write needs.
    pub(crate) fn write(
        &self,
        method: WriteMethod,
        path: &str,
        body: Option<&Value>,
        permission: &str,
    ) -> Result<()> {
        let path = format!("repos/{}{path}", self.repo);
        match self.github.api_write(method, &path, body)? {
            ApiResponse::Found(_) => Ok(()),
            // GitHub answers some writes a token isn't allowed to make with 404, not 403.
            ApiResponse::Status {
                status: status @ (401 | 403 | 404),
                message,
            } => Err(miette!(
                help = format!("Making this change needs {permission}."),
                "GitHub answered HTTP {status} to {} {path}: {message}",
                method.as_str()
            )),
            ApiResponse::Status { status, message } => Err(miette!(
                "GitHub answered HTTP {status} to {} {path}: {message}",
                method.as_str()
            )),
        }
    }

    /// The ID a ruleset's bypass list uses for `actor`, or `None` when GitHub
    /// answers 403 or 404: the token can't see it, or it doesn't exist.
    /// [`lookup_needs`] says what a token needs to see it. An app with an `id`
    /// and a role resolve without a request.
    ///
    /// # Errors
    ///
    /// When GitHub answers with another error, or `actor` is a role other than
    /// admin, maintain or write.
    pub(crate) fn resolve(&self, actor: &BypassActor) -> Result<Option<ActorRef>> {
        let known = |id: u64| {
            Ok(Some(ActorRef {
                actor_type: actor_type(actor).into(),
                id: Some(id),
            }))
        };
        let path = match actor {
            BypassActor::App { id: Some(id), .. } => return known(*id),
            BypassActor::App { slug, id: None } => format!("apps/{slug}"),
            BypassActor::Team(team) => {
                let (org, slug) = team.split_once('/').unwrap_or_default();
                format!("orgs/{org}/teams/{slug}")
            }
            BypassActor::User(login) => format!("users/{login}"),
            BypassActor::Role(role) => {
                let Some((_, id)) = REPOSITORY_ROLES.iter().find(|(name, _)| name == role) else {
                    bail!(
                        "role \"{role}\" isn't one of the built-in roles admin, maintain or write"
                    );
                };
                return known(*id);
            }
        };
        Ok(match self.get(&path)? {
            Read::Found(body) => Some(ActorRef {
                actor_type: actor_type(actor).into(),
                id: body["id"].as_u64(),
            }),
            Read::NotFound | Read::Forbidden => None,
        })
    }
}

/// The `actor_type` a ruleset's bypass list gives `actor`.
pub(crate) fn actor_type(actor: &BypassActor) -> &'static str {
    match actor {
        BypassActor::App { .. } => "Integration",
        BypassActor::Team(_) => "Team",
        BypassActor::Role(_) => "RepositoryRole",
        BypassActor::User(_) => "User",
    }
}

/// What a token needs for [`Api::resolve`] to find `actor`.
pub(crate) fn lookup_needs(actor: &BypassActor) -> &'static str {
    match actor {
        // Only the app's owner and the accounts it's installed on can see a private app.
        BypassActor::App { .. } => "a token that can see the app",
        BypassActor::Team(_) => "Members: read",
        BypassActor::User(_) => "a GitHub account with that login",
        BypassActor::Role(_) => unreachable!("roles don't need a lookup"),
    }
}

/// GitHub's fixed IDs for the built-in repository roles.
pub(crate) const REPOSITORY_ROLES: [(&str, u64); 3] = [("maintain", 2), ("write", 4), ("admin", 5)];

/// GitHub also answers 403 when the rate limit is hit, which no permission fixes.
fn is_rate_limit(message: &str) -> bool {
    message.to_lowercase().contains("rate limit")
}
