//! What the prompt's rule says of a message you sent, from wide to narrow.

use super::*;
use crate::tui::keys::project::tests::on_board;

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

/// Every line said of a message in shop's chat that started `bots`, asked
/// `asked` and named `unknown`, each once, as the room for it shrinks from
/// 164 columns to `least`.
fn said([bots, asked, unknown]: [&[&str]; 3], least: usize) -> Vec<String> {
    let app = on_board();
    let posted = Posted {
        bots: ids(bots),
        asked: ids(asked),
        unknown: ids(unknown),
        ..Posted::default()
    };
    let widths = (least..=164).rev();
    let mut said: Vec<String> = widths
        .map(|width| {
            let line = line(&app, &Theme::color(), ("shop", &posted), width);
            assert!(line.width() <= width, "{width}: {line}");
            line.to_string()
        })
        .collect();
    said.dedup();
    said
}

/// Whole facts go, from where the answers come on, and the names that are
/// nobody's stay longest.
#[test]
fn a_narrow_line_leaves_out_whole_facts_and_keeps_the_names_that_are_nobodys() {
    assert_eq!(
        said([&["lead", "developer"], &[], &["ghost"]], 20),
        [
            "▟█▙ lead, ▚▄▞ developer are on it · their answers are in shop's chat · no bot called @ghost",
            "▟█▙ lead, ▚▄▞ developer are on it · no bot called @ghost",
            "2 bots are on it · no bot called @ghost",
            "no bot called @ghost",
        ]
    );
    assert_eq!(
        said([&["lead"], &[], &["ghost"]], 20),
        [
            "▟█▙ lead is on it · its answer is in shop's chat · no bot called @ghost",
            "▟█▙ lead is on it · no bot called @ghost",
            "no bot called @ghost",
        ]
    );
    assert_eq!(
        said([&["lead", "developer"], &[], &[]], 16),
        [
            "▟█▙ lead, ▚▄▞ developer are on it · their answers are in shop's chat",
            "▟█▙ lead, ▚▄▞ developer are on it",
            "2 bots are on it",
        ]
    );
}

#[test]
fn how_many_were_asked_stays_longer_than_where_they_answer() {
    assert_eq!(
        said(
            [&["lead", "developer"], &["qa", "ops", "docs"], &["ghost"]],
            20
        ),
        [
            "▟█▙ lead, ▚▄▞ developer are on it · asked 3 more · any answers are in shop's chat · no bot called @ghost",
            "▟█▙ lead, ▚▄▞ developer are on it · asked 3 more · no bot called @ghost",
            "2 bots are on it · asked 3 more · no bot called @ghost",
            "no bot called @ghost",
        ]
    );
    assert_eq!(
        said([&[], &["qa", "ops", "docs"], &[]], 11),
        [
            "asked all 3 · any answers are in shop's chat",
            "asked all 3",
        ]
    );
}

#[test]
fn a_message_that_starts_no_bot_says_so_in_every_width() {
    assert_eq!(
        said([&[], &[], &["ghost"]], 20),
        [
            "It's in shop's chat, and starts no bot · no bot called @ghost",
            "It starts no bot · no bot called @ghost",
            "no bot called @ghost",
        ]
    );
    assert_eq!(
        said([&[], &[], &[]], 16),
        ["It's in shop's chat, and starts no bot", "It starts no bot"]
    );
}

/// More names than fit are counted, not cut. Only one name alone that's
/// wider than the line is.
#[test]
fn names_that_are_nobodys_are_counted_where_they_dont_fit() {
    let ways = said([&["lead"], &[], &["ghost", "phantom", "spirit"]], 31);
    assert_eq!(
        &ways[1..],
        [
            "▟█▙ lead is on it · no bot called @ghost, @phantom, @spirit",
            "no bot called @ghost, @phantom, @spirit",
            "no bot called @ghost and 2 more",
        ]
    );
    let ways = said([&["lead"], &[], &["ghost"]], 18);
    assert_eq!(ways.last().map(String::as_str), Some("no bot called @gh…"));
}
