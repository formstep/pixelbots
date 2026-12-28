use super::*;
use crate::board::Column;
use crate::config::{Issue, load_factory};

/// The factory with `routines/watch.toml`: `[trigger]` and, after it,
/// `rest`.
fn loaded(trigger: &str, rest: &str) -> Result<Routine, Vec<String>> {
    let dir = forge_testkit::temp_factory();
    let toml = "[bot]\nid = \"stranger\"\nname = \"In no project\"\n";
    forge_testkit::write(dir.path(), "bots/stranger/bot.toml", toml);
    forge_testkit::write(dir.path(), "bots/stranger/system.md", "Look on.");
    let text = format!(
        "[routine]\nname = \"watch\"\n[trigger]\n{trigger}\n{}",
        if rest.is_empty() { ACTION } else { rest }
    );
    forge_testkit::write(dir.path(), "routines/watch.toml", &text);
    match load_factory(dir.path()) {
        Ok(mut factory) => Ok(factory.routines.remove("watch").expect("it's there")),
        Err(issues) => Err(issues.into_iter().map(|i: Issue| i.message).collect()),
    }
}

const ACTION: &str = "[action]\nbot = \"developer\"\ninstruction = \"Look at it.\"\n";

/// A routine runs as the versions you trust say: one edited on disk
/// since runs as it was, one added isn't there, and one deleted still is.
#[test]
fn routines_are_only_the_verified_versions() {
    use crate::config::{Verified, guarded_files, load_factory_with};
    let dir = forge_testkit::temp_factory();
    let file = |name: &str, instruction: &str| {
        format!(
            "[routine]\nname = \"{name}\"\n[trigger]\non = \"commit\"\n\
             [action]\nbot = \"developer\"\ninstruction = \"{instruction}\"\n"
        )
    };
    forge_testkit::write(
        dir.path(),
        "routines/kept.toml",
        &file("kept", "As trusted."),
    );
    forge_testkit::write(dir.path(), "routines/gone.toml", &file("gone", "Gone."));
    let mut verified: Verified = guarded_files(dir.path())
        .keys()
        .filter_map(|rel| Some((rel.clone(), std::fs::read(dir.path().join(rel)).ok()?)))
        .collect();
    assert!(verified.contains_key("routines/kept.toml"));
    forge_testkit::write(dir.path(), "routines/kept.toml", &file("kept", "Edited."));
    forge_testkit::write(dir.path(), "routines/added.toml", &file("added", "Added."));
    std::fs::remove_file(dir.path().join("routines/gone.toml")).expect("deleted");
    let factory = load_factory_with(dir.path(), &verified).expect("it loads");
    let names: Vec<&str> = factory.routines.keys().map(Slug::as_str).collect();
    assert_eq!(names, ["gone", "kept"]);
    assert_eq!(factory.routines["kept"].instruction, "As trusted.");

    verified.remove("routines/kept.toml");
    let factory = load_factory_with(dir.path(), &verified).expect("it loads");
    assert!(
        !factory.routines.contains_key("kept"),
        "on disk isn't enough"
    );
}

/// The folder's name before schema 3: what's left in it is said, whether
/// it's read from disk or from the versions in force, which never hold it.
#[test]
fn a_file_left_in_the_old_folder_is_refused_and_never_applies() {
    use crate::config::{guarded_files, is_guarded, load_factory_with};
    let text = format!("[routine]\nname = \"watch\"\n[trigger]\non = \"commit\"\n{ACTION}");
    for old in ["automations", "templates/retro/automations"] {
        let dir = forge_testkit::temp_factory();
        forge_testkit::write(
            dir.path(),
            "templates/retro/template.toml",
            "[template]\nname = \"retro\"\nauthor = \"Forge\"\nversion = \"1.0.0\"\n\
             description = \"Retros.\"\n",
        );
        let verified = guarded_files(dir.path())
            .keys()
            .filter_map(|rel| Some((rel.clone(), std::fs::read(dir.path().join(rel)).ok()?)))
            .collect();
        load_factory(dir.path()).expect("it loads without the old folder");
        let rel = format!("{old}/watch.toml");
        forge_testkit::write(dir.path(), &rel, &text);
        assert!(!is_guarded(&rel), "{rel} can't be trusted into force");
        assert!(!guarded_files(dir.path()).contains_key(&rel), "{rel}");
        for loaded in [
            load_factory(dir.path()),
            load_factory_with(dir.path(), &verified),
        ] {
            let issues = loaded.expect_err("refused");
            let said: Vec<String> = issues.iter().map(ToString::to_string).collect();
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].starts_with(&format!("{old}/: ")), "{said:?}");
            assert!(said[0].contains("since schema_version 3"), "{said:?}");
        }
    }
}

