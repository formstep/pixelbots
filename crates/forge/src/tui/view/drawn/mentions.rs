//! A mention of you (card #68): its message once, in the chat where the bot
//! wrote it and in Waiting above its card, beside designer's sketch. To
//! print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge drawn::mentions -- --nocapture --test-threads 1
//! ```

use super::*;
use crate::tui::keys::asks::tests::{mention_ask, written_as};
use crate::tui::keys::tests::hint_line;
use crate::tui::mouse::tests::click_on;
use crate::tui::waiting::Item;
use forge_proto::{ApprovalNotice, Written};

const BIG: (u16, u16) = (108, 50);
const SMALL_SIZE: (u16, u16) = (80, 24);

const SAYS: &str = "\
## Two ways to fix #61
The retry races the timer. I see two fixes:

1. Inject the clock into `retry()`, and let the test advance it. Touches 4 files, and the test \
runs in 2 ms.
2. Retry on a fixed schedule. Smaller, but the test still waits a second each run.

| fix | files | test time |
|---|---:|---:|
| clock | 4 | 2 ms |
| schedule | 1 | 1 s |

@you which one? I'll hold the change until you say.";

/// Its rows at 108×50, in the chat and in Waiting alike.
const WHOLE: &str = "\
│   ✢ developer 01:00
│   │ Two ways to fix #61
│   │ The retry races the timer. I see two fixes:
│   │
│   │ 1. Inject the clock into `retry()`, and let the test advance it. Touches
│   │    4 files, and the test runs in 2 ms.
│   │ 2. Retry on a fixed schedule. Smaller, but the test still waits a second
│   │    each run.
│   │
│   │ fix       files  test time
│   │ ────────  ─────  ─────────
│   │ clock         4       2 ms
│   │ schedule      1        1 s
│   │
│   │ @you which one? I'll hold the change until you say.";

const CARD: &str = "\
│
│     ◆ developer mentioned you in #all
│     Its message of 01:00 is above · o shows it
│       y  seen
│       n  dismiss it";
const ROOMY_CARD: &str = "\
│
│
│     ◆ developer mentioned you in #all
│     Its message of 01:00 is above · o shows it
│
│       y  seen
│       n  dismiss it
│
│";

/// `card` while its message's first row is in view in the chat.
fn in_view(card: &str) -> String {
    card.replace(" · o shows it", "")
}

/// `card` as Waiting has it.
fn waits(card: &str) -> String {
    card.replace("o shows it", "o opens it")
}

/// developer's mention `text`, its message `m10` of #all.
fn mention(text: &str) -> ApprovalInfo {
    let mut asked = written_as(mention_ask(150), Written::Message { id: "m10".into() });
    asked.created_at_ms = 10;
    if let Ask::Mention(m) = &mut asked.ask {
        m.text = text.into();
    }
    asked
}

/// `asked` as forged told of it before it said where its words stand.
fn unsaid(asked: ApprovalInfo) -> ApprovalInfo {
    ApprovalInfo {
        written: None,
        ..asked
    }
}

fn tainted(mut asked: ApprovalInfo) -> ApprovalInfo {
    if let Ask::Mention(m) = &mut asked.ask {
        m.tainted = true;
    }
    asked
}

/// The chat where developer wrote `text`, which mentions you, and then
/// worked on, in a terminal this big.
fn mentioning(text: &str, (width, height): (u16, u16)) -> App {
    let mut app = chat(text, &[("run_command", "cargo test"); 6]);
    app.update(Msg::Resized { width, height });
    let what = "developer mentioned you";
    let notice = format!("{what}; it's in Waiting (approval 150).");
    let mut notice = message(41, "all", "forge", "forge", &notice);
    notice.approval = Some(ApprovalNotice::Asks {
        id: 150,
        what: what.into(),
    });
    app.update(posted(41, &notice));
    app
}

/// The chat with the card of `asked`, whose message says `text`.
fn in_chat(text: &str, asked: ApprovalInfo, size: (u16, u16)) -> App {
    let mut app = mentioning(text, size);
    show(&mut app, vec![asked]);
    app
}

