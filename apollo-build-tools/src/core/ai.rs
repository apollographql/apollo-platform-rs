//! AI CLI detection and invocation

use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

/// Detect which AI CLI is available
pub fn detect_ai_cli() -> Result<String> {
    if Command::new("claude")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Ok("claude".to_string());
    }

    if Command::new("codex")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Ok("codex".to_string());
    }

    bail!(
        "Neither 'claude' nor 'codex' CLI found.\n\
         Install Claude Code: https://docs.anthropic.com/en/docs/claude-code"
    )
}

/// Run AI CLI with a prompt and return the response
pub fn run_prompt(workspace_root: &Path, prompt: &str) -> Result<String> {
    let ai_cmd = detect_ai_cli()?;
    println!("Using {} to generate content...", ai_cmd);

    let output = Command::new(&ai_cmd)
        .args(["--print", prompt])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "AI CLI failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
