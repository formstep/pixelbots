//! What your answers to asks leave in the lead's chat, a project's chat and
//! on a card, with the details off and on (spec §17.2):
//! `cargo test -p forge --locked --bin forge what_your_answers_leave_as_drawn -- --nocapture --test-threads 1`

use super::{App, Msg, Theme, assert_holds, buffer, message, rows, run};
use crate::tui::app::{Effect, Focus, Request};
use crate::tui::keys::asks::tests::{ask, show};
use crate::tui::messages::{Older, Page, Place};
use forge_proto::{
    ApprovalKind, ApprovalNotice, AskEnded, Ending, GrantScope, MessageInfo, RunStatus,
};

type Size = (u16, u16);
const SIZES: [Size; 3] = [(60, 20), (80, 24), (120, 40)];

const PLACES: [&str; 3] = ["all", "shop", "#83"];

/// How forged begins what an ask for a command asks, and no other.
const ASKS_TO_RUN: &str = "developer asks to run";

const CHAINED: &str = "cargo fmt --all && cargo clippy --workspace --all-targets --locked -- -D \
                       warnings && cargo test -p forge --locked --bin forge -- drawn::card";
const WORDS: &str = "say in the card which of the tests failed before your change and which only \
                     after it, and what you make of the ones that fail one time in five, then ask \
                     again with the command for those alone";

fn answered(answer: GrantScope, edited: bool) -> Ending {
    Ending::Answered { answer, edited }
}

/// What's said in a place, one after another.
struct Said {
    place: String,
    all: Vec<MessageInfo>,
}

impl Said {
    fn on(place: &str) -> Self {
        Self {
            place: place.into(),
            all: Vec::new(),
        }
    }

    fn say(&mut self, who: &str, kind: &str, text: &str) -> &mut MessageInfo {
        let seq = i64::try_from(self.all.len()).expect("few") + 1;
        let mut said = message(seq, &self.place, who, kind, text);
        said.run_id = (kind != "you").then(|| "r1".into());
        self.all.push(said);
        self.all.last_mut().expect("it's there")
    }

    fn developer(&mut self, text: &str) {
        self.say("developer", "bot", text);
    }

    /// Ask `id` of `kind`, and `answer`, Forge's line about yours, if there
    /// is one; it ended so, if it has and that's known.
    fn asked(
        &mut self,
        (id, kind): (u64, ApprovalKind),
        what: &str,
        answer: Option<&str>,
        how: Option<Ending>,
    ) {
        let ended = how.map(|how| AskEnded {
            kind,
            command: what.starts_with(ASKS_TO_RUN),
            how,
        });
        let asks = self.say("forge", "forge", what);
        asks.approval = Some(ApprovalNotice::Asks {
            id,
            what: what.into(),
        });
        asks.ended = ended;
        if let Some(answer) = answer {
            let answers = self.say("forge", "forge", answer);
            answers.approval = Some(ApprovalNotice::Answers { id });
            answers.ended = ended;
        }
    }

    /// Ask `id` to run `command`.
    fn command(&mut self, id: u64, command: &str, answer: Option<&str>, how: Option<Ending>) {
        let what = format!("{ASKS_TO_RUN} `{command}`");
        self.asked((id, ApprovalKind::Permission), &what, answer, how);
    }

    /// Ask `id` to run `command`, which you allowed once.
    fn allowed(&mut self, id: u64, command: &str) {
        let answer = format!("You allowed `{command}` once.");
        let once = answered(GrantScope::Once, false);
        self.command(id, command, Some(&answer), Some(once));
    }

    /// The place, open in a terminal of `size` with all of it loaded.
    fn open(self, (width, height): Size) -> App {
        let mut app = crate::tui::project::tests::forty();
        app.update(Msg::Resized { width, height });
        match forge::text::card_of(&self.place) {
            Some(card) => app.open_card(card),
            None => app.go_to_chat(&self.place, Focus::Typing),
        };
        app.update(Msg::Runs(vec![run(1, &self.place, RunStatus::Waiting)]));
        app.update(Msg::History {
            channel: self.place,
            page: Page::new(self.all),
        });
        app
    }
}

