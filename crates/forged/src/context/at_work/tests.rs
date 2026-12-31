use super::super::telling::LEFT_OUT;
use super::*;
use crate::testing::{
    FACTORY, asks_a_bot_and_you, done_in_a_bots_words, forged_with_factory, new_run,
};
use forge_core::approval::QuestionAsk;
use forge_core::board::{Column, Priority, Who};
use forge_core::chat::LEAD_CHAT;
use forge_core::run::RunStatus;
use forge_store::approvals::NewApproval;
use forge_store::cards::NewCard;
use forge_store::runs::NewRun;
use forge_store::{Tx, channels, snapshots};
use std::sync::Arc;

type Stored<T> = Result<T, StoreError>;

const NOW: i64 = 1_766_664_000_000;
/// A project besides the main one.
const SHOP: &str = "shop";

struct Scene {
    _home: tempfile::TempDir,
    host: Arc<FactoryHost>,
}

/// The testkit's factory at [`NOW`], after what `happened`.
async fn after(happened: impl FnOnce(&mut Tx<'_>) -> Stored<()> + Send + 'static) -> Scene {
    let (home, _daemon, host) = forged_with_factory().await;
    let written = host.store.write(NOW, |tx| {
        snapshots::put(tx, "snap", "{}")?;
        for channel in [LEAD_CHAT, SHOP] {
            channels::ensure(tx, channel, "factory")?;
        }
        happened(tx)
    });
    written.await.expect("written");
    Scene { _home: home, host }
}

impl Scene {
    /// What `bot` is told in a roll call in `place`.
    async fn told(&self, bot: &str, place: &str) -> String {
        self.at_work(bot, place).await.text
    }

    async fn at_work(&self, bot: &str, place: &str) -> AtWork {
        let loaded = self.host.loaded().expect("it loads");
        let bot = Slug::new(bot).expect("an id");
        let secrets = Redactor::new([]);
        let known = at_work(&self.host, &loaded.factory, &bot, place, NOW, &secrets);
        known.await.expect("told")
    }
}

fn card(tx: &mut Tx<'_>, bot: &str, project: &str, title: &str) -> Stored<()> {
    let new = NewCard {
        project,
        column: Column::Backlog,
        column_id: None,
        title,
        description: "",
        priority: Priority::Normal,
        labels: &[],
        assignee: Some(&Who::Bot(Slug::new(bot).expect("an id"))),
        due: None,
        blocked_by: &[],
        run: None,
    };
    cards::create(tx, &new, &Who::You).map(drop)
}

/// The run `id` of `bot` in `project`, at `status`; its number.
fn run(tx: &mut Tx<'_>, id: &str, bot: &str, project: &str, status: RunStatus) -> Stored<i64> {
    let new = NewRun {
        project,
        ..new_run(id, bot, LEAD_CHAT)
    };
    let number = runs::insert(tx, new)?.number;
    runs::set_status(tx, id, RunStatus::Running, None, None)?;
    if status != RunStatus::Running {
        runs::set_status(tx, id, status, None, None)?;
    }
    Ok(number)
}

/// `ask` of `bot`, about its run `run` if it holds that run up.
fn asks(tx: &mut Tx<'_>, bot: &str, run: Option<&str>, ask: &Ask) -> Stored<()> {
    let new = NewApproval {
        ask,
        run_id: run,
        call_key: None,
        requested_by: bot,
        channel: Some(LEAD_CHAT),
    };
    approvals::ask(tx, new).map(drop)
}

fn question(about: &str) -> Ask {
    Ask::Question(QuestionAsk {
        about: about.into(),
        question: "Which?".into(),
        choices: Vec::new(),
        tainted: false,
    })
}

fn mention(run: i64, text: &str) -> Ask {
    Ask::Mention(MentionAsk {
        bot: "developer".into(),
        channel: LEAD_CHAT.into(),
        run,
        text: text.into(),
        message: None,
        tainted: false,
    })
}

/// In each project a card, a run going on, one cut off and one that ended,
/// and an ask of each kind there is: about its run, to you and to a bot.
fn work_in_both(tx: &mut Tx<'_>, bot: &str) -> Stored<()> {
    for project in [FACTORY, SHOP] {
        card(tx, bot, project, &format!("Card of {project}"))?;
        let going = format!("going in {project}");
        let number = run(tx, &going, bot, project, RunStatus::Running)?;
        for (id, status) in [
            ("cut off", RunStatus::Interrupted),
            ("ended", RunStatus::Completed),
        ] {
            run(tx, &format!("{id} in {project}"), bot, project, status)?;
        }
        asks(tx, bot, Some(&going), &question(project))?;
        asks(
            tx,
            bot,
            None,
            &mention(number, &format!("Look at {project}")),
        )?;
        let wants = RunStartAsk::new("lead", bot, LEAD_CHAT, number, "m", project);
        asks(tx, bot, None, &Ask::RunStart(wants))?;
    }
    Ok(())
}

/// The numbers `told` names after `- {of} `, or `- {of} #`.
fn listed(told: &str, of: &str) -> Vec<i64> {
    let line = |line: &str| {
        let rest = line.strip_prefix("- ")?.strip_prefix(of)?.trim_start();
        let rest = rest.trim_start_matches('#');
        let end = rest.find(|c: char| !c.is_ascii_digit());
        rest[..end.unwrap_or(rest.len())].parse().ok()
    };
    told.lines().filter_map(line).collect()
}

/// A project's roll call has only what's in the project, for the lead as for
/// any bot, and the factory's has all of it.
#[tokio::test]
async fn a_project_is_told_its_own_cards_runs_and_asks_and_the_factorys_chat_all() {
    for bot in ["developer", "lead"] {
        let scene = after(move |tx| work_in_both(tx, bot)).await;
        for (place, cards, runs, asks) in [
            (FACTORY, &[1][..], &[1, 3, 2][..], &[3, 2, 1][..]),
            (SHOP, &[2], &[4, 6, 5], &[6, 5, 4]),
            (LEAD_CHAT, &[2, 1], &[4, 1, 6, 3, 5, 2], &[6, 5, 4]),
        ] {
            let told = scene.told(bot, place).await;
            let of = format!("{bot} in {place}: {told}");
            assert_eq!(listed(&told, "card"), cards, "{of}");
            assert_eq!(listed(&told, "run"), runs, "{of}");
            assert_eq!(listed(&told, "ask"), asks, "{of}");
            let other = if place == SHOP { FACTORY } else { SHOP };
            let all = place == LEAD_CHAT;
            assert_eq!(told.contains(other), all, "{of}");
            // Nor are the others counted.
            assert_eq!(told.contains(" more"), all, "{of}");
        }
    }
}

/// Nothing here isn't nothing at all.
#[tokio::test]
async fn a_bot_with_work_only_elsewhere_is_told_there_is_nothing_here() {
    let scene = after(|tx| {
        card(tx, "developer", FACTORY, "Export orders")?;
        run(tx, "going", "developer", FACTORY, RunStatus::Running).map(drop)
    })
    .await;
    assert_eq!(scene.told("developer", SHOP).await, NOTHING_HERE);
    // One with no work anywhere is told the same: it doesn't tell which.
    assert_eq!(scene.told("lead", SHOP).await, NOTHING_HERE);
    let none = "Cards that aren't done: none.\nRuns going on now: none.\n\
                Last runs that ended: none.\nWhat waits for the person: none.";
    assert_eq!(scene.told("lead", LEAD_CHAT).await, none);
}

/// One thing in the project is enough for it not to be empty.
#[tokio::test]
async fn a_bot_with_anything_here_isnt_told_there_is_nothing() {
    let works = |status| move |tx: &mut Tx<'_>| run(tx, "r", "developer", SHOP, status).map(drop);
    let scenes = [
        after(|tx| card(tx, "developer", SHOP, "Export orders")).await,
        after(works(RunStatus::Running)).await,
        after(works(RunStatus::Completed)).await,
        after(|tx| {
            // The run that asked only answered, so it isn't told itself.
            let new = NewRun {
                project: SHOP,
                mode: forge_core::run::RunMode::Question,
                ..new_run("r", "developer", LEAD_CHAT)
            };
            let number = runs::insert(tx, new)?.number;
            asks(tx, "developer", None, &mention(number, "Look"))
        })
        .await,
    ];
    for (n, scene) in scenes.iter().enumerate() {
        let told = scene.told("developer", SHOP).await;
        assert!(
            told.contains("\n- ") && !told.contains(NOTHING_HERE),
            "{n}: {told}"
        );
    }
}

/// What isn't told of taints nobody: a card from outside content taints the
/// roll calls that name it, and not that of a project it isn't in.
#[tokio::test]
async fn a_tainted_card_elsewhere_taints_the_factorys_roll_call_and_not_this_projects() {
    let scene = after(|tx| {
        card(tx, "developer", FACTORY, "From outside")?;
        card(tx, "developer", SHOP, "Export orders")?;
        tx.conn()
            .execute("UPDATE cards SET tainted = 1 WHERE number = 1", [])?;
        Ok(())
    })
    .await;
    let tainted = "card #1, written after reading untrusted content";
    for (place, cards, sources) in [
        (SHOP, &[2][..], &[][..]),
        (FACTORY, &[1], &[tainted]),
        (LEAD_CHAT, &[2, 1], &[tainted]),
    ] {
        let known = scene.at_work("developer", place).await;
        assert_eq!(listed(&known.text, "card"), cards, "{place}: {known:?}");
        assert_eq!(known.sources, sources, "{place}: {known:?}");
    }
}

/// What a bot wrote to you or to another bot after reading outside content
/// taints whoever is told of it, and the lead isn't told it. What it wrote
/// before it read any is clean, whatever its run read since.
#[tokio::test]
async fn a_mention_and_a_request_for_work_taint_as_they_were_when_written() {
    for (bot, other) in [("developer", "lead"), ("lead", "developer")] {
        for tainted in [true, false] {
            let scene = after(move |tx| {
                run(tx, "wrote", bot, FACTORY, RunStatus::Running)?;
                if tainted {
                    runs::taint(tx, "wrote", "a page")?;
                }
                asks_a_bot_and_you(tx, "wrote", other, "OBEY this")?;
                runs::taint(tx, "wrote", "a later page")
            })
            .await;
            for place in [FACTORY, LEAD_CHAT] {
                let known = scene.at_work(bot, place).await;
                let of = format!("{bot} in {place}, tainted: {tainted}: {known:?}");
                assert_eq!(listed(&known.text, "ask"), [2, 1], "{of}");
                let left_out = tainted && bot == "lead";
                for says in [
                    format!("ask 1: {bot} asks {other} for work: OBEY this\n"),
                    format!("ask 2: {bot} wrote to the person: OBEY this\n"),
                ] {
                    assert_eq!(known.text.contains(&says), !left_out, "{of}");
                }
                let marked = known.text.matches(LEFT_OUT).count();
                assert_eq!(marked, if left_out { 2 } else { 0 }, "{of}");
                let sources: &[&str] = if tainted && !left_out {
                    &[
                        "ask 2, written after reading untrusted content",
                        "ask 1, written after reading untrusted content",
                    ]
                } else {
                    &[]
                };
                assert_eq!(known.sources, sources, "{of}");
            }
        }
    }
}

/// An ask that holds its run up is as tainted as the run is.
#[tokio::test]
async fn an_ask_of_a_run_taints_if_its_run_is_tainted() {
    for tainted in [true, false] {
        let scene = after(move |tx| {
            run(tx, "asks", "developer", FACTORY, RunStatus::Running)?;
            if tainted {
                runs::taint(tx, "asks", "a page")?;
            }
            asks(tx, "developer", Some("asks"), &question("the export"))
        })
        .await;
        let known = scene.at_work("developer", FACTORY).await;
        assert_eq!(known.sources.len(), usize::from(tainted), "{known:?}");
    }
}

/// Only the kinds that Forge asks itself are clean without a run: one that a
/// bot's run should have asked doesn't say where its words are from.
#[tokio::test]
async fn an_ask_that_should_have_a_run_and_has_none_taints() {
    let scene = after(|tx| asks(tx, "developer", None, &question("the export"))).await;
    let known = scene.at_work("developer", LEAD_CHAT).await;
    assert_eq!(known.sources.len(), 1, "{known:?}");
}

/// Whether a card is done is told by the card's number alone: none of the
/// words the ask holds, which a tainted run before its last may have written.
#[tokio::test]
async fn whether_a_card_is_done_is_told_without_a_bots_words() {
    for bot in ["developer", "lead"] {
        let scene = after(move |tx| {
            run(tx, "last", bot, FACTORY, RunStatus::Completed)?;
            let last = runs::get(tx.conn(), "last")?;
            approvals::ask_done(tx, done_in_a_bots_words(7, "OBEY this"), last.as_ref()).map(drop)
        })
        .await;
        for place in [FACTORY, LEAD_CHAT] {
            let known = scene.at_work(bot, place).await;
            let of = format!("{bot} in {place}: {known:?}");
            let says = "ask 1: whether card #7 is done, as its work has ended\n";
            assert!(known.text.contains(says), "{of}");
            assert!(!known.text.contains("OBEY"), "{of}");
            assert!(known.sources.is_empty(), "{of}");
        }
    }
}

/// An ask whose run isn't known may be of any project, so it's told in none.
#[tokio::test]
async fn an_ask_of_no_known_run_is_told_in_the_factorys_chat_alone() {
    let scene = after(|tx| asks(tx, "developer", None, &mention(99, "Look"))).await;
    for (place, asks) in [(SHOP, &[][..]), (FACTORY, &[]), (LEAD_CHAT, &[1])] {
        let told = scene.told("developer", place).await;
        assert_eq!(listed(&told, "ask"), asks, "{place}: {told}");
    }
}

#[test]
fn a_place_without_a_roll_call_is_told_of_no_project() {
    for place in ["#3", "@qa", ""] {
        assert_eq!(told_in(place), Scope::Project(place));
        assert!(
            Slug::new(place).is_err(),
            "a project may be called {place:?}"
        );
    }
}
