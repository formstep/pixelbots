//! Your `@all` (spec §6.2): what you confirm on the prompt's rule in the
//! chat, what's said after one sent from a page, and the chat while it goes
//! on, as `docs/design/roll-call.md` draws it.

use super::prompts::sent_as;
use super::*;
use crate::tui::activity::tests::called;
use crate::tui::composer::Posted;
use crate::tui::keys::tests::{confirm, type_text};
use crate::tui::roll_call::tests::reads;
use crate::tui::view::tests::bot;
use forge_proto::{BotStatus, RunSummary};

const TEAM: [&str; 13] = [
    "lead",
    "developer",
    "qa",
    "reviewer",
    "designer",
    "domain-expert",
    "ios-designer",
    "ios-developer",
    "retro-bot",
    "ops",
    "docs",
    "release",
    "support",
];

/// The sizes the sketch of a roll call that goes on is made for.
const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (120, 40)];

/// The lead's chat with 13 bots, where you're about to send `text`.
fn asking_everyone(text: &str) -> App {
    let mut app = app();
    let bots = TEAM.map(|id| bot(id, BotStatus::Idle, None));
    app.update(Msg::Bots(bots.to_vec()));
    type_text(&mut app, text);
    confirm(&mut app, &TEAM);
    app
}

/// The board after an `@all` that also started `bots`.
fn asked_from_the_board(bots: &[&str]) -> App {
    let mut page = app();
    page.update(Msg::Board(BoardMsg::Loaded(shop_board())));
    page.show(Screen::Board, Focus::Within);
    let ids = |of: &[&str]| of.iter().map(ToString::to_string).collect();
    let posted = Posted {
        bots: ids(bots),
        asked: ids(&TEAM[bots.len()..]),
        ..Posted::default()
    };
    sent_as(page, "@all how is it going?", Ok(posted))
}

#[test]
fn an_all_you_send_as_drawn() {
    let detailed = detailed(asking_everyone("@all @developer fix the build"));
    let screens = vec![
        (
            "@all",
            asking_everyone("@all how is it going?"),
            "asks all 13: they only read",
        ),
        (
            "@all @developer",
            asking_everyone("@all @developer fix the build"),
            "starts developer · asks 12 more: they only read",
        ),
        (
            "@all @developer, details on",
            detailed,
            "asks 12 more: they only read",
        ),
        (
            "@all, sent from the board",
            asked_from_the_board(&[]),
            "asked all 13 · any answers are in Travis's chat",
        ),
        (
            "@all and a bot, sent from the board",
            asked_from_the_board(&["lead"]),
            "is on it · asked 12 more · any answers are in Travis's chat",
        ),
    ];
    for (name, app, says) in screens {
        for (width, height) in [(80, 24), (108, 38), (164, 44)] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let text = rows(&buffer(&app, &t, width, height)).join("\n");
                println!("\n== {name}, {width}×{height}, {colors}\n{text}");
                assert!(text.contains(says), "{name} at {width}×{height}:\n{text}");
            }
        }
    }
}

/// The lead's chat with nine bots after your `text`, whose runs, #201 to #209, stand
/// as `at` has it for each bot in turn.
fn called_with(text: &str, at: [RunStatus; 9]) -> App {
    let mut app = app();
    let team = &TEAM[..9];
    let bots = team.iter().map(|id| bot(id, BotStatus::Idle, None));
    app.update(Msg::Bots(bots.collect()));
    app.update(posted(1, &message(1, "all", "you", "you", text)));
    let runs = team.iter().zip(at).zip(201..=209);
    let runs = runs.map(|((id, status), number)| reads(number, id, "all", status));
    let runs = runs.collect::<Vec<_>>().into_iter();
    app.update(Msg::Runs(runs.rev().collect()));
    app
}

/// Just sent: four read, five are queued.
fn just_sent() -> App {
    use RunStatus::{Queued, Running};
    let at = [
        Running, Running, Running, Running, Queued, Queued, Queued, Queued, Queued,
    ];
    called_with("@all anything new?", at)
}

