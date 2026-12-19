use super::*;
use crate::config::{Issue, load_factory};

/// The factory with `workflows/w.toml` saying `text`: the workflow, or
/// what's wrong with the factory.
fn loaded(text: &str) -> Result<Workflow, Vec<String>> {
    let dir = forge_testkit::temp_factory();
    forge_testkit::write(dir.path(), "workflows/w.toml", text);
    match load_factory(dir.path()) {
        Ok(mut factory) => Ok(factory.workflows.remove("w").expect("it's there")),
        Err(issues) => Err(issues.into_iter().map(|i: Issue| i.message).collect()),
    }
}

/// `steps` after a `[workflow]` that works in a branch.
fn with_steps(steps: &str) -> Result<Workflow, Vec<String>> {
    loaded(&format!(
        "[workflow]\nid = \"w\"\nversion = 1\nworkspace = \"branch\"\n{steps}"
    ))
}

fn refused(steps: &str, said: &str) {
    match with_steps(steps) {
        Ok(workflow) => panic!("{steps}\nloaded: {workflow:?}"),
        Err(wrong) => assert!(
            wrong.iter().any(|w| w.contains(said)),
            "{steps}\nwanted {said:?} in {wrong:?}"
        ),
    }
}

const BUILD: &str = r#"[workflow]
id = "w"
version = 2
input = "card"
workspace = "branch"
budget_tokens = 2_000_000
attempts = 2

[[step]]
key = "spec"
kind = "bot"
bot = "product-owner"
instruction = "Write the spec."

[[step]]
key = "build"
kind = "bot"
bot = "developer"
needs = ["spec"]
attempts = 4

[[step]]
key = "tests"
kind = "check"
run = "tests"
commands = ["cargo test --locked"]
needs = ["build"]
on_fail = "retry:build"

[[step]]
key = "wording"
kind = "check"
run = "glossary_lint"

[[step]]
key = "pr"
kind = "system"
action = "open_pr"

[[step]]
key = "checks"
kind = "system"
action = "wait_checks"

[[step]]
key = "merge"
kind = "system"
action = "merge"
policy = "auto_merge"

[[step]]
key = "watch"
kind = "system"
action = "watch"
minutes = 30
on_regression = "revert"
"#;

/// A workflow with every kind of step loads, each step as it says, with
/// the workflow's attempts where a step gives none.
#[test]
fn a_workflow_loads_as_its_file_says() {
    let w = loaded(BUILD).expect("it loads");
    assert_eq!(
        (w.version, w.input, w.workspace),
        (2, Input::Card, Workspace::Branch)
    );
    assert_eq!(w.budget_tokens, Some(2_000_000));
    let keys: Vec<&str> = w.steps.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "spec", "build", "tests", "wording", "pr", "checks", "merge", "watch"
        ]
    );
    let step = |key: &str| &w.step(key).expect("a step").does;
    assert_eq!(
        *step("spec"),
        Does::Bot {
            bot: Slug::new("product-owner").unwrap(),
            instruction: "Write the spec.".into(),
            attempts: 2,
        }
    );
    assert!(
        matches!(step("build"), Does::Bot { attempts: 4, instruction, .. }
        if instruction.contains("`build`"))
    );
    assert_eq!(
        *step("tests"),
        Does::Check {
            check: Check::Tests {
                commands: vec!["cargo test --locked".into()]
            },
            attempts: 2,
            on_fail: OnFail::Retry(Slug::new("build").unwrap()),
        }
    );
    assert!(matches!(
        step("wording"),
        Does::Check {
            check: Check::GlossaryLint,
            on_fail: OnFail::Pause,
            ..
        }
    ));
    assert_eq!(
        *step("merge"),
        Does::System(System::Merge {
            policy: MergePolicy::AutoMerge
        })
    );
    assert_eq!(
        *step("watch"),
        Does::System(System::Watch {
            minutes: 30,
            on_regression: OnRegression::Revert
        })
    );
}

