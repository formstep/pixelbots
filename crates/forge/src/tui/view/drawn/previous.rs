//! The way to your previous message on the prompt's rule, and what the footer
//! says while one is looked for (docs/design/previous-message-screens.md),
//! beside the sketch's rows. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge your_previous_message_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{assert_holds, buffer, rows};
use crate::tui::activity::tests::called;
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg};
use crate::tui::card_page::tests::{asking, at};
use crate::tui::keys::asks::tests::{ask, show};
use crate::tui::keys::tests::{confirm, ctrl, press, run, type_text};
use crate::tui::messages::tests::{none_said, older};
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, forty, resize};
use crate::tui::theme::Theme;
use crate::tui::to_card::tests::{Comes, sent};
use crate::tui::yours::tests::{answered, mostly_bots, of_bots, on_a_card};
use forge_proto::{LEAD_CHAT, RunStatus};
use ratatui::crossterm::event::KeyCode;

type Size = (u16, u16);

/// A state's name, and the app in it in a terminal of that size.
type State = (&'static str, fn(Size) -> App);

const SAID: &str = " ↑ previous message ^p ";

const STATES: &[State] = &[
    ("The end of a long answer", |size| asked(LEAD_CHAT, size)),
    ("After ^p, with a draft begun", |size| {
        let mut app = asked(LEAD_CHAT, size);
        type_text(&mut app, "And could #91 wait until");
        ctrl(&mut app, 'p');
        app
    }),
    ("After ^p", |size| {
        let mut app = asked(LEAD_CHAT, size);
        ctrl(&mut app, 'p');
        app
    }),
    ("A project's chat, after ^p", |size| {
        let mut app = asked("shop", size);
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
        ctrl(&mut app, 'p');
        app
    }),
    ("Nothing of yours above", |size| {
        let mut app = asked(LEAD_CHAT, size);
        ctrl(&mut app, 'p');
        ctrl(&mut app, 'p');
        press(&mut app, KeyCode::PageDown);
        press(&mut app, KeyCode::PageUp);
        press(&mut app, KeyCode::PageUp);
        app
    }),
    ("Words at the left that leave room", |size| {
        let mut app = on_a_card();
        resize(&mut app, size);
        press(&mut app, KeyCode::Tab);
        type_text(&mut app, "And the weekday");
        app.scroll_chat(-2);
        app
    }),
    ("Keys at the left", |size| {
        let mut app = asked(LEAD_CHAT, size);
        type_text(&mut app, "@developer look");
        confirm(&mut app, &["developer"]);
        ctrl(&mut app, 'p');
        app
    }),
    ("Longer words there", |size| {
        let mut app = asked(LEAD_CHAT, size);
        type_text(&mut app, "@developer take #83");
        let mut app = sent(app, Comes::Run, 83);
        ctrl(&mut app, 'p');
        app
    }),
    ("The prompt hidden", |size| {
        let mut app = asked(LEAD_CHAT, size);
        app.put_keys(Focus::Navigating);
        press(&mut app, KeyCode::BackTab);
        ctrl(&mut app, 'p');
        app
    }),
    ("Over an ask", |size| {
        let mut app = asked(LEAD_CHAT, size);
        let command = "cargo test --workspace --locked";
        show(
            &mut app,
            vec![ask(7, LEAD_CHAT, command, &["cargo test …"])],
        );
        ctrl(&mut app, 'p');
        app
    }),
    ("On a card", |size| {
        let mut app = on_a_card();
        resize(&mut app, size);
        app
    }),
    ("On a card that asks", |size| {
        let mut app = asking();
        resize(&mut app, size);
        app
    }),
    ("Looking for it", |size| {
        let mut app = of_the_lead(1000, size);
        ctrl(&mut app, 'p');
        app
    }),
    ("None at all", |size| {
        let mut app = of_the_lead(60, size);
        ctrl(&mut app, 'p');
        app
    }),
    ("None in 5 pages", |size| {
        let mut app = of_the_lead(3000, size);
        let effects = ctrl(&mut app, 'p');
        answered(&mut app, effects, &[]);
        app
    }),
    ("None in 5 pages before one of yours", |size| {
        let mut app = of_bots(3000, &[2901]);
        resize(&mut app, size);
        ctrl(&mut app, 'p');
        let effects = ctrl(&mut app, 'p');
        answered(&mut app, effects, &[]);
        app
    }),
    ("A page failed", |size| {
        let mut app = of_the_lead(1000, size);
        ctrl(&mut app, 'p');
        older(&mut app, Err("can't reach forged".into()));
        app
    }),
    ("Found after a failed page", |size| {
        let mut app = of_the_lead(1000, size);
        ctrl(&mut app, 'p');
        older(&mut app, Err("can't reach forged".into()));
        ctrl(&mut app, 'p');
        older(&mut app, Ok(mostly_bots(0, Some(801), &[790])));
        app
    }),
];

/// The lead's chat where `newest` messages are a bot's.
fn of_the_lead(newest: i64, size: Size) -> App {
    let mut app = of_bots(newest, &[]);
    resize(&mut app, size);
    app
}

const QUESTION: &str = "Which of the open cards can start today, and what does each need from me? \
                        Leave out what can wait until January.";

const ANSWER: &str = "\
Four can start today, and two should wait.

## Ready to go

#88 is the smallest: the total on the invoice is rounded twice. The plan is on the card, and \
developer has read the code it touches.

#89 prints the same invoice as a PDF. It waits for #88, since both change how a line is laid out.

#91 gives the export an address of its own. The work is small, but whoever has the old address \
saved gets nothing there, so it's a choice and not a fix.

#92 needs a day, and it blocks nothing.

#91 has no bot. developer fits: it wrote the export that #91 changes.

## What each needs from you

- #88: a yes to its plan, which is on the card
- #89: nothing; it starts when #88 is done
- #91: who does it, and whether the old address keeps working
- #92: the text of the mail, or a yes to the one writer has drafted

## What can wait

#94 and #95 only matter once the shop has a second country. I'd leave them in Backlog and look \
again in January.

## What I looked at

- the plan on each card, and what its bot has read
- the runs of the last week, and what they cost
- the mail that asks for the old address
- the shops that would see a change
- the calendar: nobody is away before the 2nd

If you say so I move #88 to Ready now, and #89 follows by itself. #91 needs your answer first: I \
don't want developer to guess at the address.";

/// `chat` at the end of Travis's long answer to your second question.
fn asked(chat: &str, size: Size) -> App {
    let mut app = forty();
    resize(&mut app, size);
    none_said(&mut app, chat);
    app.go_to_chat(chat, Focus::Typing);
    let said = [
        ("you", "you", 2, "Which cards are open?"),
        ("lead", "bot", 3, "#88 to #95, and none of them is late."),
        ("you", "you", 12, QUESTION),
        ("lead", "bot", 12, ANSWER),
    ];
    for (seq, (who, kind, minute, text)) in (1..).zip(said) {
        let mut said = message(seq, chat, who, kind, text);
        said.ts_ms = at(9, minute);
        app.update(posted(seq, &said));
    }
    let reads = (0..14).map(|n| called(100 + n, at(9, 13), "run-1", "read_file", "src/invoice.rs"));
    app.update(Msg::Activity(reads.collect()));
    app
}

#[test]
fn your_previous_message_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            let app = state(size);
            let shown = [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")];
            for (t, colors) in shown {
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
                for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == size.0) {
                    assert_holds(&shown, sketch, name);
                }
                assert_in_its_place(&shown, size, name);
            }
        }
    }
}

