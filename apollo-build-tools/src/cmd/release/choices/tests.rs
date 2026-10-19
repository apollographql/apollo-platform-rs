use super::*;
use crate::workspace::fixtures::{CrateBuilder, feat, fix};
use std::collections::{BTreeSet, HashMap};

/// `crate-a` has a feature, so it suggests a pre-1.0 minor bump, which brings in
/// `crate-b` (it depends on `crate-a`). `crate-a-derive` has a fix and
/// `crate-a-extra` has never been released, so both are offered as related crates.
fn workspace() -> Workspace {
    Workspace::from_crates(vec![
        CrateBuilder::new("crate-a").commit(feat("new API")).build(),
        CrateBuilder::new("crate-a-derive")
            .commit(fix("span"))
            .build(),
        CrateBuilder::new("crate-a-extra").no_last_tag().build(),
        CrateBuilder::new("crate-b")
            .pinned_dep("crate-a", "crate-a@0.1.0")
            .build(),
    ])
}

/// Answers prompts from a script, as a person at the terminal would.
#[derive(Default)]
struct Script {
    include: Vec<&'static str>,
    bumps: HashMap<&'static str, Option<BumpLevel>>,
    /// Press Enter on every bump question.
    defaults: bool,
}

impl Ask for Script {
    fn include(&mut self, related: &[RelatedCrate]) -> Result<Vec<String>> {
        if self.defaults {
            return Ok(related.iter().map(|r| r.name.clone()).collect());
        }
        Ok(self.include.iter().map(|name| name.to_string()).collect())
    }

    fn bump(&mut self, question: &BumpQuestion) -> Result<Option<BumpLevel>> {
        if self.defaults {
            return Ok(question.default_answer());
        }
        Ok(*self
            .bumps
            .get(question.crate_name.as_str())
            .unwrap_or_else(|| panic!("unexpected question for {}", question.crate_name)))
    }
}

fn plan(
    args: &ChoiceArgs,
    interactivity: Interactivity,
    ask: &mut dyn Ask,
) -> Result<BTreeSet<String>> {
    let workspace = workspace();
    let mut choices = Choices::new(args, interactivity, ask);
    let mut plan = choices.plan(&workspace, "crate-a")?;
    choices.versions(&workspace, &mut plan)?;
    choices.finish()?;
    Ok(plan
        .releases
        .iter()
        .map(|r| format!("{}@{}", r.name, r.new_version))
        .collect())
}

fn args(flags: &[&str]) -> ChoiceArgs {
    #[derive(clap::Parser)]
    struct Cli {
        #[command(flatten)]
        choices: ChoiceArgs,
    }
    let cli: Cli =
        clap::Parser::try_parse_from(std::iter::once("test").chain(flags.iter().copied()))
            .expect("valid flags");
    cli.choices
}

fn missing(error: miette::Report) -> MissingAnswers {
    match error.downcast::<MissingAnswers>() {
        Ok(missing) => missing,
        Err(other) => panic!("expected missing answers, got: {other}"),
    }
}

#[test]
fn answers_given_at_the_terminal_and_as_flags_give_the_same_plan() {
    let cases: [(Script, &[&str]); 2] = [
        // A patch for crate-a no longer needs crate-b; crate-a-extra is declined.
        (
            Script {
                include: vec!["crate-a-derive"],
                bumps: HashMap::from([
                    ("crate-a", Some(BumpLevel::Patch)),
                    ("crate-a-derive", Some(BumpLevel::Minor)),
                ]),
                ..Script::default()
            },
            &[
                "--include",
                "crate-a-derive",
                "--exclude",
                "crate-a-extra",
                "--bump",
                "patch",
                "--bump",
                "crate-a-derive=minor",
            ],
        ),
        // A major bump keeps crate-b; both related crates are included, then
        // skipped, which flags say with --exclude alone.
        (
            Script {
                include: vec!["crate-a-derive", "crate-a-extra"],
                bumps: HashMap::from([
                    ("crate-a", Some(BumpLevel::Major)),
                    ("crate-a-derive", None),
                    ("crate-a-extra", None),
                    ("crate-b", Some(BumpLevel::Minor)),
                ]),
                ..Script::default()
            },
            &[
                "--bump",
                "crate-a=major",
                "--exclude",
                "crate-a-derive",
                "--exclude",
                "crate-a-extra",
                "--bump",
                "crate-b=minor",
            ],
        ),
    ];

    for (mut script, flags) in cases {
        let asked = plan(&ChoiceArgs::default(), Interactivity::Prompt, &mut script).unwrap();
        let flagged = plan(
            &args(flags),
            Interactivity::FlagsOnly,
            &mut Script::default(),
        )
        .unwrap();
        assert_eq!(asked, flagged, "flags: {flags:?}");
    }
}