/// The spec's own example, Appendix B, loads as it's written there.
#[test]
fn the_spec_s_example_loads() {
    let spec = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/spec.md"));
    let appendix = spec.split("## Appendix B").nth(1).expect("Appendix B");
    let toml = appendix.split("```toml\n").nth(1).expect("its example");
    let toml = toml.split("```").next().expect("its end");
    let dir = forge_testkit::temp_factory();
    for bot in ["ops", "qa", "reviewer"] {
        let text = format!("[bot]\nid = \"{bot}\"\nname = \"{bot}\"\n");
        forge_testkit::write(dir.path(), &format!("bots/{bot}/bot.toml"), &text);
        forge_testkit::write(dir.path(), &format!("bots/{bot}/system.md"), "Work.");
    }
    forge_testkit::write(dir.path(), "workflows/heal-incident.toml", toml);
    let factory = load_factory(dir.path()).expect("it loads");
    let w = &factory.workflows["heal-incident"];
    assert_eq!(
        (w.input, w.workspace, w.steps.len()),
        (Input::Incident, Workspace::Branch, 10)
    );
    let prove = &w.step("prove").expect("prove").does;
    assert_eq!(
        *prove,
        Does::Check {
            check: Check::RegressionProof { commands: None },
            attempts: 3,
            on_fail: OnFail::Retry(Slug::new("fix").unwrap()),
        }
    );
}

/// What a workflow says about itself must hold.
#[test]
fn a_workflow_says_rightly_what_it_is() {
    let head = |rest: &str| {
        format!(
            "[workflow]\nid = \"w\"\n{rest}\n[[step]]\nkey = \"a\"\nkind = \"bot\"\nbot = \"developer\"\n"
        )
    };
    for (text, said) in [
        (head("version = 0"), "workflow.version must be at least 1"),
        (head("version = 1\nbudget_tokens = 0"), "workflow.budget_tokens must be at least 1"),
        (head("version = 1\nattempts = 0"), "workflow.attempts must be 1 to 10"),
        (head("version = 1\nattempts = 11"), "workflow.attempts must be 1 to 10"),
        (head("version = 1\ninput = \"mail\""), "unknown variant"),
        (head("version = 1\nworkspace = \"checkout\""), "unknown variant"),
        (head("version = 1\nowner = \"me\""), "unknown field"),
        ("[workflow]\nid = \"other\"\nversion = 1\n[[step]]\nkey = \"a\"\nkind = \"bot\"\nbot = \"developer\"\n".into(),
            "workflow.id `other` must match its file name"),
        ("[workflow]\nid = \"w\"\nversion = 1\n".into(), "give it a step"),
    ] {
        let wrong = loaded(&text).expect_err(&text);
        assert!(wrong.iter().any(|w| w.contains(said)), "{text}\nwanted {said:?} in {wrong:?}");
    }
    let many = (0..51)
        .map(|n| format!("[[step]]\nkey = \"s{n}\"\nkind = \"bot\"\nbot = \"developer\"\n"))
        .collect::<Vec<_>>()
        .concat();
    refused(&many, "at most 50 steps");
}

/// Steps run in order: one needs only steps before it, and a key is one
/// step's.
#[test]
fn a_step_needs_only_steps_before_it() {
    let bot = |key: &str, needs: &str| {
        format!(
            "[[step]]\nkey = \"{key}\"\nkind = \"bot\"\nbot = \"developer\"\nneeds = [{needs}]\n"
        )
    };
    refused(
        &(bot("a", "\"b\"") + &bot("b", "")),
        "step `a`: needs `b`, which isn't a step before it",
    );
    refused(&bot("a", "\"nowhere\""), "needs `nowhere`");
    refused(&bot("a", "\"a\""), "needs `a`");
    refused(
        &(bot("a", "") + &bot("a", "")),
        "step `a`: another step has this key",
    );
}

fn step(kind: &str, rest: &str) -> String {
    format!("[[step]]\nkey = \"s\"\nkind = \"{kind}\"\n{rest}\n")
}

