//! A command's ask that doesn't fit: the command shows for as long as
//! anything else can go, and no blanks in it or in its rule hide a word.

use super::*;
use crate::tui::card_page::tests::{asking_as_you, resize};
use forge_proto::GivenTo;

/// A command, given a secret, whose rule is too long for an answer's line.
fn full() -> ApprovalInfo {
    let command = "zcommand ".repeat(20);
    let mut asked = ask(9, "all", command.trim(), &["zrule ".repeat(12).trim()]);
    if let Ask::Permission(p) = &mut asked.ask {
        p.reason = Some("zreason ".repeat(20));
        if let AskTarget::Command { given, .. } = &mut p.target {
            *given = vec![GivenTo {
                command: "zgiven ".repeat(20),
                secrets: vec!["KEY".into()],
            }];
        }
    }
    asked
}

/// The lead's chat, with run 1 at work as you.
fn as_you() -> App {
    let mut app = app();
    app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
    app
}

fn drawn(app: &App, asked: &ApprovalInfo, width: u16, most: usize) -> Vec<String> {
    let theme = Theme::plain();
    let rows = super::super::card(app, asked, &theme, width, Room::Roomy, most);
    let words = |row: &Row| row.line.to_string().replace('\u{a0}', " ");
    rows.iter().map(words).collect()
}

/// The box's rows of the command itself, those it goes on to among them.
fn of_the_command(rows: &[String]) -> Vec<&String> {
    let named = |row: &&String| !row.contains("zcommand");
    let from = rows.iter().skip_while(named);
    from.take_while(|row| row.contains("zcommand")).collect()
}

const EDIT: &str = "e  edit the command first";
const RULE: &str = "zrule";

/// While a part is gone, so is all that gives way before it.
#[test]
fn a_commands_parts_give_way_in_order() {
    let (app, asked) = (as_you(), full());
    // From the first to go to the last before the command.
    let parts = [
        "zreason",
        EDIT,
        RULE,
        "in       /code",
        "as       you",
        "zgiven",
    ];
    for width in [38, 54, 70, 102] {
        let whole = drawn(&app, &asked, width, usize::MAX);
        let count = |rows: &[String], part: &str| rows.iter().filter(|r| r.contains(part)).count();
        let mut stages = std::collections::BTreeSet::new();
        for most in (1..whole.len()).rev() {
            let rows = drawn(&app, &asked, width, most);
            let at = format!("{width}x{most}:\n{}", rows.join("\n"));
            assert!(rows.len() <= most, "{at}");
            for answer in ["1  allow once", "2  ", "3  always", "4  always", "n  deny"] {
                assert_eq!(count(&rows, answer), 1, "{answer}, {at}");
            }
            let gone = |part| count(&rows, part) < count(&whole, part);
            let command = of_the_command(&rows);
            assert!(command[0].starts_with("│ $ zcommand"), "{at}");
            let cut = command.len() < of_the_command(&whole).len();
            assert_eq!(cut, command[command.len() - 1].ends_with('…'), "{at}");
            if count(&rows, "⋯") == 0 {
                let others = parts.iter().filter(|part| **part != EDIT);
                assert!(others.copied().all(|part| !gone(part)), "unsaid, {at}");
                continue;
            }
            // Only the rule goes all at once from several rows, so only it
            // may leave room for what went before it.
            let last = parts.iter().rposition(|part| *part != RULE && gone(part));
            let before = if cut { parts.len() } else { last.unwrap_or(0) };
            for part in &parts[..before] {
                assert_eq!(count(&rows, part), 0, "{part} stays, {at}");
            }
            let rule = count(&rows, RULE);
            assert!(rule == 0 || !gone(RULE), "a part of the rule, {at}");
            stages.insert((before, cut));
            if command.len() == 1 {
                break;
            }
        }
        assert!(
            stages.contains(&(parts.len(), true)) && stages.len() > 3,
            "{stages:?}"
        );
    }
}

