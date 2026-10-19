//! Comparing a declared ruleset with the live one
//!
//! Both sides are reduced to the same named fields, with `config.toml`'s
//! names where it has one, so each difference can be reported by name.

use super::api::{ADMINISTRATION_READ, ActorRef};
use super::file::{BypassMode, MergeMethod, RELEASE_APP, RulesetDecl};
use super::report::{Drift, DriftKind, Report};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// A ruleset's compared fields, keyed by name.
pub(crate) type Fields = BTreeMap<String, Value>;

/// Who may bypass a ruleset, and how.
pub(crate) type Bypass = BTreeMap<ActorRef, BypassMode>;

/// One side of a comparison.
#[derive(Debug, Default)]
pub(crate) struct Ruleset {
    pub fields: Fields,
    /// The bypass entries whose actors are known.
    pub bypass: Bypass,
    /// Declared bypass entries whose actors couldn't be looked up.
    pub unresolved: Vec<UnresolvedBypass>,
    /// Items that couldn't be read, such as [`REQUIRED_CHECKS`], each with what reading it needs.
    pub unread: BTreeMap<&'static str, &'static str>,
    /// What can be told of a live bypass list GitHub hid, or `None` when it showed the list.
    pub hidden_bypass: Option<HiddenBypass>,
}

/// What can be told of a bypass list GitHub hides from a token without
/// Administration: write.
#[derive(Debug)]
pub(crate) struct HiddenBypass {
    /// How many entries it has, or `None` when that couldn't be read either.
    pub count: Option<u64>,
    /// How the caller may bypass the ruleset, as `config.toml` writes a mode,
    /// with null for never, or `None` when GitHub didn't say.
    pub caller_mode: Option<Value>,
    /// The caller is the release app, so `caller_mode` is the release app's.
    pub caller_is_release_app: bool,
}

/// A declared bypass entry whose actor couldn't be looked up, so only its kind is known.
#[derive(Debug)]
pub(crate) struct UnresolvedBypass {
    /// The actor's `config.toml` name.
    pub actor: String,
    /// The `actor_type` a live bypass entry for it would have.
    pub actor_type: &'static str,
    pub mode: BypassMode,
    /// What a token needs to look the actor up.
    pub needs: &'static str,
}

const BYPASS_LIST: &str = "bypass list";
const BYPASS_COUNT: &str = "bypass count";
pub(crate) const REQUIRED_CHECKS: &str = "required_checks";
const ENFORCEMENT: &str = "enforcement";
const MERGE_METHODS: &str = "merge_methods";

/// `config.toml` flags and the GitHub rule type each one enables.
pub(crate) const FLAG_RULES: [(&str, &str); 5] = [
    ("linear_history", "required_linear_history"),
    ("block_force_push", "non_fast_forward"),
    ("block_deletion", "deletion"),
    ("restrict_creation", "creation"),
    ("restrict_updates", "update"),
];

const COPILOT_EXTRA_APPROVAL: &str = "copilot_extra_approval";
/// The `pull_request` rule parameter `copilot_extra_approval` sets. GitHub's
/// published REST schema doesn't list it; live rulesets return it.
pub(crate) const COPILOT_EXTRA_APPROVAL_PARAMETER: &str =
    "require_extra_approval_for_unattributed_changes";

/// The `pull_request` rule parameters `config.toml` has keys for.
const PULL_REQUEST_PARAMETERS: [&str; 4] = [
    "required_approving_review_count",
    "dismiss_stale_reviews_on_push",
    "allowed_merge_methods",
    COPILOT_EXTRA_APPROVAL_PARAMETER,
];

/// A required check as the report shows it: its name, and the app that must report it.
pub(crate) fn check_label(name: &str, app: Option<&str>) -> String {
    match app {
        Some(app) => format!("{name} from {app}"),
        None => name.to_string(),
    }
}