/// The tables' names before schema 3.
#[test]
fn a_table_named_as_before_is_refused_with_the_name_it_has_now() {
    let dir = forge_testkit::temp_factory();
    let text = format!("[automation]\nname = \"watch\"\n[trigger]\non = \"commit\"\n{ACTION}");
    forge_testkit::write(dir.path(), "routines/watch.toml", &text);
    let forge = dir.path().join("forge.toml");
    let before = std::fs::read_to_string(&forge).expect("forge.toml");
    std::fs::write(&forge, format!("{before}\n[automations]\nhost = \"m\"\n")).expect("written");
    let issues = load_factory(dir.path()).expect_err("refused");
    for (file, old, new) in [
        (
            "forge.toml",
            "`automations`",
            "it's `[routines]` since schema_version 3: rename it, and set schema_version to 3",
        ),
        (
            "routines/watch.toml",
            "`automation`",
            "it's `[routine]` since schema_version 3: rename it",
        ),
    ] {
        let said = issues.iter().find(|i| i.file == file).expect(file);
        let unknown = format!("unknown field {old}");
        assert!(said.message.contains(&unknown), "{said}");
        assert!(said.message.ends_with(new), "{said}");
    }
}

fn refused(trigger: &str, rest: &str, why: &str) {
    let said = loaded(trigger, rest).expect_err(trigger).join("; ");
    assert!(said.contains(why), "{trigger} {rest}: {said}");
}

#[test]
fn the_specs_example_loads() {
    let review = loaded(
        "on = \"commit\"\nbranches = [\"*\"]",
        r#"
            [action]
            bot = "developer"
            instruction = "Review the diff against the coding standards and the card's spec."
            [guards]
            once_per = "commit"
            daily_tokens = 200_000
            skip_if_author = ["lead"]
            "#,
    )
    .expect("it loads");
    assert_eq!(
        review.action,
        Action::Bot(Slug::new("developer").expect("an id"))
    );
    assert_eq!(review.guards.daily_tokens, Some(200_000));
    assert_eq!(review.guards.skip_if_author[0].as_str(), "lead");
    assert!(matches!(review.trigger, Trigger::Commit { .. }));
}

#[test]
fn each_kind_of_trigger_says_what_it_takes_and_has_a_default() {
    for (toml, trigger) in [
        (
            "on = \"commit\"",
            Trigger::Commit {
                branches: vec![Branches::new("*")],
            },
        ),
        (
            "on = \"pull_request\"",
            Trigger::PullRequest {
                on: vec![PullEvent::Opened, PullEvent::Updated],
            },
        ),
        (
            "on = \"pull_request\"\nevents = [\"reviewed\"]",
            Trigger::PullRequest {
                on: vec![PullEvent::Reviewed],
            },
        ),
        (
            "on = \"schedule\"\ncron = \"0 9 * * 1-5\"",
            Trigger::Schedule(Schedule::Cron("0 9 * * 1-5".parse().expect("a line"))),
        ),
        (
            "on = \"schedule\"\nat = \"2026-12-24T09:00\"",
            Trigger::Schedule(Schedule::At("2026-12-24T09:00".parse().expect("a time"))),
        ),
        (
            "on = \"error_source\"",
            Trigger::ErrorSource {
                levels: vec![Level::Error, Level::Fatal],
            },
        ),
        (
            "on = \"card\"\ncolumn = \"review\"",
            Trigger::Card {
                on: vec![CardEvent::Moved],
                to: Some(ToColumn::As(Column::Review)),
            },
        ),
        (
            "on = \"run_finished\"\nbot = \"developer\"\nstatus = [\"failed\"]",
            Trigger::RunFinished {
                bot: Some(Slug::new("developer").expect("a slug")),
                ended: vec![RunStatus::Failed],
            },
        ),
    ] {
        assert_eq!(loaded(toml, "").expect(toml).trigger, trigger, "{toml}");
    }
}

