//! Create PR with AI-generated title and body (with manual fallback)

use crate::core::services::Context;
use crate::core::{ai, conventional, git, semver};
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

#[derive(Args)]
pub struct CreateCmd {
    /// Base branch for the PR
    #[arg(long, default_value = "main")]
    pub base: String,

    /// Path to the crate being changed (auto-detected if not specified)
    #[arg(long)]
    pub crate_path: Option<String>,

    /// Create as draft PR
    #[arg(long)]
    pub draft: bool,

    /// PR title (skip AI generation)
    #[arg(long)]
    pub title: Option<String>,

    /// Skip AI and prompt for manual title input
    #[arg(long)]
    pub no_ai: bool,
}

impl CreateCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        // Check if there's already a PR for this branch
        if let Some(existing_pr) = get_existing_pr(workspace_root)? {
            return validate_and_fix_pr(workspace_root, &existing_pr, self.crate_path.as_deref());
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(workspace_root)? {
            bail!(
                "You have uncommitted changes. Please commit or stash them before creating a PR."
            );
        }

        // Get the diff against base
        let diff = git::get_diff(workspace_root, &self.base)?;
        if diff.trim().is_empty() {
            bail!("No changes found compared to {}", self.base);
        }

        // Determine crate scope and check semver
        let (crate_scope, semver_result) =
            get_semver_context(workspace_root, self.crate_path.as_deref(), &self.base)?;

        // Get title (from flag, AI, or manual input)
        let title = if let Some(ref title) = self.title {
            // Title provided directly
            validate_and_fix_title(title, &semver_result)?
        } else if self.no_ai {
            // Skip AI, prompt for manual input
            prompt_for_title(&crate_scope, &semver_result)?
        } else {
            // Try AI with fallback to manual input
            generate_title_with_fallback(workspace_root, &diff, &crate_scope, &semver_result)?
        };

        // Generate body (AI-filled template or fallback to empty template)
        let body = generate_body(workspace_root, &diff, self.no_ai)?;

        // Create the PR
        create_github_pr(workspace_root, &title, &body, &self.base, self.draft)?;

        Ok(())
    }
}

struct ExistingPr {
    number: u32,
    title: String,
    url: String,
}