/// The fields `decl` asks for. `checks` are its required checks, as [`check_label`] shows them.
pub(crate) fn declared_fields(decl: &RulesetDecl, checks: &BTreeSet<String>) -> Fields {
    let pull_request = decl.merge_methods.is_some() || decl.required_approvals.is_some();
    let patterns = |patterns: &[String]| json!(patterns.iter().collect::<BTreeSet<_>>());

    let mut fields = Fields::new();
    let mut field = |name: &str, value: Value| fields.insert(name.to_string(), value);
    field("target", json!(decl.target()));
    field("include", patterns(decl.patterns()));
    field("exclude", patterns(&decl.exclude));
    field(ENFORCEMENT, json!("active"));
    field(
        "required_approvals",
        if pull_request {
            json!(decl.required_approvals.unwrap_or(0))
        } else {
            Value::Null
        },
    );
    field(
        "dismiss_stale_reviews",
        if pull_request {
            json!(decl.dismiss_stale_reviews)
        } else {
            Value::Null
        },
    );
    field(
        COPILOT_EXTRA_APPROVAL,
        decl.copilot_extra_approval.map_or(Value::Null, Value::Bool),
    );
    field(
        MERGE_METHODS,
        decl.merge_methods.as_ref().map_or(Value::Null, |methods| {
            json!(methods.iter().collect::<BTreeSet<_>>())
        }),
    );
    field(
        REQUIRED_CHECKS,
        if checks.is_empty() {
            Value::Null
        } else {
            json!(checks)
        },
    );
    for ((name, _), enabled) in FLAG_RULES.into_iter().zip(decl.flags()) {
        field(name, json!(enabled));
    }
    fields
}

/// A live ruleset (`GET …/rulesets/{id}`). `app_name` names a check app by its ID.
pub(crate) fn live(live: &Value, app_name: impl Fn(u64) -> String) -> Ruleset {
    let rules: BTreeMap<&str, &Value> = live["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|rule| Some((rule["type"].as_str()?, &rule["parameters"])))
        .collect();
    let prefix = if live["target"] == "tag" {
        "refs/tags/"
    } else {
        "refs/heads/"
    };
    let patterns = |key: &str| {
        let patterns: BTreeSet<&str> = live["conditions"]["ref_name"][key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|pattern| pattern.strip_prefix(prefix).unwrap_or(pattern))
            .collect();
        json!(patterns)
    };
    let pull_request = rules.get("pull_request");
    let pull_request_parameter = |parameter: &str| {
        pull_request.map_or(Value::Null, |parameters| parameters[parameter].clone())
    };
    let merge_methods = pull_request.map_or(Value::Null, |parameters| {
        // Rulesets created before GitHub added this parameter allow every method.
        let methods: BTreeSet<MergeMethod> = serde_json::from_value(
            parameters["allowed_merge_methods"].clone(),
        )
        .unwrap_or_else(|_| [MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase].into());
        json!(methods)
    });
    let checks = rules
        .get("required_status_checks")
        .map_or(Value::Null, |parameters| {
            let checks: BTreeSet<String> = parameters["required_status_checks"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|check| {
                    let app = check["integration_id"].as_u64().map(&app_name);
                    check_label(
                        check["context"].as_str().unwrap_or_default(),
                        app.as_deref(),
                    )
                })
                .collect();
            json!(checks)
        });

    let mut fields = Fields::new();
    let mut field = |name: &str, value: Value| fields.insert(name.to_string(), value);
    field("target", live["target"].clone());
    field("include", patterns("include"));
    field("exclude", patterns("exclude"));
    field(ENFORCEMENT, live[ENFORCEMENT].clone());
    field(
        "required_approvals",
        pull_request_parameter("required_approving_review_count"),
    );
    field(
        "dismiss_stale_reviews",
        pull_request_parameter("dismiss_stale_reviews_on_push"),
    );
    field(
        COPILOT_EXTRA_APPROVAL,
        pull_request_parameter(COPILOT_EXTRA_APPROVAL_PARAMETER),
    );
    field(MERGE_METHODS, merge_methods);
    field(REQUIRED_CHECKS, checks);
    for (name, rule) in FLAG_RULES {
        field(name, json!(rules.contains_key(rule)));
    }
    unmanaged_rules(&rules, &mut fields);

    let mut ruleset = Ruleset {
        fields,
        ..Ruleset::default()
    };
    match live["bypass_actors"].as_array() {
        Some(entries) => {
            ruleset.bypass = entries
                .iter()
                .filter_map(|entry| {
                    let mode = serde_json::from_value(entry["bypass_mode"].clone()).ok()?;
                    Some((ActorRef::from_live(entry), mode))
                })
                .collect();
        }
        // GitHub leaves the bypass list out unless the token can edit the ruleset.
        None => {
            ruleset.hidden_bypass = Some(HiddenBypass {
                count: None,
                caller_mode: caller_mode(&live["current_user_can_bypass"]),
                caller_is_release_app: false,
            });
        }
    }
    ruleset
}

/// A ruleset's `current_user_can_bypass` as `config.toml` writes a bypass
/// mode, with null for `never`, or `None` when it's missing.
fn caller_mode(current_user_can_bypass: &Value) -> Option<Value> {
    match current_user_can_bypass.as_str()? {
        "never" => Some(Value::Null),
        "pull_requests_only" => Some(json!(BypassMode::PullRequest)),
        // `always` and `exempt` are written the same way.
        _ => Some(current_user_can_bypass.clone()),
    }
}

/// Add a field for each live rule and rule parameter that `config.toml` has
/// no key for and that turns something on, so nothing a ruleset enforces goes unseen.
fn unmanaged_rules(rules: &BTreeMap<&str, &Value>, fields: &mut Fields) {
    for (&rule, &parameters) in rules {
        let managed: &[&str] = match rule {
            "pull_request" => &PULL_REQUEST_PARAMETERS,
            "required_status_checks" => &["required_status_checks"],
            _ if FLAG_RULES.iter().any(|(_, flag_rule)| *flag_rule == rule) => &[],
            _ => {
                let value = if is_set(parameters) {
                    parameters.clone()
                } else {
                    json!(true)
                };
                fields.insert(rule.to_string(), value);
                continue;
            }
        };
        for (parameter, value) in parameters.as_object().into_iter().flatten() {
            if !managed.contains(&parameter.as_str()) && is_set(value) {
                fields.insert(format!("{rule}.{parameter}"), value.clone());
            }
        }
    }
}

/// Report that the repository lacks the ruleset `decl` declares. It is critical
/// when the ruleset sets merge methods, as a differing one would be.
pub(crate) fn missing(decl: &RulesetDecl, report: &mut Report) {
    report
        .drift(DriftKind::Ruleset, &decl.name, "declared", "missing")
        .critical = decl.merge_methods.is_some();
}

/// Report that `field` of ruleset `name` differs.
fn field_drift<'a>(
    report: &'a mut Report,
    name: &str,
    field: String,
    expected: Value,
    actual: Value,
) -> &'a mut Drift {
    let drift = report.drift(DriftKind::Ruleset, name, expected, actual);
    drift.field = Some(field);
    drift
}