/// Waiting with `asked` selected, below a command ask.
fn in_waiting(asked: ApprovalInfo, size: (u16, u16)) -> App {
    let mut app = mentioning(SAYS, size);
    let id = asked.id;
    app.update(Msg::Asks(vec![command_ask(), asked]));
    app.open_waiting();
    app.pick_item(Item::Ask(id));
    settle(&mut app);
    app
}

/// `app` in color and without, printed; what's right of the sidebar, the
/// same characters in both.
fn drawn(name: &str, app: &App, size: (u16, u16)) -> Vec<String> {
    let (width, height) = size;
    let drawn = [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")].map(|(t, colors)| {
        let whole = rows(&buffer(app, &t, width, height)).join("\n");
        println!("\n== {name}, {width}×{height}, {colors}\n{whole}");
        pane(app, &t, size)
    });
    // Without color the sidebar's edge joins the rules it meets.
    let joined = |row: &String| row.replace(['┬', '┴'], "─");
    let [color, plain] = drawn.map(|rows| rows.iter().map(joined).collect::<Vec<_>>());
    assert_eq!(color, plain, "{name}: the same characters");
    color
}

/// The one row of `app` that holds `words`, in the given colors.
fn styled(app: &App, t: &Theme, size: (u16, u16), words: &str) -> Vec<ratatui::buffer::Cell> {
    let drawn = buffer(app, t, size.0, size.1);
    let cells: Vec<_> = drawn.content().to_vec();
    let wanted: Vec<String> = words.chars().map(String::from).collect();
    let found = cells
        .windows(wanted.len())
        .rfind(|row| row.iter().map(ratatui::buffer::Cell::symbol).eq(&wanted));
    let found = found.unwrap_or_else(|| panic!("no {words:?}:\n{}", rows(&drawn).join("\n")));
    found.to_vec()
}

fn footer(app: &App, size: (u16, u16)) -> String {
    let drawn = rows(&buffer(app, &Theme::color(), size.0, size.1));
    drawn.last().expect("a footer").clone()
}

/// A message of 40 lines, `line 1` to `line 40`, that mentions you.
fn forty_lines() -> String {
    let lines: Vec<String> = (1..=40).map(|n| format!("line {n}")).collect();
    format!("@you read this:\n{}", lines.join("\n"))
}

#[test]
fn in_a_small_chat_then_its_message() {
    let mut app = in_chat(SAYS, mention(SAYS), SMALL_SIZE);
    let newest = drawn("a mention, at the newest", &app, SMALL_SIZE);
    assert_holds(&newest, CARD, "the card");
    let end = "\
│   │ @you which one? I'll hold the change until
│   │ you say.
│     · 6 commands
│
│     forge 01:00 · run #1 ended
│
│     ◆ developer mentioned you in #all";
    assert_holds(&newest, end, "the message's end above its card");
    let whole = rows(&buffer(&app, &Theme::color(), 80, 24));
    assert_eq!(whole[21], "   Answer developer's mention above");
    let keys = "   ↑/↓ pick   pgup/pgdn scroll   y seen   n dismiss it   esc later  ";
    assert!(footer(&app, SMALL_SIZE).starts_with(keys));
    assert!(footer(&app, SMALL_SIZE).trim_end().ends_with("  ● on"));

    press(&mut app, KeyCode::Char('o'));
    let shown = drawn("a mention, after o", &app, SMALL_SIZE);
    let start = "\
│   # all   every bot is in it
│
│   ✢ developer 01:00
│   │ Two ways to fix #61
│   │ The retry races the timer. I see two fixes:
│   │
│   │ 1. Inject the clock into `retry()`, and let
│   │    the test advance it. Touches 4 files, and
│   │    the test runs in 2 ms.
│   │ 2. Retry on a fixed schedule. Smaller, but
│   │    the test still waits a second each run.
│   │
│   │ fix       files  test time";
    let card = in_view(CARD);
    assert_holds(&shown, &format!("{start}\n{card}"), "its message on top");
    assert!(footer(&app, SMALL_SIZE).starts_with(keys));

    // Its head scrolls out of view again, and `o` is back.
    press(&mut app, KeyCode::PageDown);
    let past = pane(&app, &Theme::color(), SMALL_SIZE);
    assert_holds(&past, CARD, "the card");

    press(&mut app, KeyCode::Down);
    drawn("a mention, an answer picked", &app, SMALL_SIZE);
    let keys = "   ↑/↓ pick   ⏎ give it   y seen   n dismiss it   esc later  ";
    assert!(footer(&app, SMALL_SIZE).starts_with(keys));
}

