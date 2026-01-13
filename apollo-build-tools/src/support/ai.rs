//! AI CLI detection and invocation

use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;
use std::process::Command;

/// Supported AI CLI tools
#[derive(Debug, Clone, Copy)]
pub(crate) enum AiCli {
    /// Claude Code CLI
    Claude,
    /// OpenAI Codex CLI
    Codex,
    /// GitHub Copilot CLI (gh extension)
    Copilot,
}

impl AiCli {
    /// Display name for the CLI
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Copilot => "gh copilot",
        }
    }
}

/// Detect which AI CLI is available
pub(crate) fn detect_ai_cli() -> Result<AiCli> {
    // Check for Claude Code CLI
    if Command::new("claude")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Ok(AiCli::Claude);
    }

    // Check for Codex CLI
    if Command::new("codex")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Ok(AiCli::Codex);
    }

    // Check for GitHub Copilot CLI (gh extension)
    if Command::new("gh")
        .args(["copilot", "--version"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Ok(AiCli::Copilot);
    }

    bail!(
        "No AI CLI found. Install one of:\n\
         - Claude Code: https://docs.anthropic.com/en/docs/claude-code\n\
         - GitHub Copilot: gh extension install github/gh-copilot"
    )
}

/// Run AI CLI with a prompt and return the response
pub(crate) fn run_prompt(workspace_root: &Path, prompt: &str) -> Result<String> {
    let ai_cli = detect_ai_cli()?;
    println!("Using {} to generate content...", ai_cli.name());

    let output = match ai_cli {
        AiCli::Claude => Command::new("claude")
            .args(["--print", prompt])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?,
        AiCli::Codex => Command::new("codex")
            .args(["--print", prompt])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?,
        AiCli::Copilot => Command::new("gh")
            .args(["copilot", "explain", prompt])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?,
    };

    if !output.status.success() {
        bail!(
            "{} failed: {}",
            ai_cli.name(),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