/// Report how ruleset `name` differs from `actual`, the live one. `expected` is
/// `None` when `config.toml` doesn't declare it.
///
/// `actor_name` names a live bypass actor, by its `config.toml` name where it has one.
pub(crate) fn diff(
    name: &str,
    expected: Option<&Ruleset>,
    actual: &Ruleset,
    actor_name: impl Fn(&ActorRef) -> String,
    report: &mut Report,
) {
    let absent = Ruleset::default();
    let one_sided = expected.is_none();
    let expected = expected.unwrap_or(&absent);
    let value =
        |ruleset: &Ruleset, field: &str| ruleset.fields.get(field).cloned().unwrap_or(Value::Null);

    if one_sided {
        report.drift(
            DriftKind::Ruleset,
            name,
            Value::Null,
            value(actual, ENFORCEMENT),
        );
    }
    let mut unread = expected.unread.clone();
    unread.extend(&actual.unread);
    for (item, needs) in &unread {
        report.unverified(format!("ruleset \"{name}\" {item}"), needs);
    }

    let fields: BTreeSet<&String> = expected.fields.keys().chain(actual.fields.keys()).collect();
    for field in fields {
        if unread.contains_key(field.as_str()) || (one_sided && field == ENFORCEMENT) {
            continue;
        }
        let (want, have) = (value(expected, field), value(actual, field));
        // Unset and off mean the same, so a ruleset on one side only shows what it turns on.
        if want == have || (!is_set(&want) && !is_set(&have)) {
            continue;
        }
        // Squash-only is what the release tooling needs, so allowing it where the file
        // sets no merge methods isn't critical.
        let critical = field == MERGE_METHODS && (is_set(&want) || have != json!(["squash"]));
        field_drift(report, name, field.clone(), want, have).critical = critical;
    }

    match &actual.hidden_bypass {
        None => diff_bypass(name, expected, actual, actor_name, report),
        Some(hidden) => diff_hidden_bypass(name, expected, hidden, actor_name, report),
    }
}

