//! The release settings in `.build-tools/config.toml`: the repository, the trunk, and how
//! release tags and RCs are named. Every key has a default, so a file without them, or no
//! file at all, behaves as the tool always has.

use crate::services::{Context, FileOps};
use crate::support::config::{CONFIG_FILE, Config};
use miette::{Result, miette};
use semver::{Prerelease as SemverPrerelease, Version};
use serde::{Deserialize, Serialize};
use std::fmt::Display;
use std::path::Path;

/// Branch prefixes the release commands create and delete branches under. A long-lived
/// line can't share them, so cleaning up a release never deletes one.
const RELEASE_PREFIXES: [&str; 2] = ["release/", "reconcile/"];

/// The release sections of `.build-tools/config.toml`, with defaults for anything unset.
#[derive(Debug, Default)]
pub(crate) struct ReleaseSettings {
    pub repository: RepositorySettings,
    pub branches: Branches,
    pub tags: Tags,
    pub prerelease: Prerelease,
}

/// `[repository]`
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RepositorySettings {
    /// `owner/name`. Unset means the `origin` remote's repository.
    pub github: Option<String>,
}

/// `[branches]`
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Branches {
    /// The branch releases start from and merge back into.
    pub trunk: String,
    /// The prefix of long-lived release lines, which release cleanup never deletes.
    #[allow(dead_code)]
    pub long_lived_prefix: String,
}

impl Default for Branches {
    fn default() -> Self {
        Self {
            trunk: "main".to_string(),
            long_lived_prefix: "lts/".to_string(),
        }
    }
}

/// `[tags]`: how a crate's release tags are named.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Tags {
    /// Contains `{crate}` and `{version}` once each.
    template: String,
}

impl Default for Tags {
    fn default() -> Self {
        Self {
            template: "{crate}@{version}".to_string(),
        }
    }
}

impl Tags {
    /// The tag for `version` of `krate`, for example `my-crate@1.2.0`.
    pub(crate) fn name(&self, krate: &str, version: impl Display) -> String {
        self.template
            .replace("{crate}", krate)
            .replace("{version}", &version.to_string())
    }

    /// A glob matching every tag of `krate`, for example `my-crate@*`. It can also match
    /// another crate's tags, so read each match back with [`version`](Self::version).
    #[allow(dead_code)]
    pub(crate) fn glob(&self, krate: &str) -> String {
        self.name(krate, "*")
    }

    /// The version part of `tag` when it is one of `krate`'s tags.
    ///
    /// `crates` are the workspace's crate names. A tag that also fits a longer one of them
    /// is that crate's: under `v{version}-{crate}`, `v1.2.0-my-crate` is version `1.2.0`
    /// of `my-crate`, not version `1.2.0-my` of `crate`.
    #[allow(dead_code)]
    pub(crate) fn version<'a>(
        &self,
        krate: &str,
        tag: &'a str,
        crates: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> Option<&'a str> {
        let version = self.strip(krate, tag)?;
        let longer_crate_fits = crates.into_iter().any(|other| {
            let other = other.as_ref();
            other.len() > krate.len() && self.strip(other, tag).is_some()
        });
        (!longer_crate_fits).then_some(version)
    }

    /// What's left of `tag` where the template has `{version}`, if it fits `krate` at all.
    fn strip<'a>(&self, krate: &str, tag: &'a str) -> Option<&'a str> {
        let named = self.template.replace("{crate}", krate);
        let (before, after) = named.split_once("{version}")?;
        tag.strip_prefix(before)?.strip_suffix(after)
    }
}

/// `[prerelease]`: how the RCs the tool cuts are versioned.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Prerelease {
    /// The SemVer prerelease identifier, as in `1.2.0-rc.1`.
    pub identifier: String,
    /// The number of a release's first RC.
    pub first: u32,
}

impl Default for Prerelease {
    fn default() -> Self {
        Self {
            identifier: "rc".to_string(),
            first: 1,
        }
    }
}

impl Prerelease {
    /// RC `number` of `base`, for example `1.2.0-rc.3`.
    #[allow(dead_code)]
    pub(crate) fn version(&self, base: &Version, number: u32) -> Version {
        let mut rc = base.clone();
        rc.pre = SemverPrerelease::new(&format!("{}.{number}", self.identifier))
            .expect("the identifier is validated on load");
        rc
    }

