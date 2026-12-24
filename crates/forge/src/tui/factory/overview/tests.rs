use super::{DONE, FAILED, Group, HOUR, NEXT, NOW, is_spent};
use crate::tui::app::{App, Msg};
use crate::tui::factory::Item;
use crate::tui::keys::tests::{run, with_bots};
use crate::tui::routines::RoutinesMsg;
use crate::tui::settings::lines::tests::routine;
use crate::tui::view::factory::tests::{acme, noon, usage};
use forge_proto::{RoutineInfo, RoutineList, RoutineSwitch, RunStatus, RunSummary};

/// The runs in `group` at noon, of an app that has only `runs`.
fn numbers(runs: Vec<RunSummary>, group: Group) -> Vec<u64> {
    let mut app = with_bots();
    app.update(Msg::Runs(runs));
    let number = |item| match item {
        Item::Run(number) => Some(number),
        _ => None,
    };
    items(&app, group).into_iter().filter_map(number).collect()
}

fn items(app: &App, group: Group) -> Vec<Item> {
    let groups = app.overview(noon()).into_iter();
    let mut found = groups.filter(|g| g.group == group);
    found.next().map(|g| g.items).unwrap_or_default()
}

/// Run `number` of developer in #all, which got to `status` `ago`.
fn at(number: u64, status: RunStatus, ago: i64) -> RunSummary {
    RunSummary {
        updated_at_ms: noon() - ago,
        ..run(number, "all", status)
    }
}

/// Every run is in one group, whatever state it's in.
#[test]
fn a_run_is_listed_once_by_how_it_stands() {
    for (status, group) in [
        (RunStatus::Proposed, Group::Now),
        (RunStatus::Queued, Group::Now),
        (RunStatus::Running, Group::Now),
        (RunStatus::Waiting, Group::Now),
        (RunStatus::Suspended, Group::Now),
        (RunStatus::Interrupted, Group::Now),
        (RunStatus::Failed, Group::Look),
        (RunStatus::Completed, Group::Lately),
        (RunStatus::Cancelled, Group::Lately),
        (RunStatus::Rejected, Group::Lately),
    ] {
        for wanted in [Group::Look, Group::Now, Group::Lately] {
            let listed = numbers(vec![at(1, status, HOUR)], wanted);
            let there = if wanted == group { vec![1] } else { vec![] };
            assert_eq!(listed, there, "{status} in {wanted:?}");
        }
    }
}

/// Nothing is listed twice, or the arrows would stop at the second.
#[test]
fn no_line_is_listed_twice() {
    let mut app = acme();
    let mut spent = usage();
    spent.today.tokens = spent.daily_tokens;
    for used in [usage(), spent] {
        app.update(Msg::Usage(Ok(used)));
        let items = app.factory_items();
        for (i, item) in items.iter().enumerate() {
            assert!(!items[..i].contains(item), "{item:?} in {items:?}");
        }
    }
}

/// A failed run is one to look at until its bot takes the same work up
/// again: its card, its routine, or what's asked in its channel.
#[test]
fn a_failed_run_is_looked_at_until_the_same_work_is_tried_again() {
    let on_card = |number, status, card| RunSummary {
        card: Some(card),
        ..at(number, status, HOUR)
    };
    let by = |number, status, routine: &str| RunSummary {
        routine: Some(routine.into()),
        ..at(number, status, HOUR)
    };
    let other_bot = RunSummary {
        bot: "qa".into(),
        ..at(2, RunStatus::Completed, 0)
    };
    let other_channel = RunSummary {
        channel: "@developer".into(),
        ..at(2, RunStatus::Completed, 0)
    };
    let failed = || at(1, RunStatus::Failed, HOUR);
    for (newer, older, looked_at) in [
        (at(2, RunStatus::Running, 0), failed(), false),
        (other_bot, failed(), true),
        (other_channel, failed(), true),
        (on_card(2, RunStatus::Completed, 61), failed(), true),
        (
            on_card(2, RunStatus::Completed, 61),
            on_card(1, RunStatus::Failed, 61),
            false,
        ),
        (
            on_card(2, RunStatus::Completed, 62),
            on_card(1, RunStatus::Failed, 61),
            true,
        ),
        (
            by(2, RunStatus::Completed, "scan"),
            by(1, RunStatus::Failed, "scan"),
            false,
        ),
        (
            by(2, RunStatus::Completed, "draft"),
            by(1, RunStatus::Failed, "scan"),
            true,
        ),
        (
            RunSummary {
                card: Some(61),
                ..by(2, RunStatus::Completed, "scan")
            },
            by(1, RunStatus::Failed, "scan"),
            true,
        ),
    ] {
        let case = format!("{newer:?} after {older:?}");
        let runs = vec![newer, older];
        let look = numbers(runs.clone(), Group::Look);
        assert_eq!(look, if looked_at { vec![1] } else { vec![] }, "{case}");
        let done = numbers(runs, Group::Lately).contains(&1);
        assert_eq!(done, !looked_at, "it's not lost: {case}");
    }
}

/// What ended is there for a day, a failed run for three; the newest end
/// first, whenever each began.
#[test]
fn what_ended_goes_after_a_while() {
    let runs = vec![
        at(9, RunStatus::Completed, 2 * HOUR),
        at(8, RunStatus::Completed, HOUR),
        at(7, RunStatus::Completed, 24 * HOUR),
    ];
    assert_eq!(numbers(runs, Group::Lately), [8, 9]);
    let failed = |ago| vec![at(1, RunStatus::Failed, ago)];
    assert_eq!(numbers(failed(71 * HOUR), Group::Look), [1]);
    assert!(numbers(failed(72 * HOUR), Group::Look).is_empty());
    let going = vec![
        at(3, RunStatus::Running, 99 * HOUR),
        at(2, RunStatus::Queued, 0),
    ];
    assert_eq!(numbers(going, Group::Now), [2, 3], "a new one comes last");
}