/// A run you gave three plain yeses.
fn only_yes(place: &str) -> Said {
    let mut said = Said::on(place);
    said.developer("I'll look at the test first.");
    said.allowed(1, "cargo test -p export --locked");
    said.asked(
        (2, ApprovalKind::Budget),
        "Run #1 of @developer reached its tool-call budget (200 calls). Continue with 200 more \
         tool calls, or stop it",
        Some("You let run #1 go on: 200 more tool calls."),
        Some(answered(GrantScope::Once, false)),
    );
    said.command(
        3,
        "cargo test",
        Some("You allowed `cargo test …` for the rest of this run."),
        Some(answered(GrantScope::Run, false)),
    );
    let work = "developer asks qa for work";
    let once = Some(answered(GrantScope::Once, false));
    said.asked((4, ApprovalKind::RunStart), work, None, once);
    said.command(5, "git push", None, Some(Ending::Superseded));
    said.developer("The fix is in, and the tests pass.");
    said
}

/// Each that keeps its line, the first a plain yes that doesn't.
fn that_stay(place: &str) -> Said {
    let mut said = Said::on(place);
    said.developer("I'll look at the test first.");
    said.allowed(1, CHAINED);
    let no = format!("You denied `{CHAINED}`, and developer is told why: \"{WORDS}\".");
    let deny = Some(answered(GrantScope::Deny, false));
    said.command(2, CHAINED, Some(&no), deny);
    said.command(3, CHAINED, None, Some(Ending::Expired));
    let edited = "You allowed `cargo test -p export` (as you edited it) once.";
    let once = answered(GrantScope::Once, true);
    said.command(4, CHAINED, Some(edited), Some(once));
    let kept = "You allowed `cargo test …` for developer on this Mac, from now on.";
    let mac = answered(GrantScope::Mac, false);
    said.command(5, CHAINED, Some(kept), Some(mac));
    said.asked(
        (6, ApprovalKind::Trust),
        "`bots/developer/bot.toml` changed outside Forge",
        Some("You trusted the change to `bots/developer/bot.toml`; it applies now."),
        Some(answered(GrantScope::Once, false)),
    );
    said.asked(
        (7, ApprovalKind::Question),
        "developer asks you about \"which of the two fixes\"",
        Some("You answered developer: \"the one that reads the clock once\""),
        Some(answered(GrantScope::Once, false)),
    );
    // Its ask is gone from the store.
    said.command(8, "ls", Some("You allowed `ls` once."), None);
    said
}

/// Asks no line of your answer follows: each says itself how it ended, but
/// a mention. The last two only do with the steps.
fn without_an_answer_line(place: &str) -> Said {
    let mut said = Said::on(place);
    let no = Some(answered(GrantScope::Deny, false));
    let yes = Some(answered(GrantScope::Once, false));
    let work = "developer asks qa for work";
    said.asked((1, ApprovalKind::RunStart), work, None, no);
    let brief = "qa proposes the brief csv-export";
    said.asked((2, ApprovalKind::Brief), brief, None, no);
    let term = "qa proposes the glossary term `Order`";
    said.asked((3, ApprovalKind::Term), term, None, yes);
    let mention = "developer mentioned you";
    said.asked((4, ApprovalKind::Mention), mention, None, yes);
    said.command(5, CHAINED, None, Some(Ending::Expired));
    said.asked((6, ApprovalKind::RunStart), work, None, yes);
    said.command(7, "git push", None, Some(Ending::Superseded));
    said
}

type State = (&'static str, fn(&str) -> Said);
const STATES: [State; 3] = [
    ("three plain yeses", only_yes),
    ("those that stay", that_stay),
    ("without an answer line", without_an_answer_line),
];

#[test]
fn what_your_answers_leave_as_drawn() {
    for (name, said) in STATES {
        for place in PLACES {
            for size in SIZES {
                let mut app = said(place).open(size);
                for details in ["off", "on"] {
                    for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                        let shown = rows(&buffer(&app, &t, size.0, size.1));
                        let (width, height) = size;
                        println!(
                            "\n== {name}, {place}, details {details}, {width}×{height}, {colors}\n"
                        );
                        println!("{}", shown.join("\n"));
                        let sketches = SKETCHES.iter();
                        for (.., sketch) in sketches.filter(|(state, of, on, _)| {
                            (*state, *of, *on) == (name, size, details)
                        }) {
                            assert_holds(&shown, sketch, &format!("{name} in {place}"));
                        }
                    }
                    app.switch_details();
                }
            }
        }
    }
}

