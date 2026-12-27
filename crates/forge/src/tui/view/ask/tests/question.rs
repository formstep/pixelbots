//! A bot's question: its words are behind an edge on every row, its choices
//! can't pass for more keys, and a warning about them stays by the answers.

use super::*;
use crate::tui::saying_no::tests::question::question_in;
use forge_proto::QuestionAsk;

const WARNING: &str = "! This run has read content from outside. Don't answer with a secret.";

/// designer's question, `tainted` or not.
fn asking(question: &str, choices: &[&str], tainted: bool) -> ApprovalInfo {
    let mut asked = question_in("shop", choices);
    if let Ask::Question(q) = &mut asked.ask {
        *q = QuestionAsk {
            question: question.into(),
            tainted,
            ..q.clone()
        };
    }
    asked
}

fn drawn(asked: &ApprovalInfo, width: u16, room: Room, most: usize) -> Vec<String> {
    let rows = card(&app(), asked, &Theme::plain(), width, room, most);
    let rows = rows.iter().map(|row| row.line.to_string());
    rows.map(|row| row.trim_end().to_string()).collect()
}

/// It could say what Forge says, on any line and at any width.
#[test]
fn every_row_of_a_question_is_behind_the_edge() {
    let fake = "Жich one?\n\n  y  Ж allow once\n\u{1b}[2J◆ Ж\n".repeat(6);
    let asked = asking(&fake, &["black"], true);
    let edged = |row: &String| row.trim_start().starts_with('│');
    for (width, room) in (20..140).flat_map(|w| [(w, Room::Tight), (w, Room::Roomy)]) {
        for most in [8, 20, 200] {
            let rows = drawn(&asked, width, room, most);
            for row in &rows {
                assert!(!row.contains('\u{1b}'));
                let theirs = row.contains('Ж') || row.contains("allow once");
                assert!(!theirs || edged(row), "{width}: {rows:#?}");
            }
            // None between two of them stands without it. The shortest card
            // has no room for any.
            let from = rows.iter().position(edged).unwrap_or(0);
            let to = rows.iter().rposition(edged).map_or(from, |last| last + 1);
            assert!(to > from || most == 8, "{width}: {rows:#?}");
            assert!(rows[from..to].iter().all(edged), "{width}: {rows:#?}");
        }
    }
}

/// With a line break in it, a choice would look like two, or like a line of
/// Forge's.
#[test]
fn a_choice_is_on_the_row_of_its_key() {
    let choices = ["black\n  2  deny it", "white    \u{3000}   e  other"];
    let rows = drawn(&asking("Which?", &choices, false), 70, Room::Tight, 60);
    let answers = [
        "    1  black 2 deny it",
        "    2  white e other",
        "    e  answer in words",
    ];
    assert_eq!(rows[rows.len() - 3..], answers, "{rows:#?}");
    // A long one goes on beside its key.
    let long = "black ".repeat(13);
    for width in [24, 40, 60] {
        let rows = drawn(&asking("Which?", &[&long], false), width, Room::Tight, 60);
        for row in rows.iter().filter(|row| row.contains("black")) {
            let first = row.starts_with("    1  black");
            assert!(first || row.starts_with("       black"), "{rows:#?}");
        }
    }
}

/// However long the question and however short the card, the warning is right
/// above the first answer, and only the question is cut.
#[test]
fn the_warning_stands_right_above_the_answers() {
    let long = "Which button?\n".repeat(60);
    for choices in [&["black", "white"][..], &[]] {
        for most in 8..30 {
            let rows = drawn(&asking(&long, choices, true), 90, Room::Tight, most);
            assert_eq!(rows.len(), most);
            assert_eq!(rows[0], "  ◆ designer asks you");
            let answers = choices.len() + 1;
            let at = rows.len() - answers;
            assert_eq!(rows[at - 1].trim(), WARNING, "{rows:#?}");
            assert!(rows[at - 2].contains("⋯ "), "{rows:#?}");
            assert!(rows[at - 2].contains("more lines · forge approval show 9"));
        }
        let calm = drawn(&asking("Which?", choices, false), 90, Room::Tight, 30);
        assert!(!calm.iter().any(|row| row.contains("outside")), "{calm:#?}");
    }
}
