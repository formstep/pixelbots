//! The prompt under a page as it's drawn: its rows, what it says before,
//! while and after you write, and the page over it.

use super::*;
use crate::tui::app::{Msg, Screen};
use crate::tui::composer::Posted;
use crate::tui::keys::board::tests::on_board;
use crate::tui::keys::tests::{confirm, hint_line, planned, press, type_text};
use crate::tui::page_prompt::tests::{self as pages, PAGES, started, written};
use crate::tui::view::tests::{buffer, composer_area, screen};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Position;

const SMALL: (u16, u16) = (80, 24);
const BIG: (u16, u16) = (164, 44);

fn sized(mut app: App, (width, height): (u16, u16)) -> App {
    app.update(Msg::Resized { width, height });
    app
}

fn row(drawn: &Buffer, y: u16) -> String {
    let cells = (0..drawn.area.width).map(|x| drawn[(x, y)].symbol());
    cells.collect::<String>().trim_end().to_string()
}

/// The row over the prompt's text and the text's first row, in `app` drawn
/// `size`.
fn prompt(app: &App, t: &Theme, size: (u16, u16)) -> [String; 2] {
    let area = composer_area(app, size.0, size.1).expect("a prompt");
    let drawn = buffer(app, t, size.0, size.1);
    [area.y - 1, area.y].map(|y| row(&drawn, y))
}

/// The columns a page's text starts after.
const EDGE: &str = "     ";

#[test]
fn it_says_whom_you_would_ask_and_about_what() {
    let ask = "Ask lead · @ another bot";
    for (name, page, _) in PAGES {
        let says = match name {
            "the board" | "an open card" => "Ask lead about #64 · @ another bot",
            "runs" => "Ask lead about run #1 · @ another bot",
            _ => ask,
        };
        let app = sized(page(), SMALL);
        let rows = prompt(&app, &Theme::color(), SMALL);
        assert_eq!(rows, [String::new(), format!("{EDGE}{says}")], "{name}");
        let rows = prompt(&app, &Theme::plain(), SMALL);
        assert_eq!(rows, ["─".repeat(80), format!("   ▌ {says}")], "{name}");
    }
    let mut app = sized(on_board(), SMALL);
    app.bots.retain(|bot| bot.id != "lead");
    let [_, says] = prompt(&app, &Theme::color(), SMALL);
    assert_eq!(says, format!("{EDGE}@ a bot to ask it"));
}

/// At 80×24 the board's strip needs 18 rows, and the prompt has two of the
/// body's 20 whether you write a line there or not.
#[test]
fn it_takes_two_rows_at_80_by_24_and_the_board_keeps_its_strip() {
    for app in [on_board(), written(on_board(), "split it")] {
        let app = sized(app, SMALL);
        let whole = crate::tui::view::body(&app);
        assert_eq!(whole.height - page(&app, whole).height, 2);
        let text = screen(&app, 80, 24);
        let strip = "\n   #64 Rotate JWT signing keys\n";
        assert!(text.contains(strip), "{text}");
    }
    let mut tall = written(on_board(), "split it");
    type_text(
        &mut tall,
        &" and say which tests wait for the timer".repeat(4),
    );
    let tall = sized(tall, SMALL);
    let area = composer_area(&tall, 80, 24).expect("a prompt");
    assert_eq!(area.height, 3, "as tall as what you write");
}