#[test]
fn a_file_that_couldnt_fire_as_written_is_refused_with_why() {
    for (trigger, rest, why) in [
        ("on = \"push\"", "", "unknown variant `push`"),
        (
            "on = \"commit\"\nbranch = \"x\"",
            "",
            "unknown field `branch`",
        ),
        ("on = \"commit\"\nbranches = []", "", "name a branch"),
        ("on = \"commit\"\nbranches = [\" \"]", "", "name a branch"),
        (
            "on = \"commit\"\ncron = \"0 9 * * *\"",
            "",
            "trigger.cron isn't for `on = \"commit\"`",
        ),
        (
            "on = \"card\"\nbranches = [\"x\"]",
            "",
            "trigger.branches isn't for `on = \"card\"`",
        ),
        ("on = \"schedule\"", "", "a cron line or one time"),
        (
            "on = \"schedule\"\ncron = \"0 9 * * *\"\nat = \"2026-12-24T09:00\"",
            "",
            "a cron line or one time",
        ),
        (
            "on = \"schedule\"\ncron = \"0 25 * * *\"",
            "",
            "trigger.cron: `25` isn't an hour",
        ),
        (
            "on = \"schedule\"\nat = \"tomorrow\"",
            "",
            "trigger.at: `tomorrow` isn't a time",
        ),
        (
            "on = \"card\"\nevents = [\"merged\"]",
            "",
            "`merged` isn't one of created, moved, assigned",
        ),
        ("on = \"card\"\nevents = []", "", "trigger.events: name one"),
        (
            "on = \"error_source\"\nlevels = []",
            "",
            "trigger.levels: name one",
        ),
        (
            "on = \"run_finished\"\nbot = \"nobody\"",
            "",
            "trigger.bot: `nobody` isn't a bot",
        ),
        (
            "on = \"run_finished\"\nstatus = [\"waiting\"]",
            "",
            "a finished run is never `waiting`",
        ),
    ] {
        refused(trigger, rest, why);
    }
}

/// The `prospects` board has columns of its own, `shop`'s the five, and
/// this Mac has no other project: nothing is known of its board.
#[test]
fn a_column_of_a_boards_own_is_named_with_its_project() {
    let own: Columns = "Found=backlog,Draft it=ready,To send=in_progress,Sent=review,Customer=done"
        .parse()
        .expect("columns");
    let columns = |project: &Slug| match project.as_str() {
        "prospects" => Some(&own),
        "shop" => Some(Columns::five()),
        _ => None,
    };
    let watching = |project: &str, column: &str| {
        let dir = forge_testkit::temp_factory();
        let text = format!(
            "[routine]\nname = \"watch\"\n[trigger]\non = \"card\"\n{project}\n\
             column = \"{column}\"\n{ACTION}"
        );
        forge_testkit::write(dir.path(), "routines/watch.toml", &text);
        let trigger = load_factory(dir.path()).and_then(|factory| {
            let nowhere = factory.waits_nowhere(columns);
            if nowhere.is_empty() {
                return Ok(factory.routines["watch"].trigger.clone());
            }
            Err(nowhere)
        });
        trigger.map_err(|issues| {
            assert!(issues.iter().all(|i| i.file == "routines/watch.toml"));
            issues.into_iter().map(|i| i.message).collect::<Vec<_>>()
        })
    };
    let prospects = "project = \"prospects\"";
    let at = |to| {
        Ok(Trigger::Card {
            on: vec![CardEvent::Moved],
            to: Some(to),
        })
    };
    let sent = ColumnId::new("sent").expect("an id");
    assert_eq!(watching(prospects, "sent"), at(ToColumn::One(sent.clone())));
    assert_eq!(
        watching("project = \"elsewhere\"", "sent"),
        at(ToColumn::One(sent))
    );
    // One of the five words is every column that acts as it, named or
    // not, on this board or any other.
    for project in [prospects, ""] {
        let done = ToColumn::As(Column::Done);
        assert_eq!(watching(project, "done"), at(done), "{project:?}");
    }
    for (project, column, why) in [
        (
            "",
            "sent",
            "`sent` isn't one of backlog, ready, in_progress, review, done; to name a board's \
             own column, name its `project` too",
        ),
        (
            "project = \"shop\"",
            "sent",
            "the board of `shop` has no column `sent`; it has backlog, ready, in_progress",
        ),
        (
            prospects,
            "called",
            "the board of `prospects` has no column `called`; it has found, draft-it, to-send, \
             sent, customer",
        ),
        (prospects, "To send", "`To send` can't be a column's id"),
    ] {
        let refused = watching(project, column).expect_err(why);
        assert_eq!(refused.len(), 1, "said once: {refused:?}");
        assert!(refused[0].contains(why), "{refused:?}");
    }
}

