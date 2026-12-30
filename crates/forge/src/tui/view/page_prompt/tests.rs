//! The prompt under a screen as it's drawn: its rows, what it says before,
//! while and after you write, and the page over it.

use super::*;
use crate::tui::app::Msg;
use crate::tui::composer::Posted;
use crate::tui::keys::project::tests::on_board;
use crate::tui::keys::tests::{confirm, hint_line, planned, press, starts, type_text};
use crate::tui::mouse::tests::click;
use crate::tui::page_prompt::tests::{self as pages, PAGES, send, started, written};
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

/// The prompt's rule and its text's first row, in `app` drawn `size`, right
/// of the sidebar if that's there.
fn prompt(app: &App, t: &Theme, size: (u16, u16)) -> [String; 2] {
    let area = composer_area(app, size.0, size.1).expect("a prompt");
    let drawn = buffer(app, t, size.0, size.1);
    let from = usize::from(area.x - 3);
    let beside = |y| row(&drawn, y).chars().skip(from).collect::<String>();
    let mut rows = area.rows().map(|at| beside(at.y));
    let text = rows.find(|row| !row.is_empty()).expect("its text");
    [beside(area.y - 1), text]
}

/// What's said on a rule, from the left. A divider over it may end in it.
fn words(rule: &str) -> Vec<String> {
    let words = rule
        .split(['─', '┴'])
        .map(str::trim)
        .filter(|said| !said.is_empty());
    words.map(ToString::to_string).collect()
}

/// The number at the end of what a message says it's about, if it has one.
fn number(about: &str) -> Option<String> {
    let at = about.find('#')?;
    let run = about[..at].ends_with("run ");
    Some(about[at - if run { 4 } else { 0 }..].to_string())
}

/// What a row of the prompt starts with: a chevron inside the margin.
const EDGE: &str = " ❯ ";

#[test]
fn it_says_whom_you_would_ask_and_about_what() {
    let ask = "Write to lead · @ another bot";
    for (name, page, _) in PAGES {
        let says = match name {
            "a project" => "Write to shop about #64 · @ a bot",
            "a project's files" => "Write to shop about this file · @ a bot",
            "runs" => "Write to lead about run #1 · @ another bot",
            _ => ask,
        };
        let app = sized(page(), SMALL);
        for t in [Theme::color(), Theme::plain()] {
            let rows = prompt(&app, &t, SMALL);
            assert_eq!(rows[0], "─".repeat(80), "{name}");
            assert_eq!(rows[1], format!("{EDGE}{says}"), "{name}");
        }
    }
    let mut app = sized(pages::on_knowledge(), SMALL);
    app.bots.retain(|bot| bot.id != "lead");
    let [_, says] = prompt(&app, &Theme::color(), SMALL);
    assert_eq!(says, format!("{EDGE}@ a bot to ask it"));
}

/// The rule, your text and the footer's rule, and a blank row over your
/// text and under it only where the page keeps its own beside them.
#[test]
fn it_is_flush_on_the_footers_rule_under_every_screen_and_leaves_the_rest_to_it() {
    for (name, screen) in pages::screens() {
        for (size, takes) in [
            ((60, 20), 2),
            ((80, 24), 2),
            ((108, 37), 2),
            ((108, 38), 4),
            ((108, 40), 4),
            (BIG, 4),
        ] {
            let mut app = sized(screen(), size);
            for focus in [Focus::Navigating, Focus::Typing] {
                app.put_keys(focus);
                // The places have the whole screen where they're no sidebar.
                if app.focus() == Focus::Places {
                    assert_eq!(composer_area(&app, size.0, size.1), None, "{name}");
                    continue;
                }
                let Some(area) = composer_area(&app, size.0, size.1) else {
                    panic!("no prompt: {name}, {size:?}, {focus:?}");
                };
                assert_eq!(area.bottom(), size.1 - 2, "{name}, {size:?}");
                assert_eq!(area.height + 1, takes, "{name}, {size:?}, {focus:?}");
                // The sidebar and its edge have 30 columns from 110.
                let left = if size.0 < 110 { 0 } else { 30 };
                let columns = (left + 3, size.0 - left - 6);
                assert_eq!((area.x, area.width), columns, "{name}, {size:?}");
                let left = page(&app, crate::tui::view::body(&app));
                // Beside the sidebar a page without views has no header.
                let viewless = app.views_of(&app.place_lit()).is_empty();
                let header = if size.0 >= 110 && viewless { 0 } else { 2 };
                let top = u16::from(size.1 >= crate::tui::view::TALL);
                // Or a row that names the place, where the header can't.
                let named = size.0 < 110
                    && app.screen != Screen::Work
                    && crate::tui::view::header::left_out(&app, size.0).is_some();
                let height = size.1 - 2 - top - header - u16::from(named) - takes;
                assert_eq!(left.height, height, "{name}, {size:?}");
                assert!(takes == 2 || left.height + top >= crate::tui::view::ROOMY);
            }
        }
    }
}

