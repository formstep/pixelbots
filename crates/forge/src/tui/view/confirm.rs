//! The line that confirms the runs a message with @mentions would start
//! (spec §6.2): `starts developer · ⏎ start · esc edit`. The bots that
//! `@all` alone asks are
//! counted, not listed, as none of them does any work. A message that goes
//! to a card says that first: `goes to #80, and starts developer`. It
//! doesn't decide which runs start, nor where a message goes: forged's
//! preview does.

use super::Theme;
use crate::tui::app::{App, Screen};
use crate::tui::composer::Outgoing;
use crate::tui::page_prompt::About;
use crate::tui::to_card::{Does, Plan};
use crate::tui::view::text::tail_cut;
use forge::columns::wide;
use forge::text::clean;
use forge_proto::PlannedRun;
use ratatui::text::{Line, Span};

/// What a confirm line says of each bot it names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Names {
    /// Its id, and the project its run would work in where that isn't the
    /// main one: it reads and changes the files there.
    WithProject,
    /// Its id alone.
    Id,
}

/// What the line says of the bots that `@all` alone asks (spec §6.2).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    /// That they only read, and answer if they have something to say.
    Whole,
    /// That they only read.
    Short,
    /// How many there are.
    Count,
}

/// One way to write the line.
#[derive(Clone, Copy)]
struct Rung {
    names: Names,
    asks: Asks,
    /// Shows the keys that act on the line.
    keys: bool,
}

const fn rung(names: Names, asks: Asks, keys: bool) -> Rung {
    Rung { names, asks, keys }
}

/// In a chat, from the most to the least: each bot's id, its project if it's
/// another than the main one and the keys, then the ids alone. The first
/// that fits is shown.
const IN_A_CHAT: [Rung; 2] = [
    rung(Names::WithProject, Asks::Whole, true),
    rung(Names::Id, Asks::Whole, false),
];

/// Under a page. The keys go before the project does: the footer has them
/// too.
const UNDER_A_PAGE: [Rung; 3] = [
    rung(Names::WithProject, Asks::Whole, true),
    rung(Names::WithProject, Asks::Whole, false),
    rung(Names::Id, Asks::Whole, false),
];

/// With bots that `@all` alone asks. That they only read outlasts the keys,
/// which the footer has too, and how many there are is never cut.
const WITH_A_ROLL_CALL: [Rung; 6] = [
    rung(Names::WithProject, Asks::Whole, true),
    rung(Names::WithProject, Asks::Whole, false),
    rung(Names::WithProject, Asks::Short, true),
    rung(Names::WithProject, Asks::Short, false),
    rung(Names::WithProject, Asks::Count, false),
    rung(Names::Id, Asks::Count, false),
];

/// How much the line says of a message that goes to a card, from the most
/// to the least. The card's number is never cut.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
    /// The keys that act on the line.
    Keys,
    /// The project it works in, or until when it waits.
    Whole,
    /// What comes of it there.
    Short,
    /// Where it goes alone.
    Card,
}

/// The bots that `@all` alone asks, counted and not listed: `asks 12 more:
/// they only read`. `alone` when the message starts no other run.
fn asks(asked: &[&PlannedRun], alone: bool, says: Asks, t: &Theme) -> Vec<Span<'static>> {
    let who = match asked {
        [] => return Vec::new(),
        [one] if alone => clean(&one.bot),
        _ if alone => format!("all {}", asked.len()),
        _ => format!("{} more", asked.len()),
    };
    let rule = match (says, asked.len()) {
        (Asks::Whole, 1) => ": it only reads, and answers if it has something to say",
        (Asks::Whole, _) => ": they only read, and answer if they have something to say",
        (Asks::Short, 1) => ": it only reads",
        (Asks::Short, _) => ": they only read",
        (Asks::Count, _) => "",
    };
    let verb = if alone { "asks " } else { " · asks " };
    vec![
        Span::styled(verb, t.muted),
        Span::styled(who, t.accent),
        Span::styled(rule, t.muted),
    ]
}

/// The keys that act on the line, where `⏎` `does` that.
fn keys(does: &str, t: &Theme) -> [Span<'static>; 5] {
    [
        Span::styled(" · ", t.muted),
        Span::styled("⏎", t.strong),
        Span::styled(format!(" {does} · "), t.muted),
        Span::styled("esc", t.strong),
        Span::styled(" edit", t.muted),
    ]
}

/// The project `run` works in, unless that's the one whose chat you're in.
fn elsewhere<'a>(app: &App, run: &'a PlannedRun) -> Option<&'a str> {
    let here = (app.screen == Screen::Chat).then_some(app.current.as_str());
    let project = run.project.as_deref();
    project.filter(|project| Some(*project) != here)
}

