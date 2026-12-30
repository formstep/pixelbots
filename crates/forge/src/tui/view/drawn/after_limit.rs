//! What becomes of work that stopped at your Claude limit
//! (docs/design/terminal-after-review-screens.md, "The limit switch"): the
//! line in Settings, Forge's line in the chat, the one item with the lead,
//! and what a run says of itself that may go on. To print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_limit_switch_as_drawn -- --nocapture --test-threads 1
//! ```

use super::*;
use crate::tui::after_limit::AfterLimit;
use crate::tui::after_limit::tests::{asks_you, goes_on, may, may_on};
use crate::tui::factory::Item;
use crate::tui::project::tests::{cards_of, forty, forty_cards};
use crate::tui::settings::Setting;
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::stands;
use crate::tui::view::factory::tests::{noon, on};
use crate::tui::view::tests::flat;
use forge_proto::{CardInfo, WaitReason};

const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (164, 44)];

/// `app` at each size, in color and without: every drawing says each of
/// `says`, on one row or with its rows run together.
fn drawn(name: &str, app: impl Fn((u16, u16)) -> App, says: &[&str]) {
    for size in SIZES {
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let mut app = app(size);
            app.update(Msg::Resized {
                width: size.0,
                height: size.1,
            });
            settle(&mut app);
            let shown = rows(&buffer(&app, &t, size.0, size.1)).join("\n");
            println!("\n== {name}, {}×{}, {colors}\n{shown}", size.0, size.1);
            // `flat` leaves out a list that has something beside it.
            let all = [shown.as_str(), &flat(&shown)].join("\n");
            for said in says {
                assert!(all.contains(said), "{name}, {size:?}: no {said:?}");
            }
        }
    }
}

fn settings(told: Option<Msg>) -> App {
    let mut app = on_settings();
    app.after_limit = AfterLimit::default();
    if let Some(told) = told {
        app.update(told);
    }
    select(&mut app, Setting::AfterLimit);
    app
}

/// The factory's chat, where Forge said two hours ago that your limit is reached,
/// which resets `in_hours`.
fn chat(switch: Msg, in_hours: i64) -> App {
    const HOUR: i64 = 3_600_000;
    let mut app = forty();
    app.now_ms = noon();
    app.update(switch);
    app.go_to_chat(forge_proto::LEAD_CHAT, Focus::Typing);
    let asked = message(1, "all", "you", "you", "Where are the semicolons?");
    app.update(posted(1, &asked));
    let says = "`lead` reached your Claude limit";
    let mut limit = message(2, "all", "forge", "forge", says);
    limit.limit_resets_at_ms = Some(noon() + in_hours * HOUR);
    app.update(posted(2, &limit));
    app
}

fn waiting(runs: Vec<forge_proto::RunSummary>) -> App {
    let mut app = forty();
    app.update(asks_you());
    app.update(Msg::Runs(runs));
    app.open_waiting();
    app
}

/// The page of `shop`, where the runs of #83 and #86 may go on.
fn project() -> App {
    let mut app = forty();
    app.update(asks_you());
    let mut cards: Vec<CardInfo> = forty_cards();
    for card in cards.iter_mut().filter(|c| [83, 86].contains(&c.number)) {
        let run = card.run.as_mut().expect("its run");
        (run.status, run.wait_reason) = (RunStatus::Waiting, Some(WaitReason::GoOn));
    }
    cards_of(&mut app, "shop", cards);
    app.update(Msg::Runs(vec![
        may_on(83, 83, "Semicolons, not commas"),
        may_on(86, 86, "Pair on the same network"),
    ]));
    app
}

fn card() -> App {
    let mut app = project();
    app.open_card(83);
    app
}

/// The factory page, its run #152 waiting for `why`.
fn factory(item: &Item, size: (u16, u16), why: WaitReason) -> App {
    let mut app = on(item, size);
    let mut runs = app.runs.clone();
    let run = runs.iter_mut().find(|run| run.number == 152);
    let run = run.expect("listed");
    stands::now(run, RunStatus::Waiting, Some(why));
    app.update(Msg::Runs(runs));
    app.update(asks_you());
    let mut all = app.factory.limits.clone().expect("told").expect("read");
    let read = all.providers[0].read.as_mut().expect("read");
    read.limits[0].percent = 100;
    app.update(Msg::Limits(Ok(all)));
    app
}

#[test]
fn the_limit_switch_as_drawn() {
    let help = "On, work that stopped at your Claude limit goes on by itself once it resets.";
    let line = "› go on after a limit";
    for (name, told, value) in [
        ("on", Some(goes_on()), "on"),
        ("off", Some(asks_you()), "off"),
        ("not known yet", None, "loading…"),
        (
            "it can't be kept",
            Some(Msg::MacSettings(Err(
                "can't keep the switch: Permission denied (os error 13)".into(),
            ))),
            "× can't keep the switch: Permission denied (os error 13)",
        ),
    ] {
        let line = format!("{line} {value}");
        let app = |_| settings(told.clone());
        drawn(&format!("Settings, {name}"), app, &[&line, help]);
    }

    let reached = "● Claude's limit is reached";
    for (name, switch, hours, rest) in [
        ("on", goes_on(), 2, " · work goes on by itself at 14:00"),
        ("off", asks_you(), 2, " · Forge asks you at 14:00"),
        (
            "off, tomorrow",
            asks_you(),
            13,
            " · Forge asks you tomorrow 01:00",
        ),
    ] {
        let line = format!("{reached}{rest}");
        let app = |_| chat(switch.clone(), hours);
        drawn(&format!("the chat, {name}"), app, &[&line]);
    }
    let past = "● Claude's limit was reached";
    drawn("the chat, once it's past", |_| chat(goes_on(), -1), &[past]);

    let three = vec![
        may_on(3, 83, "Semicolons, not commas"),
        may_on(4, 86, "Pair on the same network"),
        may(5, "shop"),
    ];
    let one = "◆ Claude's limit has reset: may";
    for (name, runs, says) in [
        (
            "three runs",
            three,
            vec!["may 3 runs go on? #83 Semicolons, not commas", " y go on"],
        ),
        (
            "a card's run",
            vec![may_on(3, 83, "Semicolons, not commas")],
            vec!["may #83 go on? #83 Semicolons, not commas y go on"],
        ),
        (
            "a run without a card",
            vec![may(5, "all")],
            vec!["may developer go on? developer in the factory's chat y go on"],
        ),
        (
            "the lead's own",
            vec![forge_proto::RunSummary {
                bot: "lead".into(),
                ..may(5, "all")
            }],
            vec!["may lead go on? lead in the factory's chat y go on"],
        ),
    ] {
        let says = [vec![one, "forge"], says].concat();
        drawn(
            &format!("Waiting, {name}"),
            |_| waiting(runs.clone()),
            &says,
        );
    }

    drawn("a project", |_| project(), &["◆ can go on"]);
    let keys = ["y go on", "^c stop it"];
    drawn("the card, opened", |_| card(), &keys);
    let now = |size| factory(&Item::Run(152), size, WaitReason::GoOn);
    drawn("the factory", now, &["can go on"]);
    let limits = |size| {
        let mut app = factory(&Item::Run(152), size, WaitReason::Provider);
        app.open_part(Part::Used);
        app
    };
    let asks = "Forge asks you about run #152 once the limit resets.";
    drawn("your limits", limits, &["session · ! reached", asks]);
}