/// It has two of the body's 20 whether you write a line there or not.
#[test]
fn it_takes_two_rows_at_80_by_24_until_what_you_write_needs_more() {
    for app in [on_board(), written(on_board(), "split it")] {
        let app = sized(app, SMALL);
        let whole = crate::tui::view::body(&app);
        assert_eq!(whole.height - page(&app, whole).height, 2);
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
fn while_you_write_its_rule_names_what_it_is_about_and_not_where_you_are() {
    let t = Theme::color();
    for (name, page, about) in PAGES {
        for size in [(60, 20), SMALL, BIG] {
            let app = sized(written(page(), "look at it"), size);
            let message = app.outgoing().expect("a message");
            let posted = message.whole();
            assert_eq!(posted, format!("look at it\n{about}"), "{name}: posted");
            for t in [Theme::color(), Theme::plain()] {
                let [rule, text] = prompt(&app, &t, size);
                let said = words(&rule);
                assert_eq!(said, Vec::from_iter(number(about)), "{name}: {rule}");
                assert_eq!(text, format!("{EDGE}look at it"), "{name}");
            }
            let whole = screen(&app, size.0, size.1);
            assert!(!whole.contains(about), "{name}: {whole}");
        }
    }
    let app = sized(written(on_board(), "look at it"), SMALL);
    let [rule, _] = prompt(&app, &t, SMALL);
    assert!(rule.ends_with("─ #64 ──"), "{rule}");
    let area = composer_area(&app, 80, 24).expect("a prompt");
    let drawn = buffer(&app, &t, 80, 24);
    assert_eq!(Some(drawn[(74, area.y - 1)].fg), t.strong.fg, "{rule}");
}

/// What you write takes the page's rows, and none of its blank ones: the
/// page would jump under your eyes.
#[test]
fn a_page_stays_where_it_is_as_you_write_on() {
    let size = (108, 40);
    for (name, page) in pages::screens() {
        let mut app = sized(page(), size);
        app.put_keys(Focus::Typing);
        let head = |app: &App| {
            let text = screen(app, size.0, size.1);
            text.lines().skip(2).take(5).collect::<Vec<_>>().join("\n")
        };
        let before = head(&app);
        app.paste("one\ntwo\nthree\nfour\nfive\nsix\nseven");
        let area = composer_area(&app, size.0, size.1).expect("a prompt");
        assert_eq!(area.height, 9, "{name}");
        assert_eq!(head(&app), before, "{name}");
    }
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
    assert!(text.ends_with('…'), "it says there's more: {text}");
}

#[test]
fn the_runs_a_message_starts_are_named_where_you_confirm_it() {
    let shown = |app: &App, size| words(&prompt(app, &Theme::color(), size)[0]);
    let app = sized(pages::confirming(), SMALL);
    let line = "starts developer · ⏎ start · esc edit";
    assert_eq!(shown(&app, SMALL), [line, "#64"]);

    // The page named the card, so the line says that it goes there.
    let mut own = written(on_board(), "@developer split it");
    let message = own.outgoing().expect("developer's");
    let mut plan = starts(vec![planned("developer")]);
    plan.card = Some(64);
    own.composer.confirm(message, plan);
    let own = sized(own, SMALL);
    let line = "goes to #64, and starts developer";
    let whole = format!("{line} · ⏎ start · esc edit");
    assert_eq!(shown(&own, SMALL), [&whole, "#64"]);
    // The keys go first, then what it does there, and never the number.
    assert_eq!(shown(&own, (60, 20)), [line, "#64"]);
    assert_eq!(shown(&own, (36, 24)), ["goes to #64", "#64"]);
}

/// A run about a card works on that card's project: said where that isn't
/// the default one, since what it changes is in another folder.
#[test]
fn a_run_on_another_project_than_the_main_one_names_it_where_you_confirm_it() {
    let mut app = written(on_board(), "@lead move it to ready");
    let message = app.outgoing().expect("lead's");
    let mut run = planned("lead");
    run.project = Some("shop".into());
    app.composer.confirm(message, starts(vec![run]));
    let app = sized(app, SMALL);
    let shown = words(&prompt(&app, &Theme::color(), SMALL)[0]);
    assert_eq!(shown, ["starts lead in shop · ⏎ start · esc edit", "#64"]);
}

/// The number is what you'd miss: a message about a card you can't see
/// named goes there all the same.
#[test]
fn a_long_line_on_the_rule_leaves_the_number_whole_at_60_columns() {
    let bots = ["developer", "lead", "qa", "reviewer", "designer"];
    let named = bots.map(|bot| format!("@{bot} ")).concat();
    let mut app = written(on_board(), &format!("{named}look"));
    confirm(&mut app, &bots);
    let app = sized(app, (60, 20));
    for t in [Theme::color(), Theme::plain()] {
        let [rule, _] = prompt(&app, &t, (60, 20));
        let said = words(&rule);
        assert_eq!(said.len(), 2, "{rule}");
        assert!(said[0].starts_with("starts developer, lead"), "{rule}");
        assert!(rule.ends_with("─ #64 ──"), "{rule}");
    }
}

/// In the chat the rule's right end says there's more below: what you
/// confirm stands beside it, and a click on either goes where it says.
#[test]
fn what_you_confirm_and_the_newer_messages_stand_side_by_side_on_the_rule() {
    use crate::tui::app::tests::{message, posted};
    use crate::tui::spots::Target;
    let mut app = crate::tui::keys::tests::with_bots();
    for seq in 1..=60 {
        let text = format!("message {seq}");
        app.update(posted(seq, &message(seq, "all", "developer", "bot", &text)));
    }
    for _ in 0..3 {
        press(&mut app, KeyCode::PageUp);
    }
    type_text(&mut app, "@developer @qa look");
    confirm(&mut app, &["developer", "qa"]);
    for size in [(60, 20), SMALL, (108, 40)] {
        app.update(Msg::Resized {
            width: size.0,
            height: size.1,
        });
        let [rule, _] = prompt(&app, &Theme::color(), size);
        let said = words(&rule);
        assert_eq!(said.len(), 2, "{rule}");
        assert!(said[0].starts_with("starts developer, qa"), "{rule}");
        assert!(said[1].starts_with("↓ newer messages"), "{rule}");
        let y = composer_area(&app, size.0, size.1).expect("a prompt").y - 1;
        let newest = |x| app.spots.at(Position::new(x, y)) == Some(Target::Newest);
        let clicks: Vec<u16> = (0..size.0).filter(|x| newest(*x)).collect();
        let from = rule.chars().position(|c| c == '↓').expect("the arrow");
        assert_eq!(usize::from(clicks[0]), from - 1, "{rule}");
    }
}

/// Hidden, the chat goes on to the footer's rule, and the newer messages
/// are said there.
#[test]
fn hidden_the_newer_messages_are_on_the_footers_rule_and_a_click_goes_to_them() {
    let mut app = crate::tui::messages::tests::opened(60, SMALL);
    app.put_keys(Focus::Navigating);
    press(&mut app, KeyCode::BackTab);
    for size in [(60, 20), SMALL, (108, 40)] {
        app.update(Msg::Resized {
            width: size.0,
            height: size.1,
        });
        app.scroll_chat(-20);
        for t in [Theme::color(), Theme::plain()] {
            let drawn = buffer(&app, &t, size.0, size.1);
            let y = size.1 - 2;
            let rule = row(&drawn, y);
            let from = rule.chars().position(|c| c == '↓').expect("the arrow");
            assert!(rule.starts_with('─') && rule.ends_with('─'), "{rule}");
            assert!(crate::tui::view::chat_scrolls(&app));
            click(&mut app, Position::new(u16::try_from(from).unwrap(), y));
            assert!(!row(&buffer(&app, &t, size.0, size.1), y).contains('↓'));
            assert!(!app.prompt_shown() && app.focus() == Focus::Navigating);
            app.scroll_chat(-20);
        }
    }
}

/// What `answer` to a message sent from the board makes the prompt's rule
/// say, in `size`.
fn said_of(answer: Result<Posted, String>, size: (u16, u16)) -> String {
    let mut app = written(on_board(), "split it");
    let message = app.outgoing().expect("the lead's");
    send(&mut app);
    app.update(Msg::Posted { message, answer });
    let app = sized(app, size);
    let [rule, _] = prompt(&app, &Theme::color(), size);
    let [said] = &*words(&rule) else {
        panic!("one thing: {rule}");
    };
    said.clone()
}

#[test]
fn after_a_message_it_says_who_is_on_it_and_where_the_answer_comes() {
    let one = Ok(started(&["lead"]));
    let says = "▟█▙ lead is on it · its answer is in shop's chat";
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
    let [rule, _] = prompt(&sized(several, BIG), &Theme::color(), BIG);
    assert_eq!(
        words(&rule),
        [
            "▟█▙ lead, ▚▄▞ developer are on it · their answers are in shop's chat · no bot called @ghost"
        ]
    );

    let nobody = said_of(Ok(started(&[])), SMALL);
    assert_eq!(nobody, "It's in shop's chat, and starts no bot");
}

/// A bot that only had its roll called may say nothing, so no answer is
/// promised.
#[test]
fn after_an_all_it_says_how_many_were_asked_and_where_any_answers_come() {
    let ids = |bots: &[&str]| bots.iter().map(ToString::to_string).collect::<Vec<_>>();
    let said = |bots: &[&str], asked: &[&str]| {
        let mut app = written(pages::on_knowledge(), "@all @developer look");
        confirm(&mut app, &["developer", "lead"]);
        let message = app.outgoing().expect("everyone's");
        press(&mut app, KeyCode::Enter);
        let (bots, asked) = (ids(bots), ids(asked));
        let posted = Posted {
            bots,
            asked,
            ..Posted::default()
        };
        app.update(Msg::Posted {
            message,
            answer: Ok(posted),
        });
        let [rule, _] = prompt(&sized(app, BIG), &Theme::color(), BIG);
        words(&rule).join(" | ")
    };
    let more = ["lead", "qa", "reviewer"];
    let there = "any answers are in the factory's chat";
    assert_eq!(said(&[], &more), format!("asked all 3 · {there}"));
    let one = "asked qa · any answer is in the factory's chat";
    assert_eq!(said(&[], &["qa"]), one);
    assert_eq!(
        said(&["developer"], &more),
        format!("▚▄▞ developer is on it · asked 3 more · {there}")
    );
    assert_eq!(
        said(&["lead", "developer"], &["qa"]),
        format!("▟█▙ lead, ▚▄▞ developer are on it · asked 1 more · {there}")
    );
}

#[test]
fn a_message_that_is_refused_says_why_as_a_failure() {
    let says = said_of(Err("can't reach forged".into()), SMALL);
    assert_eq!(says, "× can't reach forged");
    let t = Theme::color();
    let app = sized(pages::refused(), SMALL);
    let area = composer_area(&app, 80, 24).expect("a prompt");
    let drawn = buffer(&app, &t, 80, 24);
    assert_eq!(drawn[(area.x, area.y - 1)].symbol(), "×");
    assert_eq!(Some(drawn[(area.x, area.y - 1)].fg), t.bad.fg);
    let long = said_of(Err("the disk is full ".repeat(12)), SMALL);
    assert!(long.ends_with('…') && long.chars().count() <= 74, "{long}");
}

/// Over another draft its reason alone would read as that one's: where the
/// message is comes first, and a narrow window cuts the reason.
#[test]
fn a_message_that_is_refused_over_another_draft_says_where_it_is() {
    use crate::tui::drafts::tests::{sent_from_here, write};
    let said = |why: &str, size| {
        let mut app = crate::tui::project::tests::forty();
        app.show(Screen::Knowledge, Focus::Within);
        let message = sent_from_here(&mut app, "split it");
        write(&mut app, "and");
        let answer = Err(why.into());
        app.update(Msg::Posted { message, answer });
        let [rule, text] = prompt(&sized(app, size), &Theme::color(), size);
        assert_eq!(text, format!("{EDGE}and"));
        words(&rule)
    };
    let whole = "× not sent, it's in the factory's chat: can't reach forged";
    let gone = "can't reach forged: No such file or directory (os error 2)";
    assert_eq!(said("can't reach forged", SMALL), [whole]);
    for size in [(60, 20), SMALL] {
        let [cut] = &*said(gone, size) else {
            panic!("one thing");
        };
        let place = "× not sent, it's in the factory's chat: can't";
        assert!(cut.starts_with(place) && cut.ends_with('…'), "{cut}");
    }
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
    for (name, page) in pages::pages() {
        for focus in [Focus::Within, Focus::Navigating] {
            let mut app = sized(page(), SMALL);
            app.put_keys(focus);
            let text = screen(&app, 80, 24);
            let footer = text.lines().last().expect("a footer");
            let write = if app.card_page().is_some() {
                "   tab write"
            } else {
                "   tab ask"
            };
            // Out of the page the footer has room only for how to move, and
            // a lit routine's own keys come first.
            let routine = name == "routines" && focus == Focus::Within;
            let full = routine || app.out_of_the_page();
            let says = footer.contains(write) || full;
            assert!(says, "{name}: {footer}");
        }
        let app = sized(written(page(), "look"), SMALL);
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().expect("a footer");
        assert!(
            footer.starts_with("   ⏎ send") && footer.contains("   esc back"),
            "{name}: {footer} of {}",
            hint_line(&app)
        );
    }
}

#[test]
fn every_page_survives_a_few_cells() {
    for (_, page) in pages::pages() {
        for (width, height) in [(1, 1), (3, 2), (8, 4), (12, 5), (20, 7), (200, 6), (6, 60)] {
            let app = sized(page(), (width, height));
            for t in [Theme::color(), Theme::plain()] {
                buffer(&app, &t, width, height);
                buffer(&written(page(), "look at it"), &t, width, height);
            }
        }
    }
}

#[test]
fn every_page_holds_from_60_by_20() {
    for (name, page, about) in PAGES {
        for writing in [false, true] {
            let app = if writing {
                written(page(), "look at it")
            } else {
                page()
            };
            let app = sized(app, (60, 20));
            let [rule, text] = prompt(&app, &Theme::color(), (60, 20));
            let named = number(about).filter(|_| writing);
            assert_eq!(words(&rule), Vec::from_iter(named), "{name}");
            assert_eq!(text.contains("look at it"), writing, "{name}: {text}");
        }
    }
}

/// It's the same one on every screen: nothing at the foot moves as you go
/// between them.
#[test]
fn the_chat_has_the_prompt_the_pages_have() {
    let t = Theme::color();
    for size in [(60, 20), SMALL, (108, 40), BIG] {
        let mut app = sized(written(on_board(), "split it"), size);
        let area = composer_area(&app, size.0, size.1);
        let [_, text] = prompt(&app, &t, size);
        let whole = crate::tui::view::body(&app);
        let left = page(&app, whole);
        assert!(left.height < whole.height);
        app.go_to_chat("shop", Focus::Typing);
        assert_eq!(composer_area(&app, size.0, size.1), area, "{size:?}");
        assert_eq!(page(&app, whole), left, "{size:?}");
        let [rule, there] = prompt(&app, &t, size);
        assert_eq!(there, text, "a draft goes with you");
        let columns = if size.0 < 110 { size.0 } else { size.0 - 30 };
        assert_eq!(rule, "─".repeat(columns.into()), "nothing picked");
    }
}

/// The rows it had are the screen's while it's hidden, and nothing is left
/// of it: the page goes on to the footer's rule.
#[test]
fn hidden_it_leaves_the_screen_all_of_the_body() {
    for (name, screen) in pages::screens() {
        for size in [(60, 20), SMALL, (108, 40), BIG] {
            let mut app = sized(screen(), size);
            let whole = crate::tui::view::body(&app);
            assert!(page(&app, whole).height < whole.height, "{name}");
            press(&mut app, KeyCode::BackTab);
            assert_eq!(page(&app, whole), whole, "{name}, {size:?}");
            assert_eq!(composer_area(&app, size.0, size.1), None, "{name}");
            for t in [Theme::color(), Theme::plain()] {
                let drawn = buffer(&app, &t, size.0, size.1);
                let last = row(&drawn, size.1 - 3);
                assert!(!last.contains('▌'), "{name}, {size:?}: {last}");
                assert!(!last.starts_with('─'), "{name}, {size:?}: {last}");
            }
        }
    }
}