/// The rows of a state in a terminal of a size, with the details off or on.
const SKETCHES: &[(&str, Size, &str, &str)] = &[
    (
        "those that stay",
        (120, 40),
        "off",
        "       forge 01:00 · you denied `cargo fmt --all && cargo clippy --workspace --a…`,
         and developer is told why: \"say in the card which of the tests failed before
         your change and which only after it, and what you make of the ones that fail
         one time in five, then ask again with the command for those alone\"
       forge 01:00 · developer asks to run `cargo fmt --all && cargo clippy --wor…`
         · ended without your answer",
    ),
    (
        "without an answer line",
        (120, 40),
        "off",
        "       forge 01:00 · developer asks qa for work · you said no
       forge 01:00 · qa proposes the brief csv-export · you said no
       forge 01:00 · qa proposes the glossary term `Order` · you said yes
       forge 01:00 · developer mentioned you
       forge 01:00 · developer asks to run `cargo fmt --all && cargo clippy --wor…`
         · ended without your answer",
    ),
    (
        "without an answer line",
        (120, 40),
        "on",
        "       forge 01:00 · developer asks qa for work · you said yes
       forge 01:00 · developer asks to run `git push` · Forge took it back",
    ),
    (
        "three plain yeses",
        (80, 24),
        "off",
        "   ▚▄▞ developer
     │ I'll look at the test first.

     │ The fix is in, and the tests pass.",
    ),
    (
        "three plain yeses",
        (80, 24),
        "on",
        "     │ I'll look at the test first.

       forge 01:00 · you allowed `cargo test -p export --locked` once
       forge 01:00 · you let run #1 go on: 200 more tool calls
       forge 01:00 · you allowed `cargo test …` for the rest of this run
       forge 01:00 · developer asks qa for work · you said yes
       forge 01:00 · developer asks to run `git push` · Forge took it
         back
",
    ),
    (
        "those that stay",
        (80, 24),
        "off",
        "         and developer is told why: \"say in the card which of the tests
         failed before your change and which only after it, and what you
         make of the ones that fail one time in five, then ask again with
         the command for those alone\"
       forge 01:00 · developer asks to run `cargo fmt --all && cargo cl…`
         · ended without your answer
       forge 01:00 · you allowed `cargo test -p export` (as you edited
         it) once
       forge 01:00 · you allowed `cargo test …` for developer on this
         Mac, from now on
       forge 01:00 · you trusted the change to `bots/developer/bot.toml`;
         it applies now
       forge 01:00 · you answered developer: \"the one that reads the
         clock once\"
       forge 01:00 · you allowed `ls` once",
    ),
    (
        "those that stay",
        (80, 24),
        "on",
        "       forge 01:00 · developer asks to run `cargo fmt --all && cargo
         clippy --workspace --all-targets --locked -- -D warnings && cargo
         test -p forge --locked --bin forge -- drawn::card` · ended without
         your answer
       forge 01:00 · you allowed `cargo test -p export` (as you edited",
    ),
    (
        "those that stay",
        (60, 20),
        "off",
        "         --all && cargo clippy --workspace…` · ended
         without your answer
       forge 01:00 · you allowed `cargo test -p
         export` (as you edited it) once",
    ),
    (
        "without an answer line",
        (60, 20),
        "off",
        "       forge 01:00 · developer asks qa for work · you
         said no
       forge 01:00 · qa proposes the brief csv-export
         · you said no
       forge 01:00 · qa proposes the glossary term
         `Order` · you said yes
       forge 01:00 · developer mentioned you
       forge 01:00 · developer asks to run `cargo fmt
         --all && cargo clippy --workspace…` · ended
         without your answer",
    ),
    (
        "without an answer line",
        (60, 20),
        "on",
        "       forge 01:00 · developer asks qa for work · you
         said yes
       forge 01:00 · developer asks to run `git push`
         · Forge took it back",
    ),
    (
        "without an answer line",
        (80, 24),
        "off",
        "       forge 01:00 · developer asks qa for work · you said no
       forge 01:00 · qa proposes the brief csv-export · you said no
       forge 01:00 · qa proposes the glossary term `Order` · you said yes
       forge 01:00 · developer mentioned you
       forge 01:00 · developer asks to run `cargo fmt --all && cargo cl…`
         · ended without your answer",
    ),
    (
        "without an answer line",
        (80, 24),
        "on",
        "       forge 01:00 · developer asks qa for work · you said yes
       forge 01:00 · developer asks to run `git push` · Forge took it
         back",
    ),
];

