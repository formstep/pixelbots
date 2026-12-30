//! What came last of the review (card #179,
//! docs/design/terminal-after-review-screens.md): one switch for the
//! details, a project's name alone in the prompt, what
//! waits for Claude, and the footer at a reached limit. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge after_the_review_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{buffer, rows};
use crate::tui::app::{App, Focus, Msg, Part};
use crate::tui::drafts::tests::{refused, write};
use crate::tui::keys::tests::{press, run, type_text, with_bots};
use crate::tui::messages::tests::none_said;
use crate::tui::project::tests::{cards_of, forty, forty_cards};
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::settings::Setting;
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::stands;
use crate::tui::theme::Theme;
use crate::tui::view::factory::tests::{noon, on};
use crate::tui::view::tests::flat;
use forge_proto::{
    BotStatus, CardWorkflowRun, RunDetail, RunStatus, RunSummary, Standing, StepInfo, StepKind,
    StepStatus, WaitReason, WorkflowStatus,
};
use ratatui::crossterm::event::KeyCode;

const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (164, 44)];

/// Prints `app` at each size, in color and without, and gives the rows of
/// each drawing.
fn drawn(name: &str, app: &mut App) -> Vec<((u16, u16), Vec<String>)> {
    let mut all = Vec::new();
    for (width, height) in SIZES {
        app.update(Msg::Resized { width, height });
        for (theme, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let drawn = rows(&buffer(app, &theme, width, height));
            println!("\n== {name}, {width}×{height}, {colors}\n");
            println!("{}", drawn.join("\n"));
            all.push(((width, height), drawn));
        }
    }
    all
}

/// The same, where every drawing says each of `says`, on one row or with its
/// rows run together.
fn says(name: &str, app: &mut App, says: &[&str]) {
    for (size, drawn) in drawn(name, app) {
        let shown = drawn.join("\n");
        let all = [shown.as_str(), &flat(&shown)].join("\n");
        for said in says {
            assert!(all.contains(said), "{name}, {size:?}: no {said:?}: {shown}");
        }
    }
}

fn connected() -> App {
    let mut app = with_bots();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.update(listed(vec![project("csv-export", &[]), shop(&[])]));
    app
}

/// `shop`, where #83 is in a workflow, #86 isn't, and the run of each waits
/// for `why`.
fn stopped(why: WaitReason) -> App {
    let mut app = forty();
    let mut cards = forty_cards();
    for card in cards.iter_mut().filter(|c| [83, 86].contains(&c.number)) {
        let run = card.run.as_mut().expect("its run");
        (run.status, run.wait_reason) = (RunStatus::Waiting, Some(why));
        card.workflow_run = (card.number == 83).then(|| CardWorkflowRun {
            number: 3,
            workflow: "build-feature".into(),
            status: WorkflowStatus::Running,
            you_paused: false,
            standing: Standing::Working,
        });
    }
    cards_of(&mut app, "shop", cards);
    app
}

/// `shop` at noon, where the run of #83 waits for a reset in `resets_in`
/// minutes, if that was said, while qa works.
fn at_the_limit(resets_in: Option<i64>) -> App {
    let mut app = stopped(WaitReason::Provider);
    app.now_ms = noon();
    let limited = RunSummary {
        wait_reason: Some(WaitReason::Provider),
        standing: Standing::WaitsForClaude,
        limit_resets_at_ms: resets_in.map(|minutes| noon() + minutes * 60_000),
        ..run(83, "#83", RunStatus::Waiting)
    };
    let works = RunSummary {
        bot: "qa".into(),
        ..run(90, "all", RunStatus::Running)
    };
    app.update(Msg::Runs(vec![works, limited]));
    let mut bots = app.bots.clone();
    for bot in &mut bots {
        bot.status = match bot.id.as_str() {
            "qa" => BotStatus::Running,
            _ => BotStatus::Idle,
        };
        bot.standing = stands::bot(bot.status);
    }
    app.update(Msg::Bots(bots));
    app
}