#[test]
fn its_field_is_lit_and_says_what_it_is_about_while_you_write() {
    let t = Theme::color();
    for (name, page, about) in PAGES {
        let app = sized(page(), SMALL);
        let area = composer_area(&app, 80, 24).expect("a prompt");
        let lit = |app: &App| buffer(app, &t, 80, 24)[area.as_position()].bg;
        assert_ne!(
            Some(lit(&app)),
            t.panel.bg,
            "{name}: the keys are the page's"
        );

        let app = written(app, "look at it");
        assert_eq!(Some(lit(&app)), t.panel.bg, "{name}: they're its own");
        let says = [format!("{EDGE}{about}"), format!("{EDGE}look at it")];
        assert_eq!(prompt(&app, &t, SMALL), says, "{name}");
        let drawn = buffer(&app, &t, 80, 24);
        let over = Position::new(5, area.y - 1);
        assert_eq!(Some(drawn[over].fg), t.muted.fg, "{name}");

        let [over, text] = prompt(&app, &Theme::plain(), SMALL);
        assert!(over.starts_with(&format!("──── {about} ───")), "{over}");
        assert_eq!(text, "   ▌ look at it", "{name}");
    }
    // Where the field has blank rows, it's said on the first of them.
    let app = sized(written(on_board(), "look at it"), BIG);
    let area = composer_area(&app, BIG.0, BIG.1).expect("a prompt");
    assert_eq!(area.height, 3);
    let drawn = buffer(&app, &t, BIG.0, BIG.1);
    let rows = [0, 1, 2].map(|down| row(&drawn, area.y + down));
    let [about, text] = ["from board · #64", "look at it"].map(|says| format!("{EDGE}{says}"));
    assert_eq!(rows, [about, text, String::new()]);
}

#[test]
fn a_draft_is_one_row_until_you_write_on() {
    let mut app = written(on_board(), "split it");
    type_text(
        &mut app,
        &" and say which tests wait for the timer".repeat(4),
    );
    press(&mut app, KeyCode::Esc);
    let app = sized(app, SMALL);
    let area = composer_area(&app, 80, 24).expect("a prompt");
    assert_eq!(area.height, 1);
    let [_, text] = prompt(&app, &Theme::color(), SMALL);
    assert!(
        text.starts_with(&format!("{EDGE}split it and say")),
        "{text}"
    );
    assert!(text.ends_with(" …"), "it says there's more: {text}");
}

#[test]
fn the_runs_a_message_starts_are_named_where_you_confirm_it() {
    let shown = |app: &App, size| prompt(app, &Theme::color(), size)[0].clone();
    let app = sized(pages::confirming(), SMALL);
    let starts = "starts developer · ⏎ start · esc edit";
    let about = "from board · #64";
    let gap = " ".repeat(80 - 3 - EDGE.len() - starts.chars().count() - about.chars().count());
    assert_eq!(shown(&app, SMALL), format!("{EDGE}{starts}{gap}{about}"));

    // The page named the card, so the line says that its bot starts on it.
    let mut own = written(on_board(), "@developer split it");
    let message = own.outgoing().expect("developer's");
    let mut run = planned("developer");
    run.card = Some(64);
    own.composer.confirm(message, vec![run]);
    let own = sized(own, SMALL);
    let line = "starts developer on #64 as its run";
    let says = shown(&own, SMALL);
    assert!(
        says.starts_with(&format!("{EDGE}{line} · ⏎ start")),
        "{says}"
    );
    assert_eq!(
        shown(&own, (44, 24)),
        format!("{EDGE}{line}"),
        "the keys go first"
    );
    assert_eq!(shown(&own, (36, 24)), format!("{EDGE}starts developer"));
}

/// What `answer` to a message sent from the board makes the row over the
/// prompt say, in `size`.
fn said_of(answer: Result<Posted, String>, size: (u16, u16)) -> String {
    let mut app = written(on_board(), "split it");
    let message = app.outgoing().expect("the lead's");
    press(&mut app, KeyCode::Enter);
    app.update(Msg::Posted { message, answer });
    let app = sized(app, size);
    let [over, _] = prompt(&app, &Theme::color(), size);
    over.trim_start().to_string()
}