#[test]
fn in_the_smallest_terminal() {
    let size = (60, 20);
    // There's no sidebar: the pane's edge is the terminal's.
    let shown = |name: &str, app: &App| {
        let rows = rows(&buffer(app, &Theme::plain(), size.0, size.1));
        println!("\n== {name}, 60×20, NO_COLOR\n{}", rows.join("\n"));
        rows
    };
    let bare = |card: &str| card.replace('│', "");
    let app = in_chat(SAYS, mention(SAYS), size);
    let chat = shown("a mention", &app);
    assert_holds(&chat, &bare(CARD), "the card");
    let keys = "   ↑/↓ pick   y seen   n dismiss it   esc later  ";
    assert!(footer(&app, size).starts_with(keys));
    let app = in_waiting(mention(SAYS), size);
    let waiting = shown("a mention in Waiting", &app);
    assert_holds(&waiting, &bare(&waits(CARD)), "the card in Waiting");
}

#[test]
fn in_a_big_chat() {
    let mut app = in_chat(SAYS, mention(SAYS), BIG);
    let whole = drawn("a mention", &app, BIG);
    assert_holds(&whole, WHOLE, "the message");
    assert_holds(&whole, &in_view(ROOMY_CARD), "the card");
    assert!(footer(&app, BIG).contains("↑/↓ pick   y seen"), "all shows");
    press(&mut app, KeyCode::Char('o'));
    let after = drawn("a mention, after o", &app, BIG);
    assert_eq!(after, whole, "near the newest the chat stops at its end");
}

#[test]
fn in_a_small_waiting_its_message_is_cut() {
    let app = in_waiting(mention(SAYS), SMALL_SIZE);
    let cut = drawn("a mention in Waiting", &app, SMALL_SIZE);
    let sketch = "\
│       ↑ 1 more
│   ✢ developer 01:00
│   │ Two ways to fix #61
│   │ The retry races the timer. I see two fixes:
│   │
│   │ 1. Inject the clock into `retry()`, and let
│   │    the test advance it. Touches 4 files, and
│   │    the test runs in 2 ms.
│   │ 2. Retry on a fixed schedule. Smaller, but
│   │    the test still waits a second each run.
│   │
│   │ fix       files  test time
│   │ ────────  ─────  ─────────
│     ⋯ 5 more lines: o opens it in #all";
    assert!(cut[2].contains("› mention"), "{}", cut[2]);
    let card = waits(CARD);
    assert_holds(&cut, &format!("{sketch}\n{card}"), "the cut message");
    let keys = "   ↑/↓ item   tab pick   y seen   n dismiss it   esc back to the chat  ";
    assert!(footer(&app, SMALL_SIZE).starts_with(keys));
    assert!(footer(&app, SMALL_SIZE).trim_end().ends_with("  ● on"));
    let accent = Theme::color().accent.fg.expect("a color");
    let says = styled(&app, &Theme::color(), SMALL_SIZE, "⋯ 5 more lines");
    assert!(says.iter().all(|cell| cell.fg == accent));
}