/// The factory with `workflows/heal.toml`, which starts from `input`,
/// and `routines/watch.toml` on `trigger` starting it with `rest`.
fn starting(input: &str, trigger: &str, rest: &str) -> Result<Routine, Vec<String>> {
    let look = "[[step]]\nkey = \"look\"\nkind = \"bot\"\nbot = \"developer\"\n\
                instruction = \"Look.\"\n";
    starting_with(input, look, trigger, rest)
}

fn starting_with(
    input: &str,
    steps: &str,
    trigger: &str,
    rest: &str,
) -> Result<Routine, Vec<String>> {
    let dir = forge_testkit::temp_factory();
    let workspace = if input == "none" { "none" } else { "branch" };
    let heal = format!(
        "[workflow]\nid = \"heal\"\nversion = 1\ninput = \"{input}\"\n\
         workspace = \"{workspace}\"\n{steps}"
    );
    forge_testkit::write(dir.path(), "workflows/heal.toml", &heal);
    let text = format!(
        "[routine]\nname = \"watch\"\n[trigger]\n{trigger}\n[action]\n\
         workflow = \"heal\"\n{rest}"
    );
    forge_testkit::write(dir.path(), "routines/watch.toml", &text);
    match load_factory(dir.path()) {
        Ok(mut factory) => Ok(factory.routines.remove("watch").expect("it's there")),
        Err(issues) => Err(issues.into_iter().map(|i: Issue| i.message).collect()),
    }
}

/// A workflow starts from what its trigger gives, and its file says
/// what each step does.
#[test]
fn a_routine_starts_a_workflow_that_starts_from_what_it_gives() {
    let heal = Action::Workflow(Slug::new("heal").expect("an id"));
    for (input, on) in [
        ("none", "on = \"schedule\"\ncron = \"0 9 * * *\""),
        ("none", "on = \"run_finished\""),
        ("card", "on = \"card\""),
        ("commit", "on = \"commit\""),
        ("commit", "on = \"pull_request\""),
        ("pull_request", "on = \"pull_request\""),
        ("incident", "on = \"error_source\""),
    ] {
        let loaded = starting(input, on, "").map(|a| (a.action, a.instruction));
        assert_eq!(
            loaded,
            Ok((heal.clone(), String::new())),
            "{input} from {on}"
        );
    }
    for (input, on, why) in [
        (
            "card",
            "on = \"commit\"",
            "`heal` starts from a card, and `on = \"commit\"` doesn't give one",
        ),
        (
            "commit",
            "on = \"card\"",
            "starts from a commit, and `on = \"card\"`",
        ),
        (
            "pull_request",
            "on = \"commit\"",
            "starts from a pull request",
        ),
        ("incident", "on = \"commit\"", "starts from an incident"),
    ] {
        let wrong = starting(input, on, "").expect_err(on);
        assert!(
            wrong.iter().any(|w| w.contains(why)),
            "{why:?} in {wrong:?}"
        );
    }
    let told = starting("none", "on = \"commit\"", "instruction = \"Fix it.\"\n");
    let wrong = told.expect_err("told");
    assert!(
        wrong
            .iter()
            .any(|w| w.contains("the workflow's file says what each step does")),
        "{wrong:?}"
    );
}

/// A pull request's commit may be anyone's: no routine on one starts
/// a workflow whose check would run their code unasked. On a commit, or
/// with only bots' steps, whose commands are ruled, it starts.
#[test]
fn no_pull_request_starts_a_workflow_that_runs_its_code_in_a_check() {
    let tests = "[[step]]\nkey = \"test\"\nkind = \"check\"\nrun = \"tests\"\n\
                 commands = [\"cargo test\"]\n";
    let proof = "[[step]]\nkey = \"proof\"\nkind = \"check\"\nrun = \"regression_proof\"\n\
                 commands = [\"cargo test\"]\n";
    let lint = "[[step]]\nkey = \"lint\"\nkind = \"check\"\nrun = \"glossary_lint\"\n";
    for steps in [tests, proof] {
        for input in ["pull_request", "commit"] {
            let wrong = starting_with(input, steps, "on = \"pull_request\"", "").expect_err(steps);
            assert!(
                wrong.iter().any(|w| w.contains(
                    "runs commands in a check, which `on = \"pull_request\"` would run on \
                     anyone's pull request with no ask"
                )),
                "{wrong:?}"
            );
        }
        starting_with("commit", steps, "on = \"commit\"", "").expect("on a commit");
    }
    starting_with("pull_request", lint, "on = \"pull_request\"", "")
        .expect("a lint reads the diff and runs nothing");
}

