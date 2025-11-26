//! Validate PR body

use clap::Args;
use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

/// Required sections in PR body
const REQUIRED_SECTIONS: &[&str] = &["## Change", "## Impact", "## Review Strategy"];

/// Help text for PR body format
pub const PR_BODY_HELP: &str = r#"
PR body must contain the following sections:

## Change
Describe what this PR changes. What problem does it solve?
What is the approach taken?

## Impact
Who is affected by this change? What are the risks?
Are there any breaking changes? Performance implications?

## Review Strategy
How should reviewers approach this PR?
What areas need the most attention?
Are there specific test scenarios to verify?

Example:
```
## Change

This PR adds connection pooling to the HTTP client. Instead of creating
a new connection for each request, connections are now reused from a pool.

## Impact

- Users of `HttpClient::new()` will now get pooled connections by default
- Memory usage may increase slightly due to kept-alive connections
- No breaking API changes

## Review Strategy

1. Check the pool sizing logic in `pool.rs`
2. Verify timeout handling doesn't cause connection leaks
3. Run the benchmark suite to confirm performance improvement
```
"#;

#[derive(Args)]
pub struct BodyCmd {
    /// PR number to validate (uses current branch's PR if not specified)
    #[arg(value_name = "PR_NUMBER")]
    pub pr_number: Option<u32>,
}

impl BodyCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let (pr_number, body) = self.get_pr_body(workspace_root)?;

        println!("Validating PR #{} body...", pr_number);

        let mut missing_sections = Vec::new();

        for section in REQUIRED_SECTIONS {
            if !body.contains(section) {
                missing_sections.push(*section);
            }
        }

        if missing_sections.is_empty() {
            println!("  ✓ PR body contains all required sections");
            println!("\n✅ PR body validation passed");
            Ok(())
        } else {
            bail!(
                "PR body is missing required sections: {}\n{}",
                missing_sections.join(", "),
                PR_BODY_HELP
            );
        }
    }

    fn get_pr_body(&self, workspace_root: &Path) -> Result<(u32, String)> {
        let pr_arg = match self.pr_number {
            Some(n) => n.to_string(),
            None => String::new(),
        };

        let mut args = vec!["pr", "view", "--json", "number,body"];
        if !pr_arg.is_empty() {
            args.push(&pr_arg);
        }

        let output = Command::new("gh")
            .args(&args)
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("no pull requests found") || stderr.contains("Could not resolve") {
                bail!("No PR found for current branch. Create a PR first with `just pr`");
            }
            bail!("Failed to get PR info: {}", stderr);
        }

        let json: serde_json::Value = serde_json::from_slice(&output.stdout).into_diagnostic()?;

        Ok((
            json["number"].as_u64().unwrap_or(0) as u32,
            json["body"].as_str().unwrap_or("").to_string(),
        ))
    }
}