/// A rule you allowed is whole at 60 columns, in as many rows as it takes:
/// all of it counts.
#[test]
fn a_rule_you_allowed_is_never_cut_as_drawn() {
    const RULE: &str = "cargo clippy --workspace --all-targets --locked --message-format short …";
    for (answer, reach) in [
        (GrantScope::Run, "for the rest of this run"),
        (GrantScope::Mac, "for developer on this Mac, from now on"),
    ] {
        for place in PLACES {
            let mut said = Said::on(place);
            let line = format!("You allowed `{RULE}` {reach}.");
            said.command(1, CHAINED, Some(&line), Some(answered(answer, true)));
            let app = said.open((60, 20));
            for t in [Theme::color(), Theme::plain()] {
                let shown = rows(&buffer(&app, &t, 60, 20));
                println!("\n== {reach}, {place}\n\n{}", shown.join("\n"));
                let words: Vec<&str> = shown.iter().flat_map(|r| r.split_whitespace()).collect();
                let whole = format!("you allowed `{RULE}` {reach}");
                assert!(words.join(" ").contains(&whole), "{reach} in {place}");
            }
        }
    }
}

/// Only a command is cut: the file you refused, or the tool, is named whole,
/// in as many rows as it takes.
#[test]
fn a_file_or_a_tool_you_refused_is_never_cut_as_drawn() {
    const FILE: &str = "crates/forge/src/tui/view/drawn/answers/of_a_long_name.rs";
    const TOOL: &str = "issue-tracker.list_every_comment_of_an_issue_with_its_author";
    let no = answered(GrantScope::Deny, false);
    let denied = |what: &str| format!("You denied {what}; developer is told nothing ran.");
    let (write, call) = (format!("write `{FILE}`"), format!("`{TOOL}`"));
    for (name, asks, answer, how) in [
        (FILE, &write, Some(denied(&write)), no),
        (FILE, &write, None, Ending::Expired),
        (TOOL, &call, Some(denied(&call)), no),
    ] {
        for place in PLACES {
            for size in SIZES {
                let mut said = Said::on(place);
                let what = format!("developer asks to {asks}");
                let ask = (1, ApprovalKind::Permission);
                said.asked(ask, &what, answer.as_deref(), Some(how));
                let app = said.open(size);
                for t in [Theme::color(), Theme::plain()] {
                    let shown = rows(&buffer(&app, &t, size.0, size.1));
                    println!("\n== {how:?}, {place}, {size:?}\n\n{}", shown.join("\n"));
                    let letters: String = shown.iter().flat_map(|r| r.split_whitespace()).collect();
                    let whole = format!("`{name}`");
                    assert!(letters.contains(&whole), "{how:?} in {place}, {size:?}");
                }
            }
        }
    }
}

/// An ask that still waits is whole and names the key that shows it, on
/// each page and at every size.
#[test]
fn an_ask_that_waits_is_whole_as_drawn() {
    for place in PLACES {
        for size in SIZES {
            let mut said = Said::on(place);
            said.command(6, "cargo fmt", None, None);
            said.command(7, CHAINED, None, None);
            let mut app = said.open(size);
            let both = [(6, "cargo fmt"), (7, CHAINED)];
            let asks = both.map(|(id, line)| ask(id, place, line, &["cargo …"]));
            show(&mut app, asks.to_vec());
            app.show(app.screen, Focus::Typing);
            for t in [Theme::color(), Theme::plain()] {
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {place}, {size:?}\n\n{}", shown.join("\n"));
                assert!(!shown.concat().contains("/asks shows it"));
            }
            let index = app.entries().len() - 1;
            let line = app.notice(index).expect("its line").text;
            let whole = format!("developer asks to run `{CHAINED}` · waits for you · ^o shows it");
            assert_eq!(line, whole);
        }
    }
}

/// What forged answers of `all` that was said before `before`.
fn page(all: &[MessageInfo], before: Option<i64>) -> Page {
    let until = before.unwrap_or(i64::MAX);
    let earlier: Vec<_> = all.iter().filter(|m| m.seq < until).cloned().collect();
    let ask = usize::try_from(Page::ASK).expect("a page");
    Page::new(earlier[earlier.len().saturating_sub(ask)..].to_vec())
}