fn get_existing_pr(workspace_root: &Path) -> Result<Option<ExistingPr>> {
    let output = Command::new("gh")
        .args(["pr", "view", "--json", "number,title,url"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        return Ok(None);
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout).into_diagnostic()?;

    Ok(Some(ExistingPr {
        number: json["number"].as_u64().unwrap_or(0) as u32,
        title: json["title"].as_str().unwrap_or("").to_string(),
        url: json["url"].as_str().unwrap_or("").to_string(),
    }))
}

fn validate_and_fix_pr(
    workspace_root: &Path,
    pr: &ExistingPr,
    crate_path: Option<&str>,
) -> Result<()> {
    println!("Found existing PR #{}: {}", pr.number, pr.title);

    // Parse the title
    let parsed = match conventional::ConventionalCommit::parse(&pr.title) {
        Some(p) => p,
        None => {
            bail!(
                "PR #{} title is not a valid conventional commit:\n  \"{}\"\n{}",
                pr.number,
                pr.title,
                conventional::CONVENTIONAL_COMMIT_HELP
            );
        }
    };

    println!("  Type: {}", parsed.commit_type);
    if let Some(ref scope) = parsed.scope {
        println!("  Scope: {}", scope);
    }
    println!("  Breaking: {}", if parsed.breaking { "yes" } else { "no" });

    // Check semver for the scope/crate
    let crate_to_check = crate_path
        .and_then(|p| {
            Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
        .or_else(|| parsed.scope.clone());

    let semver_result = if let Some(ref crate_name) = crate_to_check {
        semver::check_crate(workspace_root, crate_name)?
    } else {
        semver::SemverResult {
            is_released: false,
            latest_tag: None,
            has_breaking_changes: false,
            output: None,
        }
    };

    // Check if breaking flag is correct
    let should_be_breaking = semver_result.is_released && semver_result.has_breaking_changes;

    if parsed.breaking != should_be_breaking {
        let mut fixed = parsed;
        fixed.breaking = should_be_breaking;
        let new_title = fixed.to_title();

        if should_be_breaking {
            println!(
                "\n⚠️  cargo-semver-checks detected BREAKING changes, but title is missing `!`"
            );
        } else {
            println!("\n⚠️  Title has `!` but cargo-semver-checks found NO breaking changes");
        }

        println!("Updating PR title...");
        println!("  Old: {}", pr.title);
        println!("  New: {}", new_title);

        update_pr_title(workspace_root, pr.number, &new_title)?;
        println!("\n✅ PR title updated: {}", pr.url);
    } else {
        println!("\n✅ PR title is valid and breaking flag is correct");
    }

    Ok(())
}

fn update_pr_title(workspace_root: &Path, pr_number: u32, new_title: &str) -> Result<()> {
    let output = Command::new("gh")
        .args(["pr", "edit", &pr_number.to_string(), "--title", new_title])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to update PR title: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

fn get_semver_context(
    workspace_root: &Path,
    crate_path: Option<&str>,
    base: &str,
) -> Result<(Option<String>, semver::SemverResult)> {
    if let Some(path) = crate_path {
        let crate_name = Path::new(path)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let result = semver::check_crate(workspace_root, &crate_name)?;
        Ok((Some(crate_name), result))
    } else {
        // Try to detect from changed files
        let changed_crates = semver::detect_changed_crates(workspace_root, base)?;
        if changed_crates.len() == 1 {
            let crate_name = changed_crates.into_iter().next().unwrap();
            let result = semver::check_crate(workspace_root, &crate_name)?;
            Ok((Some(crate_name), result))
        } else {
            Ok((
                None,
                semver::SemverResult {
                    is_released: false,
                    latest_tag: None,
                    has_breaking_changes: false,
                    output: None,
                },
            ))
        }
    }
}

/// Try to generate title with AI, fall back to manual input if AI is not available
fn generate_title_with_fallback(
    workspace_root: &Path,
    diff: &str,
    crate_scope: &Option<String>,
    semver_result: &semver::SemverResult,
) -> Result<String> {
    match ai::detect_ai_cli() {
        Ok(_) => {
            let prompt = build_title_prompt(diff, crate_scope, semver_result);
            match ai::run_prompt(workspace_root, &prompt) {
                Ok(title) => validate_and_fix_title(&title, semver_result),
                Err(e) => {
                    eprintln!("AI generation failed: {}", e);
                    eprintln!("Falling back to manual input...\n");
                    prompt_for_title(crate_scope, semver_result)
                }
            }
        }
        Err(_) => {
            println!("No AI CLI available, please enter title manually.\n");
            prompt_for_title(crate_scope, semver_result)
        }
    }
}

/// Prompt user for manual title input
fn prompt_for_title(
    crate_scope: &Option<String>,
    semver_result: &semver::SemverResult,
) -> Result<String> {
    println!("Enter a conventional commit title for your PR.");
    println!();
    println!("Format: <type>(<scope>): <description>");
    println!("Types: feat, fix, perf, docs, refactor, test, chore");
    if let Some(scope) = crate_scope {
        println!("Suggested scope: {scope}");
    }
    if semver_result.is_released && semver_result.has_breaking_changes {
        println!();
        println!("⚠️  Breaking changes detected! Use `!` after type (e.g., feat!)");
    }
    println!();
    println!("Examples:");
    println!("  feat(apollo-cache): add TTL support");
    println!("  fix: prevent panic on empty input");
    println!("  feat!: rename Config::new to Config::builder");
    println!();

    print!("Title: ");
    io::stdout().flush().into_diagnostic()?;

    let mut input = String::new();
    io::stdin().read_line(&mut input).into_diagnostic()?;
    let title = input.trim();

    if title.is_empty() {
        bail!("Title cannot be empty");
    }

    validate_and_fix_title(title, semver_result)
}

/// Generate PR body by having AI fill in the template
fn generate_body(workspace_root: &Path, diff: &str, no_ai: bool) -> Result<String> {
    let template_path = workspace_root.join(".github/PULL_REQUEST_TEMPLATE.md");
    let template = if template_path.exists() {
        fs::read_to_string(&template_path).into_diagnostic()?
    } else {
        // Default minimal template if none exists
        String::from(
            "## Change\n\n## Impact\n\n## Review Strategy\n\n## Changeset\n\n- [ ] No changeset required\n",
        )
    };

    if no_ai {
        return Ok(template);
    }

    match ai::detect_ai_cli() {
        Ok(_) => {
            println!("Generating PR body...");
            let prompt = build_body_prompt(diff, &template);
            match ai::run_prompt(workspace_root, &prompt) {
                Ok(body) => {
                    println!("Generated PR body from template");
                    Ok(body)
                }
                Err(e) => {
                    eprintln!("AI body generation failed: {}", e);
                    eprintln!("Using empty template...\n");
                    Ok(template)
                }
            }
        }
        Err(_) => Ok(template),
    }
}

fn build_body_prompt(diff: &str, template: &str) -> String {
    let mut prompt = String::from(
        r#"Fill in this Pull Request template based on the code changes provided.

## Instructions

1. Replace the HTML comments (<!-- ... -->) with actual content
2. Keep all section headers (## Change, ## Impact, etc.) exactly as they are
3. Write concise, informative descriptions for each section
4. For the Changeset section, leave the checkbox unchecked (- [ ]) - humans will decide this
5. Do NOT include the HTML comment instructions in your output

"#,
    );

    prompt.push_str("## Template to fill in\n\n```markdown\n");
    prompt.push_str(template);
    prompt.push_str("\n```\n\n");

    // Add the diff (truncated)
    prompt.push_str("## Code changes to analyze\n\n```diff\n");
    let diff = if diff.len() > 10000 {
        format!("{}...\n[diff truncated]", &diff[..10000])
    } else {
        diff.to_string()
    };
    prompt.push_str(&diff);
    prompt.push_str("\n```\n\n");

    prompt.push_str(
        "Output ONLY the filled-in template content. No additional text, no code fences, no explanation.",
    );

    prompt
}

fn build_title_prompt(
    diff: &str,
    crate_scope: &Option<String>,
    semver_result: &semver::SemverResult,
) -> String {
    let mut prompt = String::from(
        r#"Generate a conventional commit title for a Pull Request.

## Format

The title MUST follow this exact format:
```
<type>(<scope>): <description>
```

Or without scope:
```
<type>: <description>
```

Where <type> is one of: feat, fix, perf, docs, refactor, test, chore

"#,
    );

    // Add breaking change instruction
    if semver_result.is_released && semver_result.has_breaking_changes {
        prompt.push_str(
            r#"## IMPORTANT: Breaking Change

cargo-semver-checks has detected BREAKING API CHANGES.
You MUST add `!` after the type to indicate this: `feat!:` or `feat(<scope>)!:`

"#,
        );
    } else {
        prompt.push_str(
            r#"## Breaking Changes

Do NOT use `!` in the title. This change is not breaking.

"#,
        );
    }

    // Add scope if known
    if let Some(scope) = crate_scope {
        prompt.push_str(&format!("## Scope\n\nUse `{scope}` as the scope.\n\n"));
    }

    // Add guidelines
    prompt.push_str(
        r#"## Guidelines

1. Be concise - titles should be under 72 characters
2. Use imperative mood: "add feature" not "added feature"
3. Lowercase after the colon
4. No period at the end
5. Focus on WHAT changed from a user perspective, not HOW

## Examples

Good:
- feat(apollo-cache): add TTL support for cached entries
- fix: prevent panic when input is empty
- feat!: rename Config::new to Config::builder

Bad:
- feat: implement new caching system (too vague)
- Added TTL support (wrong mood, missing type)
- feat(apollo-cache): Add TTL support. (wrong case, has period)

"#,
    );

    // Add the diff (truncated)
    prompt.push_str("## Changes to analyze\n\n```diff\n");
    let diff = if diff.len() > 10000 {
        format!("{}...\n[diff truncated]", &diff[..10000])
    } else {
        diff.to_string()
    };
    prompt.push_str(&diff);
    prompt.push_str("\n```\n\n");

    prompt.push_str("Generate ONLY the PR title, nothing else. No quotes, no explanation.");

    prompt
}

fn validate_and_fix_title(title: &str, semver_result: &semver::SemverResult) -> Result<String> {
    let mut title = title.trim().to_string();

    // Remove quotes if present
    if (title.starts_with('"') && title.ends_with('"'))
        || (title.starts_with('\'') && title.ends_with('\''))
    {
        title = title[1..title.len() - 1].to_string();
    }

    // Parse and validate
    let mut parsed = match conventional::ConventionalCommit::parse(&title) {
        Some(p) => p,
        None => {
            bail!(
                "AI generated invalid conventional commit title:\n  \"{}\"\n{}",
                title,
                conventional::CONVENTIONAL_COMMIT_HELP
            );
        }
    };

    // Fix breaking flag based on semver results
    let should_be_breaking = semver_result.is_released && semver_result.has_breaking_changes;
    if parsed.breaking != should_be_breaking {
        parsed.breaking = should_be_breaking;
    }

    println!("Generated title: {}", parsed.to_title());
    Ok(parsed.to_title())
}

fn create_github_pr(
    workspace_root: &Path,
    title: &str,
    body: &str,
    base: &str,
    draft: bool,
) -> Result<()> {
    // Push current branch
    println!("Pushing current branch...");
    git::push_branch(workspace_root, false)?;

    // Create PR with the generated body
    let mut args = vec![
        "pr".to_string(),
        "create".to_string(),
        "--title".to_string(),
        title.to_string(),
        "--body".to_string(),
        body.to_string(),
        "--base".to_string(),
        base.to_string(),
    ];

    if draft {
        args.push("--draft".to_string());
    }

    println!("Creating PR...");
    let output = Command::new("gh")
        .args(&args)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to create PR: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let pr_url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    println!("\n✅ PR created: {}", pr_url);

    Ok(())
}