#[test]
fn yes_gives_the_plan_pressing_enter_at_every_question_gives() {
    let mut enter = Script {
        defaults: true,
        ..Script::default()
    };
    let asked = plan(&ChoiceArgs::default(), Interactivity::Prompt, &mut enter).unwrap();
    let yes = plan(
        &args(&["--yes"]),
        Interactivity::AcceptDefaults,
        &mut Script::default(),
    )
    .unwrap();

    assert_eq!(asked, yes);
    assert_eq!(
        yes,
        BTreeSet::from([
            "crate-a@0.2.0".to_string(),
            "crate-a-derive@0.1.1".to_string(),
            "crate-b@0.1.1".to_string(),
        ])
    );
}

#[test]
fn without_a_terminal_every_unanswered_question_is_named() {
    let error = plan(
        &ChoiceArgs::default(),
        Interactivity::FlagsOnly,
        &mut Script::default(),
    )
    .unwrap_err();

    assert_eq!(
        missing(error),
        MissingAnswers {
            flags: vec![
                "--include crate-a-derive or --exclude crate-a-derive".into(),
                "--include crate-a-extra or --exclude crate-a-extra".into(),
                "--bump crate-a-extra=<patch|minor|major> or --exclude crate-a-extra".into(),
                "--bump crate-a-derive=<patch|minor|major> or --exclude crate-a-derive".into(),
                "--bump crate-a=<patch|minor|major>".into(),
                "--bump crate-b=<patch|minor|major>".into(),
            ],
            defaults: true,
        }
    );
}

#[test]
fn without_a_terminal_only_the_questions_flags_leave_open_are_named() {
    let flags = args(&[
        "--exclude",
        "crate-a-extra",
        "--include",
        "crate-a-derive",
        "--bump",
        "patch",
    ]);
    let error = plan(&flags, Interactivity::FlagsOnly, &mut Script::default()).unwrap_err();

    assert_eq!(
        missing(error).flags,
        ["--bump crate-a-derive=<patch|minor|major> or --exclude crate-a-derive"]
    );
}

#[test]
fn version_answers_every_bump_question() {
    let flags = args(&[
        "--version",
        "1.0.0",
        "--exclude",
        "crate-a-derive",
        "--exclude",
        "crate-a-extra",
    ]);
    let versions = plan(&flags, Interactivity::FlagsOnly, &mut Script::default()).unwrap();

    assert!(versions.contains("crate-a@1.0.0"), "{versions:?}");
}

#[test]
fn a_crate_the_release_needs_cant_be_excluded() {
    let flags = args(&["--yes", "--exclude", "crate-b"]);
    let error = plan(
        &flags,
        Interactivity::AcceptDefaults,
        &mut Script::default(),
    )
    .unwrap_err();

    assert_eq!(
        error.to_string(),
        "--exclude crate-b: the release can't leave crate-b out"
    );
}

#[test]
fn flags_naming_crates_outside_the_release_are_refused() {
    for (flags, expected) in [
        (
            &["--yes", "--bump", "crate-z=minor"][..],
            "--bump crate-z=…: crate-z isn't in this release",
        ),
        (
            &["--yes", "--exclude", "crate-z"][..],
            "--exclude crate-z: crate-z isn't a crate this release can leave out",
        ),
        (
            &["--yes", "--include", "crate-b"][..],
            "--include crate-b: crate-b isn't a related crate with unreleased changes. Related crates: crate-a-derive, crate-a-extra",
        ),
        (
            &["--yes", "--exclude", "crate-a"][..],
            "--exclude crate-a: crate-a is the crate being released",
        ),
    ] {
        let error = plan(
            &args(flags),
            Interactivity::AcceptDefaults,
            &mut Script::default(),
        )
        .unwrap_err();
        assert_eq!(error.to_string(), expected);
    }
}

#[test]
fn bump_takes_a_level_with_or_without_a_crate() {
    assert_eq!(
        "minor".parse::<BumpAnswer>().unwrap(),
        BumpAnswer {
            crate_name: None,
            level: BumpLevel::Minor
        }
    );
    assert_eq!(
        "crate-b=major".parse::<BumpAnswer>().unwrap(),
        BumpAnswer {
            crate_name: Some("crate-b".into()),
            level: BumpLevel::Major
        }
    );
    assert!("crate-b=huge".parse::<BumpAnswer>().is_err());
}
