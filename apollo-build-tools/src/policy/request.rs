//! Declared rulesets as GitHub's create and update endpoints take them

use super::file::RulesetDecl;
use super::ruleset::{Bypass, COPILOT_EXTRA_APPROVAL_PARAMETER, FLAG_RULES};
use serde_json::{Value, json};

/// A required check: its name, and the ID of the app that must report it, if any.
pub(crate) type CheckRef = (String, Option<u64>);

/// The body for `POST …/rulesets` or `PUT …/rulesets/{id}` that makes the
/// live ruleset match `decl`. `bypass` and `checks` carry the GitHub IDs of
/// the actors and check apps it names.
pub(crate) fn ruleset(decl: &RulesetDecl, bypass: &Bypass, checks: &[CheckRef]) -> Value {
    let prefix = match decl.target() {
        "tag" => "refs/tags/",
        _ => "refs/heads/",
    };
    let patterns = |patterns: &[String]| -> Vec<String> {
        patterns
            .iter()
            .map(|pattern| {
                // `~DEFAULT_BRANCH` and `~ALL` are GitHub keywords, not ref names.
                if pattern.starts_with('~') || pattern.starts_with("refs/") {
                    pattern.clone()
                } else {
                    format!("{prefix}{pattern}")
                }
            })
            .collect()
    };

    let mut rules = Vec::new();
    if let Some(methods) = &decl.merge_methods {
        let mut parameters = json!({
            "required_approving_review_count": decl.required_approvals.unwrap_or(0),
            "dismiss_stale_reviews_on_push": decl.dismiss_stale_reviews,
            "require_code_owner_review": false,
            "require_last_push_approval": false,
            "required_review_thread_resolution": false,
            "allowed_merge_methods": methods,
        });
        if let Some(extra) = decl.copilot_extra_approval {
            parameters[COPILOT_EXTRA_APPROVAL_PARAMETER] = json!(extra);
        }
        rules.push(json!({ "type": "pull_request", "parameters": parameters }));
    }
    if !checks.is_empty() {
        let checks: Vec<Value> = checks
            .iter()
            .map(|(name, app)| match app {
                Some(app) => json!({ "context": name, "integration_id": app }),
                None => json!({ "context": name }),
            })
            .collect();
        rules.push(json!({ "type": "required_status_checks", "parameters": {
            "required_status_checks": checks,
            "strict_required_status_checks_policy": false,
        } }));
    }
    for ((_, rule), enabled) in FLAG_RULES.into_iter().zip(decl.flags()) {
        if enabled {
            rules.push(json!({ "type": rule }));
        }
    }

    let bypass_actors: Vec<Value> = bypass
        .iter()
        .map(|(actor, mode)| {
            json!({ "actor_id": actor.id, "actor_type": actor.actor_type, "bypass_mode": mode })
        })
        .collect();

    json!({
        "name": decl.name,
        "target": decl.target(),
        "enforcement": "active",
        "conditions": { "ref_name": {
            "include": patterns(decl.patterns()),
            "exclude": patterns(&decl.exclude),
        } },
        "rules": rules,
        "bypass_actors": bypass_actors,
    })
}