/// Report what can be told of a bypass list GitHub hid: whether its entry
/// count matches, and, when the caller is the release app, whether the release
/// app's mode does. Each declared entry these don't account for is listed as a
/// hidden bypass entry, so a list is verified only when it's empty or holds
/// just the release app.
fn diff_hidden_bypass(
    name: &str,
    expected: &Ruleset,
    hidden: &HiddenBypass,
    actor_name: impl Fn(&ActorRef) -> String,
    report: &mut Report,
) {
    let Some(count) = hidden.count else {
        report.unverified(
            format!("ruleset \"{name}\" {BYPASS_LIST}"),
            ADMINISTRATION_READ,
        );
        return;
    };
    let declared: Vec<(String, BypassMode)> = expected
        .bypass
        .iter()
        .map(|(actor, mode)| (actor_name(actor), *mode))
        .chain(
            expected
                .unresolved
                .iter()
                .map(|unresolved| (unresolved.actor.clone(), unresolved.mode)),
        )
        .collect();
    if count != declared.len() as u64 {
        field_drift(
            report,
            name,
            BYPASS_COUNT.into(),
            json!(declared.len()),
            json!(count),
        );
    }

    let release_app_mode = hidden
        .caller_mode
        .as_ref()
        .filter(|_| hidden.caller_is_release_app);
    if let Some(have) = release_app_mode {
        let want = declared
            .iter()
            .find_map(|(actor, mode)| (actor == RELEASE_APP).then_some(*mode));
        if json!(want) != *have {
            let field = format!("bypass {RELEASE_APP}");
            field_drift(report, name, field, json!(want), have.clone());
        }
    }
    for (actor, mode) in declared {
        if actor == RELEASE_APP && release_app_mode.is_some() {
            continue;
        }
        let mode = json!(mode);
        let mode = mode.as_str().unwrap_or_default();
        report.hidden_bypass(format!("ruleset \"{name}\" bypass entry {actor} ({mode})"));
    }
}

/// Report how the bypass lists differ.
///
/// A declared actor that couldn't be looked up can only match a live entry of
/// its own kind (app, team or user) that no other declared actor matches. Those
/// entries, and the actor, are unverified. When no such entry is left the actor
/// is certainly missing, which is drift. Every other entry, such as deploy keys
/// or a role, is compared as usual.
fn diff_bypass(
    name: &str,
    expected: &Ruleset,
    actual: &Ruleset,
    actor_name: impl Fn(&ActorRef) -> String,
    report: &mut Report,
) {
    let unresolved_of_type = |actor_type: &str| {
        expected
            .unresolved
            .iter()
            .find(|unresolved| unresolved.actor_type == actor_type)
    };
    let actors: BTreeSet<&ActorRef> = expected.bypass.keys().chain(actual.bypass.keys()).collect();
    for actor in actors {
        let want = expected.bypass.get(actor);
        let have = actual.bypass.get(actor);
        if want == have {
            continue;
        }
        let field = format!("bypass {}", actor_name(actor));
        match unresolved_of_type(&actor.actor_type) {
            Some(unresolved) if want.is_none() => {
                report.unverified(format!("ruleset \"{name}\" {field}"), unresolved.needs);
            }
            _ => {
                field_drift(report, name, field, json!(want), json!(have));
            }
        }
    }
    for unresolved in &expected.unresolved {
        let field = format!("bypass {}", unresolved.actor);
        let could_match = actual.bypass.keys().any(|actor| {
            actor.actor_type == unresolved.actor_type && !expected.bypass.contains_key(actor)
        });
        if could_match {
            report.unverified(format!("ruleset \"{name}\" {field}"), unresolved.needs);
        } else {
            field_drift(report, name, field, json!(unresolved.mode), Value::Null);
        }
    }
}

/// Whether `value` turns something on: `true`, non-zero or non-empty.
fn is_set(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(on) => *on,
        Value::Number(number) => number.as_f64() != Some(0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(members) => members.values().any(is_set),
    }
}
