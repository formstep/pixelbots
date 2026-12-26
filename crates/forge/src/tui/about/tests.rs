//! What the page of what a project is about asks forged for, and when, and
//! which routines are the project's.

use super::*;
use crate::tui::app::Msg;
use crate::tui::keys::tests::press;
use crate::tui::project::At;
use crate::tui::project::tests::forty;
use crate::tui::project_files::tests::NOW;
use crate::tui::routines::{RoutineCall, RoutinesMsg};
use crate::tui::view::factory::tests::local;
use forge_proto::{
    EventRecord, RoutineAction, RoutineList, RoutineSwitch, TriggerKind, Used, UsedInDay,
};
use jiff::civil::date;
use ratatui::crossterm::event::KeyCode;

fn routine(name: &str, on: TriggerKind, when: &str, bot: &str) -> RoutineInfo {
    RoutineInfo {
        name: name.into(),
        on,
        when: when.into(),
        project: Some("shop".into()),
        action: RoutineAction::Bot { bot: bot.into() },
        instruction: "Look at what came in.".into(),
        guards: Vec::new(),
        switch: RoutineSwitch::On,
        last: None,
        next_ms: None,
    }
}

/// `shop`'s: one a commit starts, one due on Monday, one that starts a
/// workflow and names no project, one that's off and one off after failing.
/// `csv-export` has one too. [`NOW`] is a Saturday.
pub(crate) fn routines() -> RoutineList {
    let review = routine(
        "review",
        TriggerKind::Commit,
        "on a commit to main",
        "reviewer",
    );
    let mut nightly = routine(
        "nightly-e2e",
        TriggerKind::Schedule,
        "mondays at 09:00",
        "qa",
    );
    nightly.next_ms = Some(local(date(2026, 12, 28).at(9, 0, 0, 0)));
    let mut heal = routine("heal", TriggerKind::ErrorSource, "on a Sentry error", "qa");
    heal.project = None;
    heal.action = RoutineAction::Workflow {
        workflow: "heal".into(),
    };
    let mut off = routine(
        "summary",
        TriggerKind::Schedule,
        "weekdays at 17:45",
        "lead",
    );
    off.switch = RoutineSwitch::Off;
    let mut tripped = routine("links", TriggerKind::Schedule, "sundays at 08:00", "qa");
    tripped.switch = RoutineSwitch::Tripped;
    let mut other = routine("exports", TriggerKind::Schedule, "daily at 07:00", "qa");
    other.project = Some("csv-export".into());
    RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: vec![review, nightly, heal, off, tripped, other],
    }
}

/// What was used on the days up to the one of [`NOW`], which is the last.
pub(crate) fn used(days: &[u64]) -> UsageSummary {
    let used = |tokens| Used { tokens, runs: 2 };
    let ago = (0..days.len())
        .rev()
        .map(|n| i64::try_from(n).expect("few"));
    let day = |(tokens, ago): (&u64, i64)| UsedInDay {
        from_ms: NOW - ago * 24 * 60 * 60 * 1000,
        used: used(*tokens),
    };
    UsageSummary {
        today: used(days.last().copied().unwrap_or_default()),
        week: days.iter().zip(ago).map(day).collect(),
        ..UsageSummary::default()
    }
}

/// forged says what `shop` used, or why it can't.
pub(crate) fn told(app: &mut App, answer: Result<UsageSummary, String>) {
    app.update(Msg::UsageOf {
        project: "shop".into(),
        answer,
    });
}

pub(crate) fn listed(app: &mut App, list: RoutineList) {
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
}

/// `⏎` on the row `about` of the open project.
pub(crate) fn open(app: &mut App) -> Vec<Effect> {
    app.go_at(At::About);
    press(app, KeyCode::Enter)
}

fn asks_for(project: &str) -> [Effect; 2] {
    let used = Request::LoadUsageOf(project.into());
    [
        Effect::Request(Request::Routines(RoutineCall::Load)),
        Effect::Request(used),
    ]
}

fn event(kind: &str) -> Msg {
    Msg::Event(EventRecord {
        seq: 900,
        factory: "acme".into(),
        ts_ms: NOW,
        kind: kind.into(),
        subject: "run:7".into(),
        data: serde_json::json!({}),
    })
}

#[test]
fn opening_it_asks_for_the_routines_and_what_this_project_used() {
    let mut app = forty();
    assert_eq!(open(&mut app), asks_for("shop"));
    app.go_to_project("csv-export");
    assert_eq!(open(&mut app), asks_for("csv-export"));
}

#[test]
fn what_changes_either_asks_again_only_while_the_page_shows() {
    let mut app = forty();
    app.now_ms = NOW;
    let asked = |app: &mut App, kind: &str| {
        let effects = app.update(event(kind));
        asks_for("shop").map(|one| effects.contains(&one))
    };
    assert_eq!(asked(&mut app, "run.completed"), [false, false]);
    open(&mut app);
    for (kind, again) in [
        ("run.completed", [true, true]),
        ("factory.loaded", [true, true]),
        ("routine.switched", [true, false]),
        ("card.moved", [false, false]),
    ] {
        assert_eq!(asked(&mut app, kind), again, "{kind}");
    }
}

#[test]
fn with_forge_off_nothing_is_asked_and_once_its_back_all_is() {
    let mut app = forty();
    app.update(Msg::Disconnected);
    assert_eq!(open(&mut app), []);
    told(&mut app, Err("not connected".into()));
    assert_eq!(app.use_of_project(), None, "the footer says it");
    let back = app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    assert!(asks_for("shop").iter().all(|one| back.contains(one)));
}

#[test]
fn what_was_read_before_stays_when_it_cant_be_read_again() {
    let mut app = forty();
    told(&mut app, Err("the database is busy".into()));
    assert_eq!(app.use_of_project(), Some(Err("the database is busy")));
    told(&mut app, Ok(used(&[7])));
    told(&mut app, Err("the database is busy".into()));
    assert_eq!(app.use_of_project(), Some(Ok(&used(&[7]))));
    app.go_to_project("csv-export");
    assert_eq!(app.use_of_project(), None, "that's another's");
}

#[test]
fn after_midnight_what_was_used_today_is_asked_for_again() {
    let mut app = forty();
    app.now_ms = NOW;
    open(&mut app);
    told(&mut app, Ok(used(&[1, 2])));
    assert_eq!(app.out_of_date(), []);
    app.now_ms += 24 * 60 * 60 * 1000;
    let again = [Effect::Request(Request::LoadUsageOf("shop".into()))];
    assert_eq!(app.out_of_date(), again);
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.out_of_date(), [], "nobody sees it");
}

#[test]
fn a_routine_that_names_no_project_is_the_main_ones() {
    let mut app = forty();
    listed(&mut app, routines());
    let names = |app: &App| -> Vec<String> {
        let its = app.routines_of_project();
        its.iter().map(|routine| routine.name.clone()).collect()
    };
    let shops = ["review", "heal", "nightly-e2e", "summary", "links"];
    assert_eq!(names(&app), shops);
    app.go_to_project("csv-export");
    assert_eq!(names(&app), ["exports"]);
}