/// What a message that goes to a card does there, after the card's number.
fn there(app: &App, plan: &Plan, told: Told, t: &Theme) -> Vec<Span<'static>> {
    let muted = |text: String| Span::styled(text, t.muted);
    let run = plan.runs.first();
    let project = run.and_then(|run| elsewhere(app, run));
    let project = project.filter(|_| told <= Told::Whole);
    let project = project.map(|project| muted(format!(" in {}", clean(project))));
    let mut spans = match plan.does() {
        Does::Starts(bot) => vec![
            muted(", and starts ".into()),
            Span::styled(clean(&bot), t.accent),
        ],
        Does::Workflow(_) => vec![muted(", and starts its workflow".into())],
        Does::Waits(_) if told <= Told::Whole => {
            vec![muted(", and waits there until its work ends".into())]
        }
        Does::Waits(_) => vec![muted(", and waits there".into())],
        Does::Another(_) => Vec::new(),
    };
    spans.extend(project);
    spans
}

/// Where a message goes that goes to `card`, and what it does there, as
/// much of it as fits `width` columns.
fn goes_to(app: &App, t: &Theme, card: u64, width: usize) -> Option<Line<'static>> {
    let plan = app.composer.plan()?;
    let line = |told: Told| {
        let mut spans = vec![
            Span::styled("goes to ", t.muted),
            Span::styled(format!("#{card}"), t.accent),
        ];
        if told < Told::Card {
            spans.extend(there(app, plan, told, t));
        }
        if told <= Told::Keys {
            let does = if plan.only_waits() { "send" } else { "start" };
            spans.extend(keys(does, t));
        }
        Line::from(spans)
    };
    let mut ways = [Told::Keys, Told::Whole, Told::Short].into_iter().map(line);
    let fits = ways.find(|line| line.width() <= width);
    Some(fits.unwrap_or_else(|| line(Told::Card)))
}

/// Whether `run`, planned for `message`, is the workflow of the card it's
/// written on. forged names the card's bot for it, and has a note besides.
fn starts_the_workflow(message: &Outgoing, plan: &Plan, run: &PlannedRun) -> bool {
    let on_its_page = matches!(message.about, Some(About::Card(card)) if run.card == Some(card));
    on_its_page && plan.note.is_some()
}