#[test]
fn every_sketch_is_of_a_state() {
    for (sketched, ..) in SKETCHES {
        let mut states = STATES.iter();
        assert!(states.any(|(name, _)| name == sketched), "{sketched}");
    }
}

/// The words are on one row at most, and start 50 cells from the right edge
/// wherever they are.
fn assert_in_its_place(shown: &[String], (width, _): Size, name: &str) {
    let said = shown
        .iter()
        .filter(|row| row.contains("previous message ^p"));
    for row in said {
        let (before, _) = row.split_once(SAID).expect("whole");
        let at = before.chars().count();
        assert_eq!(at, usize::from(width) - 50, "{name}: {row}");
    }
}

/// The accent marks where it goes and the key is muted; without color the
/// arrow and the words are all there is.
#[test]
fn its_words_are_in_the_accent_and_its_key_muted() {
    for t in [Theme::color(), Theme::plain()] {
        let drawn = buffer(&asked(LEAD_CHAT, SMALL), &t, SMALL.0, SMALL.1);
        let rule = SMALL.1 - 4;
        let look = |x: u16| drawn[(x, rule)].style();
        let (arrow, key) = (look(31), look(50));
        assert_eq!(drawn[(31, rule)].symbol(), "↑");
        assert_eq!(drawn[(50, rule)].symbol(), "^");
        assert_eq!(arrow.fg, t.accent.fg.or(arrow.fg));
        assert_eq!(key.fg, t.muted.fg.or(key.fg));
        assert_eq!(arrow.fg == key.fg, t.accent.fg == t.muted.fg);
    }
}

