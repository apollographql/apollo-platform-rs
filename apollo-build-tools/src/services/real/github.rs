//! Real GitHub CLI operations using subprocess calls

use super::super::{
    ApiResponse, GithubOps, PrInfo, PrSearchResult, PrState, ReleaseCreation, WriteMethod,
};
use miette::{IntoDiagnostic, Result, bail};
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// Real GitHub CLI operations using subprocess calls
pub(crate) struct RealGithubOps {
    workspace_root: PathBuf,
}

impl RealGithubOps {
    pub(crate) fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }
}

impl GithubOps for RealGithubOps {
    fn repo_url(&self) -> Result<Option<String>> {
        let output = Command::new("gh")
            .args(["repo", "view", "--json", "url", "-q", ".url"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if output.status.success() {
            let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !url.is_empty() {
                return Ok(Some(url));
            }
        }
        Ok(None)
    }

    fn pr_view(&self, pr_number: Option<u32>) -> Result<PrInfo> {
        let mut args = vec![
            "pr",
            "view",
            "--json",
            "number,title,baseRefName,body,author",
        ];

        let pr_arg = pr_number.map(|n| n.to_string());
        if let Some(ref n) = pr_arg {
            args.push(n);
        }

        let output = Command::new("gh")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("no pull requests found") || stderr.contains("Could not resolve") {
                bail!("No PR found for current branch. Create a PR first.");
            }
            bail!("Failed to get PR info: {}", stderr);
        }

        let json = String::from_utf8_lossy(&output.stdout);
        serde_json::from_str(&json).into_diagnostic()
    }

    fn pr_list(&self, base: &str, head: &str) -> Result<Option<u32>> {
        let output = Command::new("gh")
            .args([
                "pr",
                "list",
                "--base",
                base,
                "--head",
                head,
                "--json",
                "number",
                "--jq",
                ".[0].number",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(None);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Ok(stdout.trim().parse().ok())
    }

    fn pr_create(&self, base: &str, head: &str, title: &str, body: &str) -> Result<String> {
        let output = Command::new("gh")
            .args([
                "pr", "create", "--base", base, "--head", head, "--title", title, "--body", body,
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to create PR: {}", stderr);
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn workflow_run(&self, workflow: &str, inputs: &[(&str, &str)]) -> Result<()> {
        let mut args = vec!["workflow", "run", workflow];

        let input_args: Vec<String> = inputs.iter().map(|(k, v)| format!("{}={}", k, v)).collect();

        for input in &input_args {
            args.push("-f");
            args.push(input);
        }

        let output = Command::new("gh")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to trigger workflow: {}", stderr);
        }

        Ok(())
    }

    fn pr_search_by_commit(&self, commit_hash: &str) -> Result<Option<PrSearchResult>> {
        let output = Command::new("gh")
            .args([
                "pr",
                "list",
                "--search",
                commit_hash,
                "--state",
                "merged",
                "--json",
                "number,title,author",
                "--limit",
                "1",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(None);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let prs: Vec<serde_json::Value> = serde_json::from_str(&stdout).into_diagnostic()?;

        if let Some(pr) = prs.first() {
            let number = pr["number"].as_u64().unwrap_or(0) as u32;
            let title = pr["title"].as_str().unwrap_or("").to_string();
            let author = pr["author"]["login"].as_str().unwrap_or("").to_string();

            if number > 0 {
                return Ok(Some(PrSearchResult {
                    number,
                    title,
                    author,
                }));
            }
        }

        Ok(None)
    }

    fn pr_author(&self, pr_number: u32) -> Result<Option<String>> {
        let output = Command::new("gh")
            .args(["pr", "view", &pr_number.to_string(), "--json", "author"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(None);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let pr: serde_json::Value = serde_json::from_str(&stdout).into_diagnostic()?;

        let author = pr["author"]["login"].as_str().unwrap_or("").to_string();
        if author.is_empty() {
            Ok(None)
        } else {
            Ok(Some(author))
        }
    }

    fn user_search_by_email(&self, email: &str) -> Result<Option<String>> {
        let output = Command::new("gh")
            .args([
                "api",
                &format!("search/users?q={}+in:email", email),
                "--jq",
                ".items[0].login",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(None);
        }

        let username = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if username.is_empty() {
            Ok(None)
        } else {
            Ok(Some(username))
        }
    }

    fn pr_list_by_head(&self, head: &str, state: &str) -> Result<Option<PrState>> {
        let output = Command::new("gh")
            .args([
                "pr",
                "list",
                "--head",
                head,
                "--state",
                state,
                "--json",
                "state,mergedAt,number",
                "--limit",
                "1",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to list PRs: {}", stderr);
        }

        let prs: Vec<serde_json::Value> =
            serde_json::from_slice(&output.stdout).into_diagnostic()?;

        if let Some(pr) = prs.first() {
            Ok(Some(PrState {
                number: pr["number"].as_u64().unwrap_or(0) as u32,
                state: pr["state"].as_str().unwrap_or("").to_string(),
                merged_at: pr["mergedAt"].as_str().map(|s| s.to_string()),
            }))
        } else {
            Ok(None)
        }
    }

    fn pr_edit_body(&self, pr_number: u32, body: &str) -> Result<()> {
        let output = Command::new("gh")
            .args(["pr", "edit", &pr_number.to_string(), "--body", body])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to edit PR body: {}", stderr);
        }

        Ok(())
    }

    fn release_create(&self, tag: &str, title: &str, notes: &str) -> Result<ReleaseCreation> {
        let output = Command::new("gh")
            .args([
                "release",
                "create",
                tag,
                "--title",
                title,
                "--notes",
                notes,
                "--latest=false",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("already exists") {
                return Ok(ReleaseCreation::AlreadyExists);
            }
            bail!("Failed to create release: {}", stderr);
        }

        Ok(ReleaseCreation::Created)
    }

    fn api_get(&self, path: &str) -> Result<ApiResponse> {
        self.api(&[], path, None)
    }

    fn api_write(
        &self,
        method: WriteMethod,
        path: &str,
        body: Option<&Value>,
    ) -> Result<ApiResponse> {
        self.api(&["--method", method.as_str()], path, body)
    }

    fn graphql(&self, query: &str, variables: &[(&str, &str)]) -> Result<ApiResponse> {
        let mut args = vec!["-f".to_string(), format!("query={query}")];
        for (name, value) in variables {
            args.extend(["-f".to_string(), format!("{name}={value}")]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        graphql_response(&self.output(&args, "graphql", None)?)
    }
}

impl RealGithubOps {
    /// Run `gh api` on `path` with `args`, sending `body` as the request body.
    fn api(&self, args: &[&str], path: &str, body: Option<&Value>) -> Result<ApiResponse> {
        response(&self.output(args, path, body)?, path)
    }

    fn output(&self, args: &[&str], path: &str, body: Option<&Value>) -> Result<Output> {
        let mut command = Command::new("gh");
        command
            .args(["api", "-H", "X-GitHub-Api-Version: 2022-11-28"])
            .args(args)
            .arg(path)
            .current_dir(&self.workspace_root);
        let output = match body {
            None => command.output().into_diagnostic()?,
            Some(body) => {
                let mut child = command
                    .args(["--input", "-"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .into_diagnostic()?;
                let stdin = child.stdin.take().expect("stdin is piped");
                // gh may exit before reading the body; its exit status and stderr explain why.
                let _ = serde_json::to_writer(stdin, body);
                child.wait_with_output().into_diagnostic()?
            }
        };
        Ok(output)
    }
}

/// What `gh api` answered on `path`.
fn response(output: &Output, path: &str) -> Result<ApiResponse> {
    if output.status.success() {
        if output.stdout.iter().all(u8::is_ascii_whitespace) {
            return Ok(ApiResponse::Found(Value::Null));
        }
        return serde_json::from_slice(&output.stdout)
            .map(ApiResponse::Found)
            .into_diagnostic();
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    match http_error(&stderr) {
        Some((status, message)) => Ok(ApiResponse::Status { status, message }),
        None => Err(miette::miette!(
            "Failed to call GitHub API {path}: {stderr}"
        )),
    }
}

/// What `gh api graphql` answered.
fn graphql_response(output: &Output) -> Result<ApiResponse> {
    // gh exits non-zero when some fields answered with errors, but still prints what was read.
    if !output.status.success()
        && let Ok(body) = serde_json::from_slice::<Value>(&output.stdout)
        && body.get("data").is_some()
    {
        return Ok(ApiResponse::Found(body));
    }
    response(output, "graphql")
}

/// The status and message from gh's `gh: <message> (HTTP <status>)`.
fn http_error(stderr: &str) -> Option<(u16, String)> {
    let (message, rest) = stderr.rsplit_once("(HTTP ")?;
    let status = rest.split(')').next()?.parse().ok()?;
    let message = message.trim().trim_start_matches("gh:").trim();
    Some((status, message.to_string()))
}

#[cfg(test)]
mod tests {
    use super::{ApiResponse, graphql_response, http_error, response};
    use serde_json::json;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{ExitStatus, Output};

    /// What gh leaves behind when it exits with `code`.
    fn gh(code: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            // A wait status keeps the exit code in its second byte.
            status: ExitStatus::from_raw(code << 8),
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    #[test]
    fn reads_http_error_from_gh() {
        assert_eq!(
            http_error("gh: Not Found (HTTP 404)\n"),
            Some((404, "Not Found".to_string()))
        );
        assert_eq!(http_error("error connecting to api.github.com"), None);
    }

    #[test]
    fn reads_the_answer_gh_printed() {
        assert!(matches!(
            response(&gh(0, r#"{"id": 1}"#, ""), "repos/acme/widgets").unwrap(),
            ApiResponse::Found(body) if body == json!({ "id": 1 })
        ));
        // A 204 No Content prints nothing.
        assert!(matches!(
            response(&gh(0, "\n", ""), "repos/acme/widgets").unwrap(),
            ApiResponse::Found(body) if body.is_null()
        ));
    }

    #[test]
    fn http_errors_are_statuses_and_other_failures_are_errors() {
        assert!(matches!(
            response(&gh(1, "", "gh: Forbidden (HTTP 403)\n"), "repos/acme/widgets").unwrap(),
            ApiResponse::Status { status: 403, message } if message == "Forbidden"
        ));
        let error = response(
            &gh(1, "", "error connecting to api.github.com\n"),
            "repos/acme/widgets",
        )
        .unwrap_err();
        assert!(error.to_string().contains("repos/acme/widgets"), "{error}");
    }

    #[test]
    fn graphql_errors_beside_data_still_return_the_data() {
        let body = r#"{"data": {"repository": null}, "errors": [{"type": "NOT_FOUND"}]}"#;
        assert!(matches!(
            graphql_response(&gh(1, body, "gh: Could not resolve to a Repository\n")).unwrap(),
            ApiResponse::Found(found) if found["errors"][0]["type"] == "NOT_FOUND"
        ));
    }

    #[test]
    fn graphql_errors_without_data_are_failures() {
        // A malformed query answers with errors only.
        let body = r#"{"errors": [{"message": "Parse error"}]}"#;
        assert!(graphql_response(&gh(1, body, "gh: Parse error\n")).is_err());
        assert!(matches!(
            graphql_response(&gh(1, "", "gh: Bad credentials (HTTP 401)\n")).unwrap(),
            ApiResponse::Status { status: 401, .. }
        ));
    }
}