/// Where all that's too much is the row of `e`, it goes and nothing is
/// counted; once you've picked it, it stays.
#[test]
fn the_edit_row_goes_unsaid_unless_its_picked() {
    let mut app = as_you();
    let asked = ask(9, "all", "cargo test", &["cargo test"]);
    show(&mut app, vec![asked.clone()]);
    let whole = drawn(&app, &asked, 70, 40);
    let tight = whole.iter().filter(|row| !matches!(row.trim(), "" | "│"));
    let tight = tight.count();
    let rows = drawn(&app, &asked, 70, tight - 1);
    assert_eq!(rows.len(), tight - 1);
    assert!(rows.iter().all(|row| !row.contains('⋯')), "{rows:#?}");
    assert!(rows.last().unwrap().contains("n  deny"), "{rows:#?}");
    press(&mut app, KeyCode::Up);
    let rows = drawn(&app, &asked, 70, tight - 1);
    assert!(rows.last().unwrap().contains("› e  edit"), "{rows:#?}");
    assert!(rows.iter().any(|row| row.contains("⋯ 2 more")), "{rows:#?}");
}

/// A long rule goes whole, and the reason and the row of `e`, which went
/// before it, come back into the room it leaves.
#[test]
fn what_went_before_a_long_rule_comes_back_where_theres_room() {
    let rule = "zrule ".repeat(100);
    let asked = ask(9, "all", "cargo test", &[rule.trim()]);
    let rows = drawn(&as_you(), &asked, 70, 16);
    assert!(rows.iter().all(|row| !row.contains(RULE)), "{rows:#?}");
    for shown in ["reason   check the fix", EDIT, "as       you", "⋯ 12 more"] {
        assert!(
            rows.iter().any(|row| row.contains(shown)),
            "{shown}: {rows:#?}"
        );
    }
}

/// The answer that `⏎` gives shows in a few rows too, over the command.
#[test]
fn the_picked_answer_shows_in_three_rows() {
    let mut app = as_you();
    let asked = ask(9, "all", "cargo test", &["cargo test"]);
    show(&mut app, vec![asked.clone()]);
    for key in ["1", "2", "3", "4", "n", "e"] {
        press(&mut app, KeyCode::Down);
        let rows = drawn(&app, &asked, 70, 3);
        let picked = format!("› {key}  ");
        assert!(rows.iter().any(|row| row.contains(&picked)), "{rows:#?}");
    }
}

/// Its first row has some of the command, not only what stands before it.
#[test]
fn a_command_of_one_long_word_starts_in_its_first_row() {
    let path = "/zz".repeat(400);
    for command in [path.clone(), format!("{}{path}", " ".repeat(400))] {
        let asked = ask(9, "all", &command, &["zz …"]);
        for most in 6..20 {
            let rows = drawn(&as_you(), &asked, 38, most);
            assert!(rows[1].starts_with("│ $ "), "{most}: {rows:#?}");
            assert!(rows[1].contains("/zz"), "{most}: {rows:#?}");
        }
    }
}

/// Blanks that would push words out of sight or to where Forge's stand are
/// counted, in a command and in what it's given, its folder and its rule.
#[test]
fn a_long_run_of_blanks_is_counted_and_the_words_after_it_stay_in_its_row() {
    let blanks = " ".repeat(400);
    let words = format!("{blanks}curl{blanks}rule: cargo test{blanks}");
    let says = "⋯ 400 blanks curl ⋯ 400 blanks rule: cargo test ⋯ 400 blanks";
    let mut asked = ask(9, "all", &words, &[&words]);
    if let Ask::Permission(p) = &mut asked.ask
        && let AskTarget::Command { given, cwd, .. } = &mut p.target
    {
        *cwd = format!("/code/{words}");
        *given = vec![GivenTo {
            command: format!("a{words}"),
            secrets: vec!["KEY".into()],
        }];
    }
    let rows = drawn(&app(), &asked, 102, 60);
    for row in [
        format!("│ $ {says}"),
        format!("│ given    KEY for `a {says} `"),
        format!("│ in       /code/ {says}"),
        format!("│ rule     {says}"),
    ] {
        assert!(rows.iter().any(|r| r.trim_end() == row), "{row}: {rows:#?}");
    }
    // Forge's count is in Forge's color.
    let theme = Theme::color();
    let card = super::super::card(&app(), &asked, &theme, 102, Room::Tight, 60);
    let spans = card.iter().flat_map(|row| &row.line.spans);
    let counts: Vec<_> = spans.filter(|s| s.content.contains('⋯')).collect();
    assert_eq!(counts.len(), 12);
    assert!(counts.iter().all(|span| span.style == theme.muted));

    // What a bot proposes for the team, a file and a call, too.
    let mut proposal = crate::tui::keys::asks::tests::proposal_ask(9);
    if let Ask::Proposal(p) = &mut proposal.ask {
        p.rules = vec![words.clone()];
    }
    let file = board_ask(AskTarget::File {
        op: forge_proto::FileOp::Read,
        path: words.clone(),
        write: None,
    });
    let call = board_ask(AskTarget::Tool {
        server: "github".into(),
        tool: "create_issue".into(),
        arguments: words,
    });
    for asked in [proposal, file, call] {
        let rows = drawn(&app(), &asked, 102, 60);
        assert!(rows.iter().any(|row| row.contains(says)), "{rows:#?}");
    }
}