/// The sketch's rows of a state, in a terminal this wide.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        "The end of a long answer",
        80,
        "     │ If you say so I move #88 to Ready now, and #89 follows by itself. #91
     │ needs your answer first: I don't want developer to guess at the
     │ address.
       · 14 reads
────────────────────────────── ↑ previous message ^p ───────────────────────────
 ❯ Write to lead · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ⏎ send to lead   esc then ←/→ view                           ● Forge is on",
    ),
    (
        "After ^p, with a draft begun",
        80,
        "     ▌ you
     ▌ Which of the open cards can start today, and what does each need from
     ▌ me? Leave out what can wait until January.

   ▟█▙ lead
     │ Four can start today, and two should wait.
     │
     │ Ready to go
     │
     │ #88 is the smallest: the total on the invoice is rounded twice. The
     │ plan is on the card, and developer has read the code it touches.
     │
     │ #89 prints the same invoice as a PDF. It waits for #88, since both
     │ change how a line is laid out.
     │
     │ #91 gives the export an address of its own. The work is small, but
     │ whoever has the old address saved gets nothing there, so it's a choice
     │ and not a fix.
────────────────────────────── ↑ previous message ^p ─ ↓ newer messages pgdn ───
 ❯ And could #91 wait until
────────────────────────────────────────────────────────────────────────────────
   ⏎ send to lead   @ a bot   esc then ←/→ view                 ● Forge is on",
    ),
    (
        "After ^p",
        60,
        "     ▌ you
     ▌ Which of the open cards can start today, and what
     ▌ does each need from me? Leave out what can wait
     ▌ until January.

   ▟█▙ lead
     │ Four can start today, and two should wait.
     │
     │ Ready to go
     │
     │ #88 is the smallest: the total on the invoice is
     │ rounded twice. The plan is on the card, and
     │ developer has read the code it touches.
     │
────────── ↑ previous message ^p ── ↓ newer messages end ───",
    ),
    (
        "A project's chat, after ^p",
        164,
        "                             ├──────────────────────────────────────────────────────────────────────────────────── ↑ previous message ^p ── ↓ newer messages end ───",
    ),
    (
        "Nothing of yours above",
        80,
        "─────────────────────────────────────────────────────── ↓ newer messages end ───",
    ),
    (
        "Words at the left that leave room",
        80,
        "── developer works on ──────── ↑ previous message ^p ─ ↓ newer messages pgdn ───",
    ),
    (
        "Longer words there",
        80,
        "── ▚▄▞ developer is on it · its answer is on #83 ────── ↓ newer messages end ───",
    ),
    (
        "None in 5 pages",
        80,
        "   none of yours in the last 1200 · ^p looks on                 ● Forge is on",
    ),
    (
        "None in 5 pages before one of yours",
        80,
        "   none of yours in 1100 older ones · ^p looks on               ● Forge is on",
    ),
    (
        "None in 5 pages before one of yours",
        60,
        "   none of yours in 1100 older ones · ^p looks on    ● on",
    ),
    (
        "Looking for it",
        80,
        "   looking for your previous message…                           ● Forge is on",
    ),
    (
        "None at all",
        80,
        "   no earlier message of yours here                             ● Forge is on",
    ),
];