    /// The RC number of `version`, or `None` when it isn't one of this tool's RCs.
    #[allow(dead_code)]
    pub(crate) fn number(&self, version: &Version) -> Option<u32> {
        version
            .pre
            .as_str()
            .strip_prefix(&self.identifier)?
            .strip_prefix('.')?
            .parse()
            .ok()
    }
}

impl ReleaseSettings {
    /// Read the release settings, taking the default for any that are unset.
    ///
    /// # Errors
    ///
    /// When [`Config::load`] refuses the file.
    #[allow(dead_code)]
    pub(crate) fn load(workspace_root: &Path, fs: &dyn FileOps) -> Result<Self> {
        Ok(Config::load(workspace_root, fs)?
            .map(|config| config.release_settings())
            .unwrap_or_default())
    }

    /// What's wrong with the settings, each problem naming its key.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if let Some(github) = &self.repository.github
            && !is_github_repository(github)
        {
            problems.push(format!(
                "repository.github \"{github}\" must be \"<owner>/<name>\""
            ));
        }
        let Branches {
            trunk,
            long_lived_prefix,
        } = &self.branches;
        if !is_valid_ref(trunk) {
            problems.push(format!(
                "branches.trunk \"{trunk}\" isn't a valid branch name"
            ));
        }
        if !long_lived_prefix.ends_with('/') || !is_valid_ref(&format!("{long_lived_prefix}x")) {
            problems.push(format!(
                "branches.long_lived_prefix \"{long_lived_prefix}\" must be a valid branch name prefix ending in \"/\""
            ));
        }
        for prefix in RELEASE_PREFIXES {
            if long_lived_prefix.starts_with(prefix)
                || prefix.starts_with(long_lived_prefix.as_str())
            {
                problems.push(format!(
                    "branches.long_lived_prefix \"{long_lived_prefix}\" overlaps \"{prefix}\", where releases create and delete branches"
                ));
            }
        }
        for placeholder in ["{crate}", "{version}"] {
            if self.tags.template.matches(placeholder).count() != 1 {
                problems.push(format!(
                    "tags.template must contain {placeholder} exactly once"
                ));
            }
        }
        if !is_valid_ref(&self.tags.name("crate", "1.0.0")) {
            problems.push(format!(
                "tags.template \"{}\" doesn't make a valid tag name",
                self.tags.template
            ));
        }
        let identifier = &self.prerelease.identifier;
        if identifier.is_empty()
            || !identifier
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
            || identifier.chars().all(|c| c.is_ascii_digit())
        {
            problems.push(format!(
                "prerelease.identifier \"{identifier}\" must be ASCII letters, digits and hyphens, and not only digits"
            ));
        }
        problems
    }
}

/// The GitHub repository the release commands act on, as `owner/name`: `--github-repo`
/// when given, then `repository.github`, then the `origin` remote's repository.
///
/// # Errors
///
/// When none of those names a GitHub repository, or the file can't be read.
#[allow(dead_code)]
pub(crate) fn github_repository(ctx: &Context) -> Result<String> {
    if let Some(repository) = &ctx.github_repo {
        return Ok(repository.clone());
    }
    if let Some(repository) = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
        .repository
        .github
    {
        return Ok(repository);
    }
    ctx.git
        .config_get("remote.origin.url")?
        .as_deref()
        .and_then(repository_from_remote)
        .ok_or_else(|| {
            miette!(
                "The origin remote isn't a GitHub repository. Set repository.github in {CONFIG_FILE}."
            )
        })
}

/// `owner/name` from a GitHub HTTPS or SSH remote URL.
#[allow(dead_code)]
fn repository_from_remote(url: &str) -> Option<String> {
    let path = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| url.strip_prefix(prefix))?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    is_github_repository(path).then(|| path.to_string())
}

fn is_github_repository(name: &str) -> bool {
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    name.split_once('/')
        .is_some_and(|(owner, repo)| valid(owner) && valid(repo))
}

/// Whether Git accepts `name` as a branch or tag name.
fn is_valid_ref(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && name != "@"
        && !name
            .chars()
            .any(|c| c.is_ascii_control() || " ~^:?*[\\".contains(c))
        && name
            .split('/')
            .all(|part| !part.starts_with('.') && !part.ends_with(".lock"))
}

#[cfg(test)]
mod tests;