/// A bot step names a bot of the factory, and takes only a bot step's keys.
#[test]
fn a_bot_step_says_its_bot() {
    let long = format!(
        "bot = \"developer\"\ninstruction = \"{}\"",
        "x".repeat(20_001)
    );
    for (rest, said) in [
        ("", "step `s`: name its bot"),
        ("bot = \"nobody\"", "`nobody` isn't a bot in bots/"),
        (
            "bot = \"developer\"\ninstruction = \"  \"",
            "instruction: say what",
        ),
        (long.as_str(), "longer than 20000"),
        (
            "bot = \"developer\"\nattempts = 0",
            "attempts must be 1 to 10",
        ),
        (
            "bot = \"developer\"\nrun = \"tests\"",
            "`run` isn't for kind = \"bot\"",
        ),
        (
            "bot = \"developer\"\naction = \"merge\"",
            "`action` isn't for kind = \"bot\"",
        ),
    ] {
        refused(&step("bot", rest), said);
    }
}

/// A check step names a check forged knows, with the commands a test check
/// runs, and goes back only to a bot step before it.
#[test]
fn a_check_step_says_its_check() {
    for (rest, said) in [
        ("", "name what it checks"),
        (
            "run = \"lint\"",
            "run: `lint` isn't one of tests, regression_proof",
        ),
        ("run = \"tests\"", "`tests` needs the commands"),
        (
            "run = \"tests\"\ncommands = []",
            "commands: name each command",
        ),
        (
            "run = \"tests\"\ncommands = [\" \"]",
            "commands: name each command",
        ),
        (
            "run = \"glossary_lint\"\ncommands = [\"x\"]",
            "`commands` isn't for run = \"glossary_lint\"",
        ),
        (
            "run = \"glossary_lint\"\nbot = \"developer\"",
            "`bot` isn't for kind = \"check\"",
        ),
        (
            "run = \"glossary_lint\"\non_fail = \"retry\"",
            "on_fail: `retry` isn't",
        ),
        (
            "run = \"glossary_lint\"\non_fail = \"retry:s\"",
            "on_fail: `retry:s` isn't",
        ),
        (
            "run = \"glossary_lint\"\npolicy = \"you\"",
            "`policy` isn't for kind = \"check\"",
        ),
        (
            "run = \"tests\"\ncommands = [\"cargo test 'oops\"]",
            "commands: `cargo test 'oops` can't be run:",
        ),
        (
            "run = \"tests\"\ncommands = [\"RUST_LOG=1 cargo test\"]",
            "commands: `RUST_LOG=1 cargo test` can't be run: nothing sets a variable",
        ),
    ] {
        refused(&step("check", rest), said);
    }
    let check = step("check", "run = \"glossary_lint\"").replace("\"s\"", "\"lint\"");
    let back = step("check", "run = \"glossary_lint\"\non_fail = \"retry:lint\"");
    refused(&(check + &back), "on_fail: `retry:lint` isn't");
}

/// A system step names an action forged knows, after the steps it needs,
/// and takes only that action's keys.
#[test]
fn a_system_step_says_its_action() {
    for (rest, said) in [
        ("", "name what forged does"),
        (
            "action = \"deploy\"",
            "action: `deploy` isn't one of open_pr",
        ),
        (
            "action = \"open_pr\"\nattempts = 2",
            "`attempts` isn't for kind = \"system\"",
        ),
        (
            "action = \"open_pr\"\npolicy = \"you\"",
            "`policy` isn't for action = \"open_pr\"",
        ),
        (
            "action = \"open_pr\"\nminutes = 3",
            "`minutes` isn't for action = \"open_pr\"",
        ),
        (
            "action = \"merge\"",
            "`merge` needs an `open_pr` step before it",
        ),
        (
            "action = \"wait_checks\"",
            "`wait_checks` needs an `open_pr` step before it",
        ),
        (
            "action = \"watch\"",
            "`watch` needs an `merge` step before it",
        ),
        (
            "action = \"revert\"",
            "`revert` needs an `merge` step before it",
        ),
    ] {
        refused(&step("system", rest), said);
    }
    let pr = step("system", "action = \"open_pr\"").replace("\"s\"", "\"pr\"");
    let merged = pr.clone() + &step("system", "action = \"merge\"").replace("\"s\"", "\"m\"");
    for (steps, said) in [
        (
            pr + &step("system", "action = \"merge\"\npolicy = \"bots\""),
            "policy: say `you` or `auto_merge`",
        ),
        (
            merged.clone() + &step("system", "action = \"watch\"\nminutes = 0"),
            "minutes must be 1 to 1440",
        ),
        (
            merged + &step("system", "action = \"watch\"\non_regression = \"panic\""),
            "on_regression: say `tell` or `revert`",
        ),
    ] {
        refused(&steps, said);
    }
}