/// What a message would do, to confirm: the runs one with @mentions would
/// start, dropping words to fit `width` columns (see [`IN_A_CHAT`],
/// [`UNDER_A_PAGE`] and [`WITH_A_ROLL_CALL`]), or where it goes if that's a
/// card. Only when even the least doesn't fit are the names cut, ending with
/// `…`.
pub(super) fn line(app: &App, t: &Theme, width: usize) -> Option<Line<'static>> {
    let message = app.composer.confirming()?;
    let plan = app.composer.plan()?;
    if let Some(card) = plan.card {
        return goes_to(app, t, card, width);
    }
    let (asked, runs): (Vec<&PlannedRun>, Vec<&PlannedRun>) = plan
        .runs
        .iter()
        .partition(|run| message.only_calls_the_roll_of(&run.bot, |name| app.called(name)));
    let who = |names: Names| -> String {
        let named: Vec<String> = runs
            .iter()
            .map(|r| {
                if starts_the_workflow(message, plan, r) {
                    return "the card's workflow".to_string();
                }
                let who = clean(&r.bot);
                match elsewhere(app, r).filter(|_| names == Names::WithProject) {
                    Some(project) => format!("{who} in {}", clean(project)),
                    None => who,
                }
            })
            .collect();
        named.join(", ")
    };
    let alone = runs.is_empty();
    let starts = (!alone).then(|| Span::styled("starts ", t.muted));
    let ladder: &[Rung] = if !asked.is_empty() {
        &WITH_A_ROLL_CALL
    } else if app.has_page_prompt() {
        &UNDER_A_PAGE
    } else {
        &IN_A_CHAT
    };
    // What stands after the names, which have the rest of the room.
    let after = |rung: &Rung| {
        let mut after = asks(&asked, alone, rung.asks, t);
        after.extend(rung.keys.then(|| keys("start", t)).into_iter().flatten());
        after
    };
    let columns = |spans: &[Span<'_>]| -> usize { spans.iter().map(|s| wide(&s.content)).sum() };
    let room = |after: &[Span<'_>]| {
        let taken = columns(starts.as_slice()) + columns(after);
        width.checked_sub(taken)
    };
    let fits = ladder.iter().find_map(|rung| {
        let (names, after) = (who(rung.names), after(rung));
        let fits = room(&after).is_some_and(|room| wide(&names) <= room);
        fits.then_some((names, after))
    });
    let (names, after) = fits.unwrap_or_else(|| {
        let least = ladder.last().expect("a ladder has a rung");
        let after = after(least);
        let room = room(&after).unwrap_or(0);
        (tail_cut(&who(least.names), room), after)
    });
    let mut spans = Vec::from_iter(starts);
    if !alone {
        spans.push(Span::styled(names, t.accent));
    }
    spans.extend(after);
    Some(Line::from(spans))
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Msg};
    use crate::tui::composer::Outgoing;
    use crate::tui::keys::tests::{confirm, planned, starts};
    use crate::tui::projects::tests::{listed, project};
    use crate::tui::theme::Theme;
    use crate::tui::to_card::tests::{Comes, enter, in_chat, preview};
    use crate::tui::view::tests::{app, screen};
    use forge_proto::PlannedRun;

    /// The drawn confirm line, from its `starts` on.
    fn line_of(app: &App, width: u16) -> String {
        let text = screen(app, width, 24);
        let line = text
            .lines()
            .find_map(|l| l.find("starts developer").map(|at| &l[at..]))
            .unwrap_or_else(|| panic!("no confirm line in\n{text}"));
        // It's on the rule over the prompt, which goes on after it.
        line.trim_end_matches('─').trim_end().to_string()
    }

    /// The line for `text` that would start runs of `bots`, `width` columns
    /// wide.
    fn line_for(app: &mut App, text: &str, bots: &[&str], width: usize) -> String {
        app.composer = text.into();
        confirm(app, bots);
        let line = super::line(app, &Theme::color(), width).expect("a confirm line");
        line.to_string()
    }

    const TEAM: [&str; 13] = [
        "developer",
        "qa",
        "lead",
        "b4",
        "b5",
        "b6",
        "b7",
        "b8",
        "b9",
        "b10",
        "b11",
        "b12",
        "b13",
    ];

    /// None of them does any work, so none is listed.
    #[test]
    fn the_bots_all_asks_are_counted_and_said_to_only_read() {
        let mut app = app();
        let keys = "⏎ start · esc edit";
        let only = "asks all 13: they only read";
        let whole = format!("{only}, and answer if they have something to say");
        for (width, says) in [
            (120, format!("{whole} · {keys}")),
            (95, format!("{whole} · {keys}")),
            (74, whole.clone()),
            (55, format!("{only} · {keys}")),
            (40, only.into()),
            (20, "asks all 13".into()),
        ] {
            let line = line_for(&mut app, "@all how is it going?", &TEAM, width);
            assert_eq!(line, says, "{width}");
        }
    }

    #[test]
    fn a_bot_named_beside_all_is_the_one_that_starts() {
        let mut app = app();
        let text = "@all @developer fix the build";
        let keys = "⏎ start · esc edit";
        let only = "starts developer · asks 12 more: they only read";
        let whole = format!("{only}, and answer if they have something to say");
        for (width, says) in [
            (130, format!("{whole} · {keys}")),
            (100, whole.clone()),
            (74, format!("{only} · {keys}")),
            (55, only.into()),
            (40, "starts developer · asks 12 more".into()),
            (29, "starts develo… · asks 12 more".into()),
        ] {
            assert_eq!(line_for(&mut app, text, &TEAM, width), says, "{width}");
        }
    }

    #[test]
    fn a_bot_named_by_its_name_is_one_you_named() {
        let mut app = app();
        let mut bots = app.bots.clone();
        bots[0].name = "Dev".into();
        app.update(Msg::Bots(bots));
        let line = line_for(&mut app, "@all @dev fix it", &["developer", "qa"], 60);
        assert_eq!(line, "starts developer · asks 1 more: it only reads");
        let line = line_for(&mut app, "@all @nobody fix it", &["developer", "qa"], 60);
        assert!(line.starts_with("asks all 2"), "{line}");
    }

    #[test]
    fn beside_all_the_named_bots_project_gives_way_and_the_count_doesnt() {
        let mut app = app();
        let message = Outgoing::in_chat("all", "@all @developer look");
        let runs = [Some("shop"), None, None];
        let runs = runs.iter().zip(["developer", "qa", "lead"]);
        let runs = runs.map(|(project, bot)| PlannedRun {
            project: project.map(Into::into),
            ..planned(bot)
        });
        app.composer.confirm(message, starts(runs.collect()));
        let line = |width| {
            let line = super::line(&app, &Theme::color(), width);
            line.expect("a confirm line").to_string()
        };
        let named = "starts developer in shop · asks 2 more";
        assert_eq!(line(60), format!("{named}: they only read"));
        assert_eq!(line(40), named);
        assert_eq!(line(35), "starts developer · asks 2 more");
    }

    #[test]
    fn one_bot_asked_by_all_is_told_of_as_one() {
        let mut app = app();
        let says = "it only reads, and answers if it has something to say · ⏎ start · esc edit";
        let line = line_for(&mut app, "@all hi", &["qa"], 130);
        assert_eq!(line, format!("asks qa: {says}"));
        let text = "@all @developer hi";
        let line = line_for(&mut app, text, &["developer", "qa"], 130);
        assert_eq!(line, format!("starts developer · asks 1 more: {says}"));
        let line = line_for(&mut app, text, &["developer", "qa"], 50);
        assert_eq!(line, "starts developer · asks 1 more: it only reads");
    }

    /// Every bot you name beside `@all` has an ordinary run.
    #[test]
    fn with_no_roll_call_the_line_is_the_one_it_was() {
        let mut app = app();
        let line = line_for(&mut app, "@all @developer go", &["developer"], 80);
        assert_eq!(line, "starts developer · ⏎ start · esc edit");
    }

    #[test]
    fn the_count_stands_out_and_the_rest_is_muted() {
        let (mut app, t) = (app(), Theme::color());
        app.composer = "@all @developer go".into();
        confirm(&mut app, &TEAM);
        let line = super::line(&app, &t, 130).expect("a confirm line");
        let styled = |text: &str| {
            let span = line.spans.iter().find(|s| s.content.trim() == text);
            span.unwrap_or_else(|| panic!("no {text:?}")).style
        };
        for strong in ["developer", "12 more"] {
            assert_eq!(styled(strong), t.accent, "{strong}");
        }
        for muted in ["starts", "· asks"] {
            assert_eq!(styled(muted), t.muted, "{muted}");
        }
        assert_eq!(styled("⏎"), t.strong);
    }

    /// Its work changes the files of another project than usual.
    #[test]
    fn the_confirm_line_names_the_project_when_it_isnt_the_main_one() {
        let mut app = app();
        app.composer = "@developer fix it like #12".into();
        confirm(&mut app, &["developer"]);
        assert_eq!(line_of(&app, 80), "starts developer · ⏎ start · esc edit");
        let message = Outgoing::in_chat("all", "@developer fix it like #12");
        let run = PlannedRun {
            project: Some("shop".into()),
            ..planned("developer")
        };
        app.composer.unconfirm();
        app.composer.confirm(message, starts(vec![run]));
        assert_eq!(
            line_of(&app, 80),
            "starts developer in shop · ⏎ start · esc edit"
        );
        // In that project's own chat it goes without saying.
        app.current = "shop".into();
        assert_eq!(line_of(&app, 80), "starts developer · ⏎ start · esc edit");
        app.current = "docs".into();
        assert!(line_of(&app, 80).contains(" in shop"));
    }

    #[test]
    fn the_confirm_line_names_the_bots_and_the_keys_alone() {
        let mut app = app();
        app.update(listed(vec![project("reviews", &["qa"])]));
        app.open("reviews");
        app.composer = "@developer @qa look".into();
        confirm(&mut app, &["developer", "qa"]);
        for details in ["off", "on"] {
            for width in [80, 140] {
                assert_eq!(
                    line_of(&app, width),
                    "starts developer, qa · ⏎ start · esc edit",
                    "no model, no note of the project at {width}, details {details}"
                );
            }
            app.switch_details();
        }
    }

    /// The number's never cut: the keys go first, then what more is known.
    #[test]
    fn a_narrow_rule_gives_up_everything_before_the_number() {
        let confirming = |comes| {
            let mut app = in_chat("all", "@developer take #61");
            let mut goes = preview(comes, 61);
            if let Some(run) = goes.runs.first_mut() {
                run.project = Some("shop".into());
            }
            enter(&mut app, goes);
            app
        };
        let keys = |key: &str| format!(" · ⏎ {key} · esc edit");
        let line = |app: &App, width: usize| {
            let line = super::line(app, &Theme::color(), width);
            line.expect("a confirm line").to_string()
        };
        let starts = "goes to #61, and starts developer";
        let run = confirming(Comes::Run);
        let whole = format!("{starts} in shop");
        assert_eq!(line(&run, 90), format!("{whole}{}", keys("start")));
        assert_eq!(line(&run, 45), whole);
        assert_eq!(line(&run, 35), starts);
        for width in [20, 11, 4] {
            assert_eq!(line(&run, width), "goes to #61");
        }
        let waits = confirming(Comes::Waits);
        let whole = "goes to #61, and waits there until its work ends";
        assert_eq!(line(&waits, 80), format!("{whole}{}", keys("send")));
        assert_eq!(line(&waits, 50), whole);
        assert_eq!(line(&waits, 35), "goes to #61, and waits there");
        let workflow = confirming(Comes::Workflow);
        let whole = "goes to #61, and starts its workflow in shop";
        assert_eq!(line(&workflow, 50), whole);
    }
}