/// The factory, where developer waits for Claude, and designer too, whose
/// older run asks you.
fn factory() -> App {
    let mut app = on(&crate::tui::factory::Item::Usage, SIZES[2]);
    let mut runs = app.runs.clone();
    for run in runs.iter_mut().filter(|r| [151, 152].contains(&r.number)) {
        stands::now(run, RunStatus::Waiting, Some(WaitReason::Provider));
    }
    runs.push(RunSummary {
        bot: "designer".into(),
        created_at_ms: app.now_ms,
        updated_at_ms: app.now_ms,
        ..run(148, "all", RunStatus::Waiting)
    });
    app.update(Msg::Runs(runs));
    let mut bots = app.bots.clone();
    for bot in &mut bots {
        if bot.id == "developer" {
            bot.status = BotStatus::Waiting;
            bot.standing = Some(Standing::WaitsForClaude);
        }
    }
    app.update(Msg::Bots(bots));
    app
}

mod after_the_review_as_drawn {
    use super::*;

    #[test]
    fn a_projects_name_alone_in_the_prompt() {
        for open in ["all", "shop"] {
            let mut app = connected();
            app.open(open);
            type_text(&mut app, "#csv-export");
            let name = format!("#csv-export alone, in {open}");
            for ((width, _), drawn) in drawn(&name, &mut app) {
                let footer = drawn.last().expect("a footer");
                let keys = "   ↑/↓ pick   tab fill in   ⏎ open the project";
                let says = match width {
                    60 => format!("{keys}       ● on"),
                    80 => format!("{keys}   esc close      ● Forge is on"),
                    _ => format!("{keys}   esc close"),
                };
                assert!(footer.starts_with(&says), "{width}: {footer}");
                let full = footer.ends_with("● Forge is on");
                assert_eq!(full, width != 60, "{footer}");
            }
        }
    }

    #[test]
    fn one_switch_for_details() {
        for value in ["off", "on"] {
            let mut app = on_settings();
            select(&mut app, Setting::Details);
            if value == "on" {
                app.switch_details();
            }
            let line = format!("› details {value}");
            let help = "The factory page always shows them.";
            says(&format!("details {value}"), &mut app, &[&line, help]);
        }
    }