#[test]
fn an_action_or_a_guard_that_names_nothing_real_is_refused() {
    let guards = |guards: &str| format!("{ACTION}[guards]\n{guards}\n");
    for (trigger, rest, why) in [
        (
            "on = \"commit\"",
            "[action]\ninstruction = \"x\"",
            "give it a bot or a workflow",
        ),
        (
            "on = \"commit\"",
            "[action]\nbot = \"nobody\"\ninstruction = \"x\"",
            "`nobody` isn't a bot",
        ),
        (
            "on = \"commit\"",
            "[action]\nworkflow = \"heal\"\ninstruction = \"x\"",
            "there's no workflow `heal`",
        ),
        (
            "on = \"commit\"",
            "[action]\nbot = \"developer\"\ninstruction = \" \"",
            "say what the bot should do",
        ),
        (
            "on = \"commit\"",
            &guards("once_per = \"day\""),
            "`day` isn't what `on = \"commit\"` counts by; use \"commit\"",
        ),
        (
            "on = \"card\"",
            &guards("once_per = \"commit\""),
            "use \"change\" or \"card\"",
        ),
        (
            "on = \"commit\"",
            &guards("daily_tokens = 0"),
            "daily_tokens must be at least 1",
        ),
        (
            "on = \"commit\"",
            &guards("skip_if_author = [\"nobody\"]"),
            "skip_if_author: `nobody` isn't a bot",
        ),
    ] {
        refused(trigger, rest, why);
    }
    let long = format!(
        "[action]\nbot = \"developer\"\ninstruction = \"{}\"",
        "a".repeat(20_001)
    );
    refused("on = \"commit\"", &long, "longer than 20000");
}

/// Where its runs write follows from what they're about: a file that still
/// names a channel is told so.
#[test]
fn a_channel_it_names_is_refused_with_what_decides_instead() {
    let to_ops = "[action]\nbot = \"developer\"\nchannel = \"ops\"\ninstruction = \"x\"";
    refused("on = \"commit\"", to_ops, "unknown field `channel`");
    refused(
        "on = \"commit\"",
        to_ops,
        "its runs write on the card they're about, else in its project: remove it",
    );
}

#[test]
fn its_name_is_its_files() {
    let dir = forge_testkit::temp_factory();
    let text = format!("[routine]\nname = \"other\"\n[trigger]\non = \"commit\"\n{ACTION}");
    forge_testkit::write(dir.path(), "routines/watch.toml", &text);
    let issues = load_factory(dir.path()).expect_err("a name of its own");
    assert!(
        issues[0].message.contains("must match its file name"),
        "{issues:?}"
    );
}

#[test]
fn backlog_picks_need_an_explicit_pool_board_and_bot() {
    let valid = "on = \"backlog\"\nproject = \"shop\"\nlabel = \"develop\"";
    let routine = loaded(valid, "").unwrap();
    assert_eq!(routine.trigger.name(), "backlog");
    assert!(routine.trigger.words().contains("develop"));
    assert_eq!(
        crate::routine::happened("backlog:42"),
        "card #42 from Backlog"
    );
    refused(
        "on = \"backlog\"\nlabel = \"develop\"",
        "",
        "trigger.project",
    );
    refused("on = \"backlog\"\nproject = \"shop\"", "", "trigger.label");
    for bad in ["", "   ", "area:docs"] {
        refused(&valid.replace("develop", bad), "", "trigger.label");
    }
    refused("on = \"card\"\nlabel = \"develop\"", "", "trigger.label");
    refused(valid, "[action]\nworkflow = \"build\"", "needs action.bot");
    refused(
        &format!("{valid}\ncolumn = \"ready\""),
        "",
        "trigger.column",
    );
}