#[test]
fn after_a_message_it_says_who_is_on_it_and_where_the_answer_comes() {
    let one = Ok(started(&["lead"]));
    let says = "✹ lead is on it · its answer is in lead's chat";
    assert_eq!(said_of(one, SMALL), says);

    let mut several = written(on_board(), "@lead @developer split it");
    confirm(&mut several, &["lead", "developer"]);
    let message = several.outgoing().expect("everyone's");
    press(&mut several, KeyCode::Enter);
    let mut posted = started(&["lead", "developer"]);
    posted.unknown = vec!["ghost".into()];
    several.update(Msg::Posted {
        message,
        answer: Ok(posted),
    });
    let [over, _] = prompt(&sized(several, BIG), &Theme::color(), BIG);
    assert_eq!(
        over.trim_start(),
        "✹ lead, ✢ developer are on it · their answers are in #all · no bot called @ghost"
    );

    let nobody = said_of(Ok(started(&[])), SMALL);
    assert_eq!(nobody, "It's in lead's chat, and starts no bot");
}

#[test]
fn a_message_that_is_refused_says_why_as_a_failure() {
    let says = said_of(Err("can't reach forged".into()), SMALL);
    assert_eq!(says, "× can't reach forged");
    let t = Theme::color();
    let app = sized(pages::refused(), SMALL);
    let area = composer_area(&app, 80, 24).expect("a prompt");
    let drawn = buffer(&app, &t, 80, 24);
    assert_eq!(drawn[(5, area.y - 1)].symbol(), "×");
    assert_eq!(Some(drawn[(5, area.y - 1)].fg), t.bad.fg);
    let long = said_of(Err("the disk is full ".repeat(12)), SMALL);
    assert!(long.ends_with('…') && long.chars().count() <= 72, "{long}");
}

/// Under the list of what you could write, neither the ends of a rule nor
/// the mark of the picked card stand beside it.
#[test]
fn a_list_over_a_page_stands_alone_on_its_rows() {
    let app = sized(written(on_board(), "@"), SMALL);
    let list = app.completion().expect("the bots").items.len();
    let area = composer_area(&app, 80, 24).expect("a prompt");
    for t in [Theme::color(), Theme::plain()] {
        let drawn = buffer(&app, &t, 80, 24);
        let top = area.y - 1 - u16::try_from(list).expect("a few");
        for y in top..area.y - 1 {
            for x in (0..3).chain(77..80) {
                assert_eq!(drawn[(x, y)].symbol(), " ", "{x}, {y}: {}", row(&drawn, y));
            }
        }
    }
}

#[test]
fn every_pages_footer_says_how_to_write_at_80_columns() {
    for (name, page, _) in PAGES {
        for focus in [Focus::Within, Focus::Navigating] {
            let mut app = sized(page(), SMALL);
            app.focus = focus;
            let text = screen(&app, 80, 24);
            let footer = text.lines().last().expect("a footer");
            assert!(footer.contains("   tab write"), "{name}: {footer}");
        }
        let app = sized(written(page(), "look"), SMALL);
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().expect("a footer");
        assert!(
            footer.starts_with("   ⏎ send   esc back to the page"),
            "{name}: {footer} of {}",
            hint_line(&app)
        );
    }
}

#[test]
fn every_page_holds_from_60_by_20_and_survives_a_few_cells() {
    for (name, page, about) in PAGES {
        for writing in [false, true] {
            let app = if writing {
                written(page(), "look at it")
            } else {
                page()
            };
            let app = sized(app, (60, 20));
            let [over, text] = prompt(&app, &Theme::color(), (60, 20));
            assert_eq!(over.contains(about), writing, "{name}: {over}");
            assert_eq!(text.contains("look at it"), writing, "{name}: {text}");
            for (width, height) in [(1, 1), (3, 2), (8, 4), (12, 5), (20, 7), (200, 6), (6, 60)] {
                let app = sized(page(), (width, height));
                for t in [Theme::color(), Theme::plain()] {
                    buffer(&app, &t, width, height);
                    buffer(&written(page(), "look at it"), &t, width, height);
                }
            }
        }
    }
}

#[test]
fn the_chat_has_no_prompt_but_its_own() {
    let mut app = on_board();
    app.show(Screen::Chat, Focus::Typing);
    let whole = crate::tui::view::body(&app);
    assert_eq!(page(&app, whole), whole);
}