/// `said` as it opens in a terminal of `size`, forged answering every page
/// that's asked for; and how many were.
fn opened(mut said: Said, size: Size) -> (App, usize) {
    let all = std::mem::take(&mut said.all);
    let place = said.place.clone();
    let mut app = said.open(size);
    // Its newest page comes only now.
    app.logs.remove(&place);
    let mut effects = app.update(Msg::History {
        channel: place.clone(),
        page: page(&all, None),
    });
    let mut pages = 1;
    while let Some(before) = effects.iter().find_map(|effect| match effect {
        Effect::Request(Request::LoadOlder { before, .. }) => Some(*before),
        _ => None,
    }) {
        pages += 1;
        effects = app.update(Msg::Older {
            channel: place.clone(),
            answer: Ok(page(&all, Some(before))),
        });
    }
    (app, pages)
}

/// 650 plain yeses between what developer wrote first and last, and the same
/// place without them.
#[test]
fn a_place_of_1300_answers_opens_at_its_newest_message_as_one_without() {
    let talk = |said: &mut Said, from: usize, until: usize| {
        for n in from..until {
            said.developer(&format!("Step {n} is done."));
        }
    };
    for place in PLACES {
        for size in SIZES {
            let mut without = Said::on(place);
            talk(&mut without, 0, 60);
            let mut with = Said::on(place);
            talk(&mut with, 0, 57);
            for id in 0..650 {
                with.allowed(id, CHAINED);
            }
            talk(&mut with, 57, 60);
            for said in [&mut without, &mut with] {
                // The same clock, whatever stands between.
                said.all.iter_mut().for_each(|m| m.ts_ms = 1);
            }
            let (plain, _) = opened(without, size);
            let began = std::time::Instant::now();
            let (app, pages) = opened(with, size);
            println!("{place}, {size:?}: {pages} pages in {:?}", began.elapsed());
            assert!(pages <= 7, "each page once: {pages}");
            assert_eq!(app.place, Place::Newest);
            for t in [Theme::color(), Theme::plain()] {
                let [with, without] =
                    [&app, &plain].map(|app| rows(&buffer(app, &t, size.0, size.1)));
                assert_eq!(with, without, "{place}, {size:?}");
                assert!(with.concat().contains("Step 59 is done."));
            }
        }
    }
}

/// Lines you're not shown are nothing new: they leave no mark, and you stay
/// where you read, at the newest message or above it. The ask is posted
/// while it waits, and ends after.
#[test]
fn answers_that_leave_no_line_mark_nothing_new() {
    for place in PLACES {
        for size in SIZES {
            for up in [0, 10] {
                let mut said = Said::on(place);
                for n in 0..60 {
                    said.developer(&format!("Step {n} is done."));
                }
                let mut later = Said::on(place);
                later.all = said.all.clone();
                later.allowed(1, CHAINED);
                let [asks, answers] = &later.all[60..] else {
                    panic!("an ask and its answer")
                };
                let (mut app, _) = opened(said, size);
                app.scroll_chat(-up);
                let drawn = |app: &App| rows(&buffer(app, &Theme::color(), size.0, size.1));
                let before = drawn(&app);
                app.update(crate::tui::app::tests::posted(asks.seq, asks));
                let waits = drawn(&app).concat().contains(ASKS_TO_RUN);
                assert_eq!(waits, up == 0, "its line is the newest");
                app.asks.have_ended(asks.ended.map(|ended| (1, ended)));
                app.update(crate::tui::app::tests::posted(answers.seq, answers));
                let now = drawn(&app);
                assert_eq!(now, before, "{place}, {size:?}, {up} up");
                let cue = now.concat().contains("↓ newer messages");
                assert_eq!(cue, up > 0, "only of what you left below");
            }
        }
    }
}

/// With the details off again, a page left short is filled; a load that
/// failed is yours to try again.
#[test]
fn a_page_left_short_is_filled_and_a_failed_load_isnt_tried_by_itself() {
    let mut said = Said::on("#83");
    for id in 0..650 {
        said.allowed(id, "ls");
    }
    let all = said.all.clone();
    said.all = Vec::new();
    let mut app = said.open((80, 24));
    app.logs.clear();
    app.switch_details();
    let asked = app.update(Msg::History {
        channel: "#83".into(),
        page: page(&all, None),
    });
    assert_eq!(asked, [], "its lines fill it");
    let asked = crate::tui::keys::tests::press(&mut app, super::KeyCode::Char('v'));
    let older = |before| {
        let channel = "#83".into();
        vec![Effect::Request(Request::LoadOlder { channel, before })]
    };
    assert_eq!(asked, older(1101));
    let asked = app.update(Msg::Older {
        channel: "#83".into(),
        answer: Err("the disk is full".into()),
    });
    assert_eq!(asked, []);
    assert!(matches!(app.older(), Older::Failed(_)));
}