/// What only a workflow that works in a branch can do, one with no
/// folder can't.
#[test]
fn only_a_workflow_in_a_branch_opens_a_pull_request() {
    for action in ["open_pr", "wait_checks", "merge", "revert"] {
        let text = format!(
            "[workflow]\nid = \"w\"\nversion = 1\n[[step]]\nkey = \"s\"\nkind = \"system\"\naction = \"{action}\"\n"
        );
        let wrong = loaded(&text).expect_err(action);
        let said = format!("`{action}` needs workspace = \"branch\"");
        assert!(wrong.iter().any(|w| w.contains(&said)), "{wrong:?}");
    }
}

/// A check checks the work on a run's branch, so only a workflow in a
/// branch has one.
#[test]
fn only_a_workflow_in_a_branch_checks_its_work() {
    for check in [
        "run = \"tests\"\ncommands = [\"make test\"]",
        "run = \"glossary_lint\"",
    ] {
        let text = format!(
            "[workflow]\nid = \"w\"\nversion = 1\n[[step]]\nkey = \"s\"\nkind = \"check\"\n{check}\n"
        );
        let wrong = loaded(&text).expect_err(check);
        let said = "needs workspace = \"branch\"";
        assert!(wrong.iter().any(|w| w.contains(said)), "{wrong:?}");
    }
}

/// A workflow is there as the versions you trust say: one edited on disk
/// since loads as it was, one added isn't there.
#[test]
fn workflows_are_only_the_verified_versions() {
    use crate::config::{Verified, guarded_files, load_factory_with};
    let dir = forge_testkit::temp_factory();
    let file = |id: &str, bot: &str| {
        format!(
            "[workflow]\nid = \"{id}\"\nversion = 1\n[[step]]\nkey = \"a\"\nkind = \"bot\"\nbot = \"{bot}\"\n"
        )
    };
    forge_testkit::write(
        dir.path(),
        "workflows/kept.toml",
        &file("kept", "developer"),
    );
    let verified: Verified = guarded_files(dir.path())
        .keys()
        .filter_map(|rel| Some((rel.clone(), std::fs::read(dir.path().join(rel)).ok()?)))
        .collect();
    forge_testkit::write(
        dir.path(),
        "workflows/kept.toml",
        &file("kept", "product-owner"),
    );
    forge_testkit::write(
        dir.path(),
        "workflows/added.toml",
        &file("added", "developer"),
    );
    let factory = load_factory_with(dir.path(), &verified).expect("it loads");
    let kept = factory.workflows.get("kept").expect("kept");
    assert!(matches!(&kept.steps[0].does, Does::Bot { bot, .. } if bot.as_str() == "developer"));
    assert!(!factory.workflows.contains_key("added"));
}

/// A gate (ADR 17) is a system step that takes nothing but its action, in
/// a workflow that works in a branch or in none.
#[test]
fn a_gate_is_a_step_you_approve() {
    let gate = step("system", "action = \"approve\"");
    let w = with_steps(&gate).expect("in a branch");
    assert_eq!(w.steps[0].does, Does::System(System::Approve));
    let text = format!("[workflow]\nid = \"w\"\nversion = 1\n{gate}");
    let w = loaded(&text).expect("in no folder");
    assert_eq!(w.steps[0].does, Does::System(System::Approve));
    for (rest, said) in [
        (
            "action = \"approve\"\npolicy = \"you\"",
            "`policy` isn't for action = \"approve\"",
        ),
        (
            "action = \"approve\"\nminutes = 3",
            "`minutes` isn't for action = \"approve\"",
        ),
        (
            "action = \"approve\"\nattempts = 2",
            "`attempts` isn't for kind = \"system\"",
        ),
    ] {
        refused(&step("system", rest), said);
    }
}