/// The card marks the answer you picked, so `tab pick` leaves its room to
/// the `esc` that goes back. The key still picks.
#[test]
fn in_waiting_a_picked_answer_leaves_out_tab_before_esc() {
    let mut app = in_waiting(mention(SAYS), SMALL_SIZE);
    press(&mut app, KeyCode::Tab);
    let picked = drawn("in Waiting, an answer picked", &app, SMALL_SIZE);
    assert_holds(
        &picked,
        "│     › y  seen\n│       n  dismiss it",
        "the pick",
    );
    let keys = "   ↑/↓ item   ⏎ give it   y seen   n dismiss it   esc back to the chat   ● on";
    assert_eq!(footer(&app, SMALL_SIZE).trim_end(), keys);
    press(&mut app, KeyCode::Tab);
    let next = pane(&app, &Theme::color(), SMALL_SIZE);
    assert_holds(&next, "│       y  seen\n│     › n  dismiss it", "the next");

    let size = (60, 20);
    let mut app = in_waiting(mention(SAYS), size);
    press(&mut app, KeyCode::Tab);
    let shown = rows(&buffer(&app, &Theme::plain(), size.0, size.1));
    println!(
        "\n== in Waiting, an answer picked, 60×20, NO_COLOR\n{}",
        shown.join("\n")
    );
    // The card has its answers by their keys; nothing else says how to
    // leave.
    let keys = "   ↑/↓ item   ⏎ give it   esc back to the chat   ";
    assert!(footer(&app, size).starts_with(keys));

    // Where every key fits, every key is said.
    let mut app = in_waiting(mention(SAYS), (140, 50));
    press(&mut app, KeyCode::Tab);
    let keys = "   ↑/↓ item   tab pick   ⏎ give it   y seen   n dismiss it   o its message   \
                esc back to the chat  ";
    assert!(footer(&app, (140, 50)).starts_with(keys));
}

/// The same for any ask in Waiting, not only a mention.
#[test]
fn in_waiting_any_asks_picked_answer_leaves_out_tab_first() {
    let mut app = in_waiting(mention(SAYS), SMALL_SIZE);
    app.pick_item(Item::Ask(command_ask().id));
    settle(&mut app);
    assert!(footer(&app, SMALL_SIZE).contains("tab pick"));
    press(&mut app, KeyCode::Tab);
    let footer = footer(&app, SMALL_SIZE);
    assert!(footer.starts_with("   ↑/↓ item   ⏎ give it   "), "{footer}");
}

#[test]
fn in_a_big_waiting_its_message_is_whole() {
    let app = in_waiting(mention(SAYS), BIG);
    let whole = drawn("a mention in Waiting", &app, BIG);
    let all = format!("{WHOLE}\n{}", waits(ROOMY_CARD));
    assert_holds(&whole, &all, "the message and its card");
    assert!(!whole.iter().any(|row| row.contains('⋯')));
}

/// The line that says what's cut never stands under a blank row: the rows
/// that frees go below the card.
#[test]
fn a_cut_never_ends_on_a_blank_row() {
    for blanks in 1..=12 {
        let text = format!("@you\n{}\n\n{}", "a\n".repeat(blanks), "b\n".repeat(20));
        let app = in_waiting(mention(&text), SMALL_SIZE);
        let rows = pane(&app, &Theme::color(), SMALL_SIZE);
        let says = rows.iter().position(|row| row.contains('⋯')).expect("cut");
        assert!(rows[says - 1].ends_with(['a', 'b']), "{}", rows.join("\n"));
        assert_holds(&rows[says + 1..], &waits(CARD), "the card right after");
        let left: usize = rows[says]
            .split_whitespace()
            .nth(2)
            .and_then(|n| n.parse().ok())
            .expect("how many");
        let head = rows.iter().position(|row| row.contains("✢ developer"));
        let shown = says - head.expect("its head");
        // Its head, its first line, the lines and the blank row between.
        assert_eq!(shown + left, 2 + blanks + 1 + 20, "{}", rows.join("\n"));
    }
}

#[test]
fn a_long_mention_leaves_the_chat_readable() {
    let text = forty_lines();
    for size in [SMALL_SIZE, (130, 50), (60, 20)] {
        let mut app = in_chat(&text, mention(&text), size);
        let before = rows(&buffer(&app, &Theme::plain(), size.0, size.1));
        let row = |words: &str| before.iter().position(|row| row.contains(words));
        let head = row("developer mentioned you in #all").expect("the head");
        let last = row("n  dismiss it").expect("the answers");
        assert!(last - head < 7, "{size:?}: at most 7 rows");
        assert!(!before[head..].join("\n").contains("line "), "{size:?}");
        assert!(row("line 40").is_some(), "{size:?}: its end is above");

        // The keys are the card's, and the messages still move.
        press(&mut app, KeyCode::PageUp);
        let up = rows(&buffer(&app, &Theme::plain(), size.0, size.1));
        let top = |rows: &[String]| {
            let first = rows.iter().find_map(|row| row.split("│ line ").nth(1));
            let number = first.and_then(|words| words.split_whitespace().next());
            number
                .and_then(|n| n.parse::<usize>().ok())
                .expect("a line")
        };
        assert_eq!(top(&before) - top(&up), 10, "{size:?}");
        assert_eq!(up[head..=last], before[head..=last], "the card stays");
        assert!(app.live_card().is_some(), "it has the keys");
        press(&mut app, KeyCode::PageDown);
        let down = rows(&buffer(&app, &Theme::plain(), size.0, size.1));
        assert_eq!(down, before, "{size:?}");
    }
}