    #[test]
    fn a_message_that_wasnt_sent() {
        let mut app = forty();
        app.open_card(83);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "Keep the comma");
        let message = app.outgoing().expect("a message");
        app.composer.clear();
        press(&mut app, KeyCode::Esc);
        app.open_card(83);
        write(&mut app, "And the quotes");
        app.open_card(83);
        refused(&mut app, message);
        none_said(&mut app, "#83");
        let once = "· can't reach forged. You wrote: Keep the comma";
        says("a message that wasn't sent", &mut app, &[once]);
    }

    /// A project's board and the factory's chat: the footer has the longest
    /// form its keys leave room for.
    #[test]
    fn the_footer_at_a_reached_limit() {
        for (name, resets_in, whole) in [
            ("with a time", Some(125), "! at Claude's limit until 14:05"),
            ("without a time", None, "! at Claude's limit"),
        ] {
            let mut app = at_the_limit(resets_in);
            for ((width, _), drawn) in drawn(&format!("a project, {name}"), &mut app) {
                let footer = drawn.last().expect("a footer");
                let says = match width {
                    164 => format!("  {whole}"),
                    80 if resets_in.is_none() => "  ! at Claude's limit".into(),
                    _ => "  ! at a limit".into(),
                };
                assert!(footer.ends_with(&says), "{width}: {footer}");
            }
            app.go_to_chat(forge_proto::LEAD_CHAT, Focus::Typing);
            for ((width, _), drawn) in drawn(&format!("the factory's chat, {name}"), &mut app) {
                let footer = drawn.last().expect("a footer");
                let says = match width {
                    164 => format!("  {whole}"),
                    80 if resets_in.is_some() => "  ! at a limit until 14:05".into(),
                    80 => "  ! at Claude's limit".into(),
                    _ => "  ! at a limit".into(),
                };
                assert!(footer.ends_with(&says), "{width}: {footer}");
            }
        }
    }

    /// The footer says it on every page but the one whose table does.
    #[test]
    fn a_reached_limit_is_said_once() {
        for (part, table) in [(Part::Used, true), (Part::Overview, false)] {
            let mut app = factory();
            let mut all = app.factory.limits.clone().expect("told").expect("read");
            let read = all.providers[0].read.as_mut().expect("read");
            read.limits[0].percent = 100;
            app.update(Msg::Limits(Ok(all)));
            app.open_part(part);
            let name = format!("a reached limit, on {part:?}");
            for ((width, _), drawn) in drawn(&name, &mut app) {
                let shown = drawn.join("\n");
                let footer = drawn.last().expect("a footer");
                assert_eq!(shown.contains("! reached"), table, "{width}: {shown}");
                assert_eq!(shown.contains("! at "), !table, "{width}: {shown}");
                assert_eq!(footer.contains("● "), table, "{width}: {footer}");
            }
        }
    }

    /// Run #152 on the runs page, its steps too many for a narrow terminal:
    /// what goes on by `r` says so, however little room there is.
    #[test]
    fn a_run_the_limit_stopped_goes_on_by_r() {
        for (why, does) in [
            (WaitReason::Provider, "r go on now   ^c stop"),
            (WaitReason::GoOn, "r go on   ^c stop"),
        ] {
            let mut app = factory();
            let mut runs = app.runs.clone();
            let run = runs.iter_mut().find(|r| r.number == 152);
            stands::now(run.expect("listed"), RunStatus::Waiting, Some(why));
            app.update(Msg::Runs(runs));
            app.open_part(Part::Runs);
            app.pick_run(152);
            let run = app.selected_run().expect("it's listed").clone();
            let steps = (1..60).map(|n| StepInfo {
                n,
                kind: StepKind::ToolCall,
                tool: Some("run_command".into()),
                status: StepStatus::Finished,
                started_at_ms: 0,
                finished_at_ms: Some(1),
                summary: Some(format!("run_command step-{n}")),
                secrets: Vec::new(),
            });
            app.update(Msg::Run(Box::new(RunDetail {
                run,
                steps: steps.collect(),
                config_snapshot: "a1c4e02".into(),
                workspace: None,
                said: None,
            })));
            for ((width, _), drawn) in drawn(&format!("a run, {why}"), &mut app) {
                let footer = drawn.last().expect("a footer");
                assert!(footer.contains(does), "{width}: {footer}");
            }
        }
    }

    /// Held, a run says so as a workflow run does.
    #[test]
    fn a_paused_run() {
        let mut app = factory();
        let mut runs = app.runs.clone();
        let run = runs.iter_mut().find(|run| run.number == 152);
        stands::now(run.expect("listed"), RunStatus::Suspended, None);
        app.update(Msg::Runs(runs));
        app.open_part(Part::Overview);
        says("a paused run", &mut app, &[" · paused"]);
    }

    #[test]
    fn what_waits_for_claude() {
        let limited = "waits for Claude";
        let mut app = stopped(WaitReason::Provider);
        says("a project at the limit", &mut app, &[limited]);
        for (why, words) in [
            (
                WaitReason::Provider,
                "workflow build-feature waits for Claude",
            ),
            (WaitReason::GoOn, "workflow build-feature can go on"),
        ] {
            let mut app = stopped(why);
            app.open_card(83);
            says(&format!("a card's workflow, {why}"), &mut app, &[words]);
        }
        let mut app = factory();
        app.open_part(Part::Overview);
        let bots = [limited, "asks you"];
        says("one bot waits, one asks you too", &mut app, &bots);
        app.open_part(Part::Runs);
        let unmarked = "run #152  developer         waiting";
        says("the runs at the limit", &mut app, &[unmarked]);
    }
}