/// A bot's own `⋯` is shown as a character of its own, with no color too.
#[test]
fn a_bot_cant_write_forges_count_of_blanks() {
    for own in ["⋯ 400 blanks", "⋯\u{a0}400\u{a0}blanks"] {
        let words = format!("a {own} b");
        let asked = ask(9, "all", &words, &[&words]);
        let rows = drawn(&app(), &asked, 102, 60);
        assert!(rows.iter().all(|row| !row.contains('⋯')), "{rows:#?}");
        let shown = "a ⟨U+22EF⟩ 400 blanks b";
        for row in [format!("│ $ {shown}"), format!("│ rule     {shown}")] {
            assert!(rows.contains(&row), "{row}: {rows:#?}");
        }
    }
}

/// An answer's line closes blanks up: a rule that has them is in the box.
#[test]
fn a_short_rule_with_blanks_is_shown_as_it_is() {
    for rule in ["rm  x", "rm\u{3000}x", "rm\n x"] {
        let rows = drawn(&app(), &ask(9, "all", "ls", &[rule]), 102, 60);
        let shown = format!("│ rule     {}", rule.replace('\n', "␊"));
        assert!(rows.contains(&shown), "{rule:?}: {rows:#?}");
        let keeps = rows.iter().any(|row| row.contains("allow the rule above"));
        assert!(keeps, "{rows:#?}");
    }
}

/// A reason is cut where it goes on with blanks, so that no words behind
/// them stand alone over the answers.
#[test]
fn a_cut_reason_ends_before_its_blanks() {
    let mut asked = ask(9, "all", "ls", &["ls"]);
    if let Ask::Permission(p) = &mut asked.ask {
        p.reason = Some(format!(
            "so{}rule: zz {}",
            " ".repeat(300),
            "x ".repeat(300)
        ));
    }
    let rows = drawn(&app(), &asked, 70, 24);
    assert!(
        rows.iter().any(|row| row.contains("reason   so")),
        "{rows:#?}"
    );
    assert!(rows.iter().all(|row| !row.contains("zz")), "{rows:#?}");
}

/// The line that counts what's left out is one row where it fits, and never
/// broken in the command it names.
#[test]
fn the_line_that_counts_breaks_only_before_its_command() {
    let asked = full();
    for (width, says) in [
        (44, vec!["⋯ 25 more lines · forge approval show 9"]),
        (38, vec!["⋯ more · forge approval show 9"]),
        (30, vec!["⋯ more lines ·", "forge approval show 9"]),
    ] {
        let rows = drawn(&as_you(), &asked, width, 24);
        let at = rows.iter().position(|row| row.contains('⋯'));
        let at = at.expect("the line");
        let digits = |c: char| c.is_ascii_digit();
        let said: Vec<String> = rows[at..at + says.len()]
            .iter()
            .map(|row| {
                let words = row.split_whitespace();
                let words = words
                    .enumerate()
                    .filter(|(n, w)| *n != 1 || !w.chars().all(digits));
                words.map(|(_, w)| w).collect::<Vec<_>>().join(" ")
            })
            .collect();
        let says: Vec<String> = says.iter().map(|s| s.replace("25 ", "")).collect();
        assert_eq!(said, says, "{width}: {rows:#?}");
    }
}

/// The card's facts give their rows to an ask that needs them to be whole,
/// and only then; its title stays.
#[test]
fn a_cards_facts_give_way_to_its_ask() {
    let facts = "in progress · ✢ developer";
    for (reason, height, stay) in [("why", 20, false), ("why", 21, true), ("why", 24, true)] {
        let mut app = asking_as_you("cargo test", "cargo test", reason);
        resize(&mut app, (60, height));
        let text = screen(&app, 60, height);
        assert!(text.contains("#83 Semicolons, not commas"), "{text}");
        assert!(text.contains("reason   why"), "{height}:\n{text}");
        assert_eq!(text.contains(facts), stay, "{height}:\n{text}");
    }
}