/// Two that answered, retro-bot's run as `last` has it, and the other six
/// as `rest`.
fn answered(rest: RunStatus, last: RunStatus) -> App {
    let done = RunStatus::Completed;
    let at = [rest, rest, done, rest, done, rest, rest, rest, last];
    let mut app = called_with("@all anything new?", at);
    let export = "The export test fails on main since 13:40: the file has no header row. It's #58.";
    let settings = "The settings sketch is ready to read on #61.";
    for (seq, id, run, text) in [
        (10, "qa", "r203", export),
        (20, "designer", "r205", settings),
    ] {
        let mut said = message(seq, "all", id, "bot", text);
        said.run_id = Some(run.into());
        app.update(posted(seq, &said));
    }
    let read = |(seq, run): (i64, &str)| called(seq, seq - 100, run, "read_file", "a.rs");
    let qas = (101..=105).map(|seq| (seq, "r203"));
    let designers = (106..=108).map(|seq| (seq, "r205"));
    app.update(Msg::Activity(qas.chain(designers).map(read).collect()));
    app
}

/// `app` after Forge's line about the roll call.
fn ended(mut app: App, line: &str) -> App {
    app.update(posted(30, &message(30, "all", "forge", "forge", line)));
    app
}

/// developer, named beside `@all`, has an ordinary run of its own.
fn one_named() -> App {
    use RunStatus::{Queued, Running};
    let at = [
        Running, Running, Running, Running, Queued, Queued, Queued, Queued, Queued,
    ];
    let mut app = called_with("@all @developer fix the export test", at);
    let mut runs = app.runs.clone();
    for run in runs.iter_mut().filter(|run| run.bot == "developer") {
        run.mode = "interactive".into();
    }
    app.update(Msg::Runs(runs));
    let mut bots = app.bots.clone();
    bots[1] = bot("developer", BotStatus::Running, Some(202));
    app.update(Msg::Bots(bots));
    app.frame = 1;
    app
}

const ASKED: &str = "     ▌ you 01:00
     ▌ @all anything new?
";
const TWO_ANSWERED: &str = "
     ❋ qa 01:00
     │ The export test fails on main since 13:40:
     │ the file has no header row. It's #58.
       · 5 reads

     ✺ designer 01:00
     │ The settings sketch is ready to read on #61.
       · 3 reads
";

/// The chat's own rows at 80×24, from its first message to its last words,
/// two columns in from the sidebar's edge.
fn chat_rows(app: &App, t: &Theme) -> String {
    let drawn = rows(&buffer(app, t, 80, 24));
    let edge = drawn[2].chars().position(|c| c == '│');
    let from = edge.map_or(0, |edge| edge + 1);
    let end = drawn.iter().rposition(|row| row.starts_with("───"));
    let above = drawn[..end.expect("the footer's rule")]
        .iter()
        .rposition(|row| row.starts_with("───"));
    let own = drawn[2..above.expect("the prompt's rule")].iter();
    let own = own.map(|row| row.chars().skip(from).collect::<String>());
    let own: Vec<String> = own.map(|row| format!("  {row}")).collect();
    let text: Vec<&str> = own.iter().map(|row| row.trim_end()).collect();
    text.join("\n").trim_end().to_string()
}

