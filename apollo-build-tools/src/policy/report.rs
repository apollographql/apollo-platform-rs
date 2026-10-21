//! What `policy check` found

use super::api::ADMINISTRATION_WRITE;
use serde::Serialize;
use serde_json::Value;
use std::fmt;

/// Differences between `config.toml` and the live repository.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Report {
    pub items: Vec<Drift>,
    pub unverified: Vec<Unverified>,
}

/// One live value that differs from the declared one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Drift {
    pub kind: DriftKind,
    /// The setting, ruleset, branch, variable or required check.
    pub name: String,
    /// The part of `name` that differs, such as a ruleset's `merge_methods`, or
    /// `None` when the whole item does.
    pub field: Option<String>,
    pub expected: Value,
    pub actual: Value,
    /// Release commands depend on this item being right.
    pub critical: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DriftKind {
    Setting,
    Ruleset,
    ClassicProtection,
    Variable,
    RequiredCheck,
}

/// Something the token couldn't read, so it was neither confirmed nor reported.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Unverified {
    pub item: String,
    /// The permission that would let the token read it.
    pub permission: &'static str,
    /// Whether it's a bypass entry GitHub hides from a token without Administration: write.
    pub hidden_bypass: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Clean,
    Drift,
    /// No drift in what could be read, but some items couldn't be read.
    Partial,
}

impl Report {
    pub(crate) fn drift(
        &mut self,
        kind: DriftKind,
        name: impl Into<String>,
        expected: impl Into<Value>,
        actual: impl Into<Value>,
    ) -> &mut Drift {
        self.items.push(Drift {
            kind,
            name: name.into(),
            field: None,
            expected: expected.into(),
            actual: actual.into(),
            critical: false,
        });
        self.items.last_mut().expect("just pushed")
    }

    pub(crate) fn unverified(&mut self, item: impl Into<String>, permission: &'static str) {
        self.unverified.push(Unverified {
            item: item.into(),
            permission,
            hidden_bypass: false,
        });
    }

    /// List `item`, a declared bypass entry, as unverified because GitHub hid
    /// the ruleset's bypass list.
    pub(crate) fn hidden_bypass(&mut self, item: impl Into<String>) {
        self.unverified.push(Unverified {
            item: item.into(),
            permission: ADMINISTRATION_WRITE,
            hidden_bypass: true,
        });
    }

    pub(crate) fn outcome(&self) -> Outcome {
        if !self.items.is_empty() {
            Outcome::Drift
        } else if !self.unverified.is_empty() {
            Outcome::Partial
        } else {
            Outcome::Clean
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        serde_json::json!({
            "result": self.outcome(),
            "items": self.items,
            "unverified": self.unverified,
        })
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.outcome() == Outcome::Clean {
            return writeln!(f, "The repository matches the rules in config.toml.");
        }
        for drift in &self.items {
            writeln!(f, "{}", Heading(drift))?;
            writeln!(f, "  expected: {}", ShownValue(&drift.expected))?;
            writeln!(f, "  actual:   {}", ShownValue(&drift.actual))?;
        }
        for item in &self.unverified {
            writeln!(f, "unverified: {item}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Drift {
    /// One line, such as `drift: ruleset "release branches" dismiss_stale_reviews:
    /// expected true, actual false`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: expected {}, actual {}",
            Heading(self),
            ShownValue(&self.expected),
            ShownValue(&self.actual)
        )
    }
}

/// What a drift is about, such as `drift (critical): ruleset "trunk" merge_methods`.
struct Heading<'a>(&'a Drift);

impl fmt::Display for Heading<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let drift = self.0;
        let critical = if drift.critical { " (critical)" } else { "" };
        write!(f, "drift{critical}: {} ", drift.kind)?;
        // Ruleset names can contain spaces, so they're quoted to set them apart from the field.
        match drift.kind {
            DriftKind::Ruleset => write!(f, "\"{}\"", drift.name)?,
            _ => f.write_str(&drift.name)?,
        }
        if let Some(field) = &drift.field {
            write!(f, " {field}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Unverified {
    /// The item and the permission that would let the token read it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.hidden_bypass {
            write!(
                f,
                "{} (not checked: GitHub shows bypass entries only to callers with {})",
                self.item, self.permission
            )
        } else {
            write!(f, "{} (needs {})", self.item, self.permission)
        }
    }
}

impl fmt::Display for DriftKind {
    /// The name `--json` uses, so text and JSON output agree.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match serde_json::to_value(self) {
            Ok(Value::String(kind)) => f.write_str(&kind),
            _ => Err(fmt::Error),
        }
    }
}

/// A value in text output, where `null` means the item doesn't exist.
pub(crate) struct ShownValue<'a>(pub &'a Value);

impl fmt::Display for ShownValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Value::Null => f.write_str("not set"),
            value => write!(f, "{value}"),
        }
    }
}