#[test]
fn a_mention_in_a_comment_names_its_card() {
    let mut asked = mention(&format!("On card #61: {SAYS}"));
    asked.written = Some(Written::Card { number: 61 });
    let note = "\
│     ◆ developer mentioned you
│     It's in a comment on card #61 · o opens it
│       y  seen";
    let app = in_chat("Commented.", asked.clone(), SMALL_SIZE);
    assert_holds(&drawn("in a comment", &app, SMALL_SIZE), note, "the card");
    let mut app = in_waiting(asked.clone(), SMALL_SIZE);
    let waiting = drawn("in a comment, in Waiting", &app, SMALL_SIZE);
    assert_holds(&waiting, note, "the card in Waiting");
    let head = "│   ✢ developer 01:00\n│   │ Two ways to fix #61";
    assert_holds(&waiting, head, "its words without `On card #61: `");
    let cut = "│     ⋯ 5 more lines: o opens card #61";
    assert_holds(&waiting, cut, "what's cut");
    assert!(hint_line(&app).contains(" · o its card · "));

    // A card's number is a link in the note, there and in the chat.
    click_on(&mut app, "#61 · o opens it");
    assert_eq!((app.screen, app.board.open), (Screen::Board, Some(61)));
    let mut app = in_chat("Commented.", asked, SMALL_SIZE);
    click_on(&mut app, "#61 · o opens it");
    assert_eq!((app.screen, app.board.open), (Screen::Board, Some(61)));
}