/// Each state of docs/design/roll-call.md, whole, and its chat and footer as
/// the sketch has them at 80×24.
#[test]
fn a_roll_call_as_drawn() {
    use RunStatus::{Completed, Failed, Queued};
    let all = |status| called_with("@all anything new?", [status; 9]);
    let reads_on = "^c stop reading";
    let quiet = "\n       forge 01:00 · Nobody had anything to add.";
    let failed = "\n       forge 01:00 · retro-bot couldn't answer:\n         run #209 says why.";
    let named = "     ▌ you 01:00
     ▌ @all @developer fix the export test

     ✶ developer

       8 bots haven't finished reading";
    let states = vec![
        (
            "just sent",
            just_sent(),
            format!("{ASKED}\n       9 bots haven't finished reading"),
            reads_on,
        ),
        (
            "halfway",
            answered(Queued, Failed),
            format!("{ASKED}{TWO_ANSWERED}\n       6 bots haven't finished reading"),
            reads_on,
        ),
        (
            "over, nobody had anything to add",
            ended(all(Completed), "Nobody had anything to add."),
            format!("{ASKED}{quiet}"),
            "",
        ),
        (
            "over, one couldn't answer",
            ended(
                answered(Completed, Failed),
                "retro-bot couldn't answer: run #209 says why.",
            ),
            format!("{ASKED}{TWO_ANSWERED}{failed}"),
            "",
        ),
        (
            "over, none failed",
            answered(Completed, Completed),
            format!("{ASKED}{TWO_ANSWERED}").trim_end().to_string(),
            "",
        ),
        (
            "a bot named beside @all",
            one_named(),
            named.to_string(),
            "^c stop run",
        ),
    ];
    for (name, app, chat, stops) in states {
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            for (width, height) in SIZES {
                let text = rows(&buffer(&app, &t, width, height));
                let at = format!("{name}, {width}×{height}, {colors}");
                println!("\n== {at}\n{}", text.join("\n"));
                let counted = chat.lines().last().filter(|_| !stops.is_empty());
                let line = text.iter().find(|row| row.contains("finished reading"));
                assert_eq!(line.is_some(), counted.is_some(), "{at}");
                let same = |line: &String| line.ends_with(counted.unwrap_or_default().trim());
                assert!(line.is_none_or(same), "{at}: {line:?}");
                let footer = text.last().expect("a footer");
                assert_eq!(footer.contains("^c"), !stops.is_empty(), "{at}: {footer}");
                assert!(footer.contains(stops), "{at}: {footer}");
                let state = if width == 60 && !stops.is_empty() {
                    "● on"
                } else {
                    "● Forge is on"
                };
                assert!(footer.ends_with(state), "{at}: {footer}");
            }
            let drawn = chat_rows(&app, &t);
            assert_eq!(
                drawn, chat,
                "{name}, {colors}:\n{drawn}\nthe sketch:\n{chat}"
            );
        }
    }
}

/// The chat's last words in `app`.
fn last_row(app: &App) -> String {
    let rows = chat_rows(app, &Theme::color());
    rows.lines().last().expect("a row").trim().to_string()
}

/// The last one isn't named either: it may finish and say nothing.
#[test]
fn the_line_counts_down_to_one_bot_and_goes_with_it() {
    use RunStatus::{Completed, Running};
    let mut at = [Completed; 9];
    at[3] = Running;
    let mut last = called_with("@all anything new?", at);
    assert_eq!(last_row(&last), "1 bot hasn't finished reading");
    last.switch_details_of(Screen::Chat);
    assert_eq!(last_row(&last), "1 bot hasn't finished reading", "details");
    let over = called_with("@all anything new?", [Completed; 9]);
    assert_eq!(last_row(&over), "▌ @all anything new?");
}

/// It's muted, and it doesn't move: nothing asks for another frame.
#[test]
fn the_line_is_muted_and_still() {
    let app = just_sent();
    let t = Theme::color();
    let drawn = buffer(&app, &t, 80, 24);
    let y = rows(&drawn).iter().position(|row| row.contains("9 bots"));
    let y = u16::try_from(y.expect("the line")).expect("a row");
    let muted = (32..63).all(|x| drawn[(x, y)].fg == t.muted.fg.expect("a color"));
    assert!(muted, "from its first cell to its last");
    assert!(!app.animating());
}

#[test]
fn a_roll_call_in_another_chat_isnt_counted_in_this_one() {
    let mut app = just_sent();
    let elsewhere = |run: &RunSummary| RunSummary {
        channel: "ops".into(),
        ..run.clone()
    };
    let runs = app.runs.iter().map(elsewhere).collect();
    app.update(Msg::Runs(runs));
    assert_eq!(last_row(&app), "▌ @all anything new?");
}

/// The footer of `app`, whole.
fn footer(app: &App, size: (u16, u16)) -> String {
    let drawn = rows(&buffer(app, &Theme::color(), size.0, size.1));
    drawn.last().expect("a footer").clone()
}

/// Wide enough for the footer to say all it has, and high enough for a bot
/// at work to have a line of its own for it in the sidebar.
const WIDE: (u16, u16) = (164, 25);