fn listed(routines: Vec<RoutineInfo>) -> RoutineList {
    RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines,
    }
}

fn due(name: &str, switch: RoutineSwitch, after: i64) -> RoutineInfo {
    RoutineInfo {
        next_ms: Some(noon() + after),
        ..routine(name, switch)
    }
}

/// Only what will start is said to be next.
#[test]
fn next_are_the_routines_that_will_start_the_first_one_first() {
    let list = listed(vec![
        due("tomorrow", RoutineSwitch::On, 20 * HOUR),
        due("soon", RoutineSwitch::On, HOUR),
        due("off", RoutineSwitch::Off, HOUR),
        routine("on-a-commit", RoutineSwitch::On),
    ]);
    let next = |list: RoutineList, spent: bool| {
        let mut app = with_bots();
        let mut used = usage();
        if spent {
            used.today.tokens = used.daily_tokens;
        }
        app.update(Msg::Usage(Ok(used)));
        app.update(Msg::Routines(RoutinesMsg::Listed(list)));
        items(&app, Group::Next)
    };
    let named = |name: &str| Item::Routine(name.into());
    let both = [named("soon"), named("tomorrow")];
    assert_eq!(next(list.clone(), false), both);
    assert_eq!(next(list.clone(), true), both[1..], "not today any more");
    let paused = RoutineList {
        paused_at_ms: Some(1),
        ..list.clone()
    };
    assert_eq!(next(paused, false), []);
    let elsewhere = RoutineList {
        here: false,
        ..list
    };
    assert_eq!(next(elsewhere, false), []);
}

/// A routine that switched itself off tells of the runs that made it.
#[test]
fn a_tripped_routine_stands_for_its_failed_runs() {
    let mut app = with_bots();
    let by = |number, routine: &str| RunSummary {
        routine: Some(routine.into()),
        ..at(number, RunStatus::Failed, HOUR)
    };
    app.update(Msg::Runs(vec![by(3, "heal"), by(2, "heal"), by(1, "scan")]));
    let tripped = routine("heal", RoutineSwitch::Tripped);
    let list = listed(vec![tripped, routine("scan", RoutineSwitch::On)]);
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    let look = items(&app, Group::Look);
    assert_eq!(look, [Item::Run(1), Item::Routine("heal".into())]);
}

/// A busy day leaves the page one to look over: the rest is a page away.
#[test]
fn only_the_first_of_many_are_listed() {
    let mut app = with_bots();
    let ended = (1..=30).rev().map(|n| at(n, RunStatus::Completed, HOUR));
    app.update(Msg::Runs(ended.collect()));
    let many = (1..=9).map(|n| due(&format!("r{n}"), RoutineSwitch::On, n * HOUR));
    app.update(Msg::Routines(RoutinesMsg::Listed(listed(many.collect()))));
    let groups = app.overview(noon());
    let of = |group| {
        let found = groups.iter().find(|g| g.group == group).expect("listed");
        (found.items.len(), found.more)
    };
    assert_eq!(of(Group::Lately), (DONE, 30 - DONE));
    assert_eq!(of(Group::Next), (NEXT, 9 - NEXT));
}

/// What was left weeks ago leaves room for what's at work, which is listed
/// first; and a bad day for what else needs a look.
#[test]
fn what_was_left_and_what_failed_dont_fill_the_page() {
    let left = (3..=40)
        .rev()
        .map(|n| at(n, RunStatus::Interrupted, 900 * HOUR));
    let mut runs: Vec<RunSummary> = left.collect();
    runs.push(at(2, RunStatus::Waiting, 901 * HOUR));
    runs.push(at(1, RunStatus::Running, 902 * HOUR));
    let going = numbers(runs, Group::Now);
    assert_eq!(going[..4], [1, 2, 40, 39]);
    assert_eq!(going.len(), NOW);

    let mut app = with_bots();
    let failed = (1..=30).rev().map(|n| RunSummary {
        card: Some(n),
        ..at(n, RunStatus::Failed, HOUR)
    });
    app.update(Msg::Runs(failed.collect()));
    let tripped = routine("heal", RoutineSwitch::Tripped);
    app.update(Msg::Routines(RoutinesMsg::Listed(listed(vec![tripped]))));
    let groups = app.overview(noon());
    let look = groups.iter().find(|g| g.group == Group::Look);
    let look = look.expect("listed");
    assert_eq!(look.items.last(), Some(&Item::Routine("heal".into())));
    assert_eq!((look.items.len(), look.more), (FAILED + 1, 30 - FAILED));
}

/// Usage is what to look at once the day's budget is used, and a way to the
/// numbers until then.
#[test]
fn usage_is_to_be_looked_at_once_the_budget_is_used() {
    let mut app = acme();
    let mut used = usage();
    assert!(items(&app, Group::Setup).contains(&Item::Usage));
    used.today.tokens = used.daily_tokens;
    app.update(Msg::Usage(Ok(used)));
    assert_eq!(items(&app, Group::Look)[0], Item::Usage);
    assert!(!items(&app, Group::Setup).contains(&Item::Usage));
}

/// What was read of a day says nothing of the next one; a budget of nothing
/// is used from the start, as forged has it.
#[test]
fn a_budget_is_used_only_on_its_day() {
    let mut used = usage();
    assert!(!is_spent(&used, noon()));
    used.today.tokens = used.daily_tokens;
    assert!(is_spent(&used, noon()));
    assert!(!is_spent(&used, noon() + 24 * HOUR));
    used.today.tokens = 0;
    used.daily_tokens = 0;
    assert!(is_spent(&used, noon()));
}