/// What forged told of before it said which message a mention is in.
#[test]
fn a_mention_from_before_offers_no_message() {
    let asked = unsaid(mention(SAYS));
    let note = "\
│     ◆ developer mentioned you in #all
│     Its message of 01:00 is in #all
│       y  seen";
    let app = in_chat(SAYS, asked.clone(), SMALL_SIZE);
    assert_holds(&drawn("an old one", &app, SMALL_SIZE), note, "the card");
    assert!(!hint_line(&app).contains(" · o "));
    let app = in_waiting(asked, SMALL_SIZE);
    let waiting = drawn("an old one, in Waiting", &app, SMALL_SIZE);
    assert_holds(&waiting, note, "the card in Waiting");
    let cut = "│     ⋯ 5 more lines, in #all at 01:00";
    assert_holds(&waiting, cut, "what's cut");
    assert!(!hint_line(&app).contains(" · o "));

    // It may be a comment's: where it stands isn't known, and isn't said.
    let app = in_waiting(unsaid(mention(&format!("On card #61: {SAYS}"))), SMALL_SIZE);
    let waiting = drawn("an old one from a comment", &app, SMALL_SIZE);
    let card = "│     ◆ developer mentioned you\n│       y  seen";
    assert_holds(&waiting, card, "no place and no note");
    let whole = "│   ✢ developer 01:00\n│   │ On card #61: ## Two ways to fix #61";
    assert_holds(&waiting, whole, "all it says");
    let cut = "\
│     ⋯ 5 more lines of this request: `forge
│     approval show 150` shows them";
    assert_holds(&waiting, cut, "what's cut");
}

#[test]
fn a_tainted_runs_mention_says_so_under_its_head() {
    let head = "\
│     ◆ developer mentioned you in #all
│     ! developer had read content from outside
│     Its message of 01:00 is above · o shows it";
    let asked = tainted(mention(SAYS));
    let t = Theme::color();
    for (app, head) in [
        (in_chat(SAYS, asked.clone(), SMALL_SIZE), head.to_string()),
        (in_waiting(asked, SMALL_SIZE), waits(head)),
    ] {
        let rows = drawn("a tainted mention", &app, SMALL_SIZE);
        assert_holds(&rows, &head, "the warning");
        let warns = styled(&app, &t, SMALL_SIZE, "! developer had read");
        assert!(warns.iter().all(|cell| Some(cell.fg) == t.bad.fg));
    }
}

#[test]
fn a_mentions_card_has_its_colors_and_says_them_without() {
    let app = in_chat(SAYS, mention(SAYS), SMALL_SIZE);
    let t = Theme::color();
    let look = |t: &Theme, words: &str, at: usize| {
        let cell = styled(&app, t, SMALL_SIZE, words)[at].clone();
        (Some(cell.fg), cell.modifier.contains(Modifier::BOLD))
    };
    assert_eq!(look(&t, "Its message", 0), (t.muted.fg, false));
    assert_eq!(look(&t, "· o shows it", 2), (t.muted.fg, true));
    assert_eq!(look(&t, "y  seen", 0), (t.muted.fg, false));
    assert_eq!(look(&t, "n  dismiss it", 0), (t.muted.fg, false));
    assert_eq!(look(&t, "n  dismiss it", 3), (t.text.fg, false));
    assert_eq!(look(&t, "@you which", 0), (t.accent.fg, true));
    assert_eq!(look(&t, "@you which", 5), (t.text.fg, false));
    let plain = Theme::plain();
    for (words, at, bold) in [
        ("Its message", 0, false),
        ("· o shows it", 2, true),
        ("@you which", 3, true),
        ("@you which", 5, false),
    ] {
        assert_eq!(look(&plain, words, at).1, bold, "{words}, {at}");
    }
    let panel = &styled(&app, &t, SMALL_SIZE, "Its message")[0];
    assert_eq!(Some(panel.bg), t.panel.bg);
}

/// Your name is marked where it reaches you, and nowhere else.
#[test]
fn your_name_is_marked_where_a_bot_mentions_you() {
    let says = "ask @you, (@onur) or @qa Ж `@you` me@you @younger\n\
                **so @you** [see @you](https://x.y/ @you)\n\
                ```\n@you here\n```\n| who |\n|---|\n| @you |";
    let t = Theme::color();
    let marked = |app: &App| -> Vec<String> {
        let drawn = buffer(app, &t, 108, 50);
        let mine = |cell: &ratatui::buffer::Cell| {
            Some(cell.fg) == t.accent.fg && cell.modifier.contains(Modifier::BOLD)
        };
        let rows = drawn.content().chunks(108).skip(4);
        rows.flat_map(|row| row.chunk_by(|a, b| mine(a) == mine(b)))
            .filter(|cells| mine(&cells[0]))
            .map(|cells| cells.iter().map(ratatui::buffer::Cell::symbol).collect())
            .collect()
    };
    let mut app = said(says);
    assert_eq!(marked(&app), ["@you"; 4], "no handle yet");
    app.update(Msg::Me(Some("onur".into())));
    assert_eq!(marked(&app), ["@you", "@onur", "@you", "@you", "@you"]);
    // A bot with your handle as its id has it.
    app.update(Msg::Me(Some("qa".into())));
    assert_eq!(marked(&app), ["@you"; 4]);

    // In what you wrote it's as you wrote it: only your head is marked.
    let mut app = said("Done.");
    app.update(posted(2, &message(2, "all", "you", "you", "tell @you")));
    assert_eq!(marked(&app), ["you"]);
}

/// Put off, the notice says how to get it back, and the chat its rows.
#[test]
fn put_off_it_waits_in_waiting() {
    let mut app = in_chat(SAYS, mention(SAYS), SMALL_SIZE);
    press(&mut app, KeyCode::Esc);
    let rows = drawn("a mention, put off", &app, SMALL_SIZE).join("\n");
    assert!(!rows.contains("y  seen"), "{rows}");
    let words = crate::tui::view::tests::flat(&rows);
    let notice = "developer mentioned you · waits for you · /asks shows it";
    assert!(words.contains(notice), "{words}");
    assert_eq!(app.waiting(), 1);
}