/// Four of the nine are at work; the line counts them while it's in view.
#[test]
fn the_footer_counts_who_reads_only_while_the_line_is_out_of_view() {
    let mut app = just_sent();
    app.update(Msg::Resized {
        width: WIDE.0,
        height: WIDE.1,
    });
    assert!(footer(&app, WIDE).ends_with("● Forge is on"));
    for seq in 2..40 {
        app.update(posted(seq, &message(seq, "all", "you", "you", "and?")));
    }
    assert!(
        footer(&app, WIDE).ends_with("● Forge is on"),
        "at the newest"
    );
    app.scroll_chat(-3);
    let counted = "● Forge is on · 4 bots working";
    let said = footer(&app, WIDE);
    assert!(said.ends_with(counted), "scrolled away: {said}");
    app.scroll_chat(3);
    assert!(footer(&app, WIDE).ends_with("● Forge is on"), "back");
    app.open("@developer");
    let said = footer(&app, WIDE);
    assert!(said.ends_with(counted), "in another chat: {said}");
}

/// What the sidebar's row of the lead says at 80×24 and 120×40.
fn leads_rows(app: &App) -> [String; 2] {
    [(80, 24), (120, 40)].map(|(width, height)| {
        let drawn = rows(&buffer(app, &Theme::color(), width, height));
        let mut side = drawn.iter().skip(2).filter_map(|row| row.split('│').next());
        let row = side.find(|row| row.contains("✹ lead"));
        row.expect("the lead's row").trim().to_string()
    })
}

/// The sidebar says nothing of a roll call, of the lead as of the others.
#[test]
fn the_leads_row_says_it_works_only_when_it_does_more_than_read() {
    let mut app = just_sent();
    assert_eq!(leads_rows(&app), ["✹ lead", "✹ lead"]);
    let mut runs = app.runs.clone();
    runs.push(RunSummary {
        bot: "lead".into(),
        ..run(150, "shop", RunStatus::Running)
    });
    app.update(Msg::Runs(runs));
    for row in leads_rows(&app) {
        assert!(
            row.starts_with("✹ lead  ") && row.ends_with("  working"),
            "{row}"
        );
    }
}

/// developer was on a card in its own chat as you asked everyone.
#[test]
fn a_bot_at_work_on_a_card_is_said_to_work_though_it_reads_too() {
    let mut app = just_sent();
    let mut runs = app.runs.clone();
    let mut cards = run(150, "@developer", RunStatus::Running);
    cards.card = Some(61);
    runs.push(cards);
    app.update(Msg::Runs(runs));
    let mut bots = app.bots.clone();
    bots[1] = bot("developer", BotStatus::Running, Some(150));
    app.update(Msg::Bots(bots));
    assert!(app.animating(), "its spark spins");
    let drawn = rows(&buffer(&app, &Theme::color(), WIDE.0, WIDE.1));
    let row = drawn.iter().find(|row| row.contains("·✢· developer"));
    let row = row.expect("developer, at work");
    assert!(row.contains("  working "), "{row}");
    let all_said = drawn.last().expect("a footer");
    assert!(all_said.ends_with("● Forge is on"), "{all_said}");
    assert_eq!(last_row(&app), "9 bots haven't finished reading");
    let text = drawn.join("\n");
    assert!(
        text.contains("^c stop reading"),
        "its run isn't here: {text}"
    );
    // Each bot once, developer too.
    app.show(Screen::Board, Focus::Within);
    let said = footer(&app, WIDE);
    assert!(said.ends_with("● Forge is on · 4 bots working"), "{said}");
    // With its row out of view, the line alone doesn't say what it does.
    app.show(Screen::Chat, Focus::Typing);
    let mut bots = app.bots.clone();
    bots.extend((1..=30).map(|n| bot(&format!("bot-{n}"), BotStatus::Idle, None)));
    bots.rotate_left(2);
    app.update(Msg::Bots(bots));
    let said = footer(&app, WIDE);
    assert!(said.ends_with("● Forge is on · 4 bots working"), "{said}");
}

/// On the factory page a run's line says how long it has gone on.
#[test]
fn the_factory_page_moves_while_bots_only_read() {
    let mut app = just_sent();
    app.show(Screen::Factory, Focus::Within);
    assert!(app.animating());
    let mut queued = called_with("@all anything new?", [RunStatus::Queued; 9]);
    queued.show(Screen::Factory, Focus::Within);
    assert!(!queued.animating(), "none has begun");
}

#[test]
fn the_line_stays_when_forge_stops() {
    let mut app = just_sent();
    app.update(Msg::Disconnected);
    assert_eq!(last_row(&app), "9 bots haven't finished reading");
    assert!(footer(&app, (120, 40)).contains("× Forge stopped"));
}
