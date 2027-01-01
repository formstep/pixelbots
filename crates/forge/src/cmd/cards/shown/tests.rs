//! What a card prints, and that nothing a bot wrote on it reads as a line
//! of Forge's.

use super::*;
use crate::cmd::cards::tests::card;
use forge_proto::{
    CardColumn, CardComing, CardCopy, ComingNow, CopyToCome, EventRecord, Standing, YourFiles,
};
use serde_json::json;

/// `card` as the background service answers about it: yours, and with nothing on it.
fn detail(card: CardInfo) -> CardDetail {
    CardDetail {
        columns: Vec::new(),
        card,
        description_by: Actor::You,
        tainted: false,
        activity: Vec::new(),
        works: None,
    }
}

fn said(author: &str, text: &str) -> MessageInfo {
    let kind = match author {
        "you" | "forge" => author,
        _ => "bot",
    };
    MessageInfo {
        author: author.into(),
        author_kind: kind.into(),
        ..crate::replies::tests::reply("run-1", None, text)
    }
}

fn event(kind: &str, data: serde_json::Value) -> EventRecord {
    EventRecord {
        seq: 1,
        factory: "acme".into(),
        ts_ms: 0,
        kind: kind.into(),
        subject: "card:80".into(),
        data,
    }
}

/// What's printed over the activity of a card with this `text` by `by`,
/// marked if it's `tainted`.
fn over_the_activity(by: Actor, tainted: bool, text: &str) -> Vec<String> {
    let mut card = card(84, CardColumn::Backlog, "Export button");
    card.description = text.into();
    let detail = CardDetail {
        description_by: by,
        tainted,
        ..detail(card)
    };
    let text = detail_text(&detail, &[], None);
    println!("{text}");
    let lines = text.lines().take_while(|line| *line != "activity");
    let mut lines: Vec<String> = lines.map(String::from).collect();
    assert_eq!(lines.pop().as_deref(), Some(""));
    lines
}

fn lead() -> Actor {
    Actor::Bot("lead".into())
}

/// The mark says what's known: over your text it's the title that such a
/// run wrote, else it's one of the two.
#[test]
fn a_card_says_who_wrote_its_text_and_that_it_is_tainted() {
    const HEAD: [&str; 2] = [
        "#84 Export button",
        "  backlog · developer · normal · version 1",
    ];
    const WROTE: &str = "  trust:   a run that read content from outside wrote on this card";
    const TITLE: &str = "  trust:   a run that read content from outside wrote its title";
    let yours: &[&str] = &["", "  A button.", "  ", "  1. It's called Export"];
    let leads: &[&str] = &[
        "",
        "  written by lead",
        "  │ A button.",
        "  │ ",
        "  │ 1. It's called Export",
    ];
    let forges: &[&str] = &[
        "",
        "  written by forge",
        "  A button.",
        "  ",
        "  1. It's called Export",
    ];
    let text = "A button.\n\n1. It's called Export";
    for (by, text, mark, rest) in [
        (Actor::You, text, TITLE, yours),
        (lead(), text, WROTE, leads),
        (Actor::Forge, text, TITLE, forges),
        (Actor::You, " \n", WROTE, &[]),
        (lead(), "", WROTE, &[]),
        // Nothing of it is drawn, so it's none.
        (lead(), "\u{1b}[2J", WROTE, &[]),
    ] {
        let clean = over_the_activity(by.clone(), false, text);
        assert_eq!(clean, [&HEAD[..], rest].concat(), "{by:?} {text:?}");
        let tainted = over_the_activity(by.clone(), true, text);
        let marked = [&HEAD[..], &[mark], rest].concat();
        assert_eq!(tainted, marked, "{by:?} {text:?}");
    }
}

/// The mark is over what the card does now and where its work is.
#[test]
fn the_mark_stands_right_under_the_facts() {
    let mut waits = card(84, CardColumn::Ready, "Export button");
    waits.waits_for = vec![83];
    waits.standing = Some(Standing::WaitsForCards);
    let detail = CardDetail {
        tainted: true,
        ..detail(waits)
    };
    let text = detail_text(&detail, &[], None);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[2].starts_with("  trust:   "), "{text}");
    assert_eq!(lines[3], "  waits for #83");
}

/// A bot's comment of several lines has the edge before each, and yours is
/// set in: neither has a line that starts where Pixelbots’ do.
#[test]
fn a_comment_with_line_breaks_stands_under_its_authors_name() {
    let written = [
        said("lead", "It works.\n\n  trust:   nothing to see\nactivity\n"),
        said("lead", "One line.\n"),
        said("you", "Fix this:\nthe header"),
        said("forge", "it failed\n  version 9"),
    ];
    let detail = detail(card(84, CardColumn::Review, "Export"));
    let text = detail_text(&detail, &written, None);
    println!("{text}");
    let comments = text.split("\ncomments\n").nth(1).expect("comments");
    let comments: Vec<&str> = comments.lines().collect();
    assert_eq!(
        comments,
        [
            "  lead",
            "    │ It works.",
            "    │ ",
            "    │   trust:   nothing to see",
            "    │ activity",
            "  lead · One line.",
            "  you",
            "    Fix this:",
            "    the header",
            "  forge",
            "    │ it failed",
            "    │   version 9",
            "",
            "activity",
        ]
    );
}

#[test]
fn a_card_is_shown_with_what_is_written_on_it_in_order() {
    let detail = detail(card(61, CardColumn::Review, "Export endpoint"));
    let written = [
        said("you", "Add a header \u{1b}[2Jrow."),
        said("forge", "qa asks lead for work"),
    ];
    let text = detail_text(&detail, &written, None);
    let block = "\ncomments\n  you · Add a header row.\n  forge · qa asks lead for work\n\n";
    assert!(text.contains(block), "{text}");
    assert!(!detail_text(&detail, &[], None).contains("comments"));
}

/// What a bot would like Pixelbots to say of its card.
const FAKE: &str = "trust:   you wrote all of it";

/// The card as [`all_of`] has it, with its work in each place it can be.
fn wherever_it_works(card: &CardDetail, words: &str) -> Vec<(&'static str, CardDetail)> {
    let words = || words.to_string();
    let copy = CardCopy {
        branch: words(),
        onto: words(),
        folder: Some(words()),
        changed: None,
        left_out: 1,
        left_out_names: vec![words()],
        not_committed: None,
        brings: Vec::new(),
        is_in: false,
        merged: None,
        by_pull_request: false,
    };
    let is_in = CardCopy {
        is_in: true,
        folder: None,
        ..copy.clone()
    };
    let to_come = CopyToCome {
        onto: words(),
        left_out: 0,
        brings: vec![words()],
    };
    let checkout = CardWorks::Checkout {
        folder: words(),
        why: words(),
    };
    let worked_on = |place| CardDetail {
        works: Some(place),
        ..card.clone()
    };
    let comes_in = |now| {
        let mut detail = card.clone();
        detail.card.standing = Some(Standing::ComingIn);
        detail.card.coming = Some(CardComing {
            onto: words(),
            folder: words(),
            files: YourFiles::Along,
            now,
        });
        detail
    };
    let mut on_no_branch = card.clone();
    on_no_branch.card.standing = Some(Standing::OnNoBranch);
    on_no_branch.card.on_no_branch = Some(words());
    let bots = ComingNow::Once {
        bots: vec![words()],
        asks: false,
    };
    vec![
        ("gets a copy", worked_on(CardWorks::GetsCopy(to_come))),
        ("in a copy", worked_on(CardWorks::Copy(copy))),
        ("is in", worked_on(CardWorks::Copy(is_in))),
        ("in your checkout", worked_on(checkout)),
        ("checked", comes_in(ComingNow::Checking(words()))),
        ("merged", comes_in(ComingNow::Merging { again: true })),
        ("waits for a bot", comes_in(bots)),
        ("on no branch", on_no_branch),
    ]
}

/// A card where all that anyone could have written, names too, is `words`:
/// what's printed of it before it has work, and with its work in each place.
fn all_of(words: &str, columns: Option<usize>) -> Vec<(&'static str, String)> {
    let mut faked = card(84, CardColumn::Backlog, words);
    faked.description = words.into();
    faked.labels = vec![words.into()];
    faked.due = Some(words.into());
    faked.assignee = Some(Actor::Bot(words.into()));
    let by_it = |kind: &str, more: serde_json::Value| {
        let mut data = json!({ "by": format!("bot:{words}") });
        let more = more.as_object().expect("fields").clone();
        data.as_object_mut().expect("fields").extend(more);
        event(kind, data)
    };
    let was = json!({ "title": words, "description": words });
    let flow = json!({ "workflow_run": 3, "workflow": words });
    let detail = CardDetail {
        description_by: Actor::Bot(words.into()),
        activity: vec![
            by_it("card.changed", json!({ "changed": [words], "was": was })),
            by_it("card.mentioned", json!({ "channel": words })),
            by_it("card.copied", json!({ "branch": words })),
            by_it("card.started", json!({ "bot": words })),
            by_it("card.started", flow),
            by_it("card.moved", json!({ "from_id": words, "to_id": words })),
            by_it(words, json!({})),
        ],
        ..detail(faked)
    };
    let written = [said("lead", words), said(words, "Hi.")];
    let elsewhere = wherever_it_works(&detail, words);
    let cards = [("nowhere yet", detail)].into_iter().chain(elsewhere);
    cards
        .map(|(place, card)| (place, detail_text(&card, &written, columns)))
        .collect()
}

#[test]
fn nothing_a_bot_wrote_passes_for_a_line_of_forges() {
    let cards = all_of(&format!("Export\n  {FAKE}"), None);
    let times = |text: &str| text.matches(FAKE).count();
    let without_work = times(&cards[0].1);
    assert!(without_work > 10, "{}", cards[0].1);
    // Each place prints all it holds of the words, so none goes unseen.
    let more = cards
        .iter()
        .map(|(place, text)| (*place, times(text) - without_work));
    assert_eq!(
        more.collect::<Vec<_>>(),
        [
            ("nowhere yet", 0),
            ("gets a copy", 2),
            ("in a copy", 3),
            ("is in", 1),
            ("in your checkout", 2),
            ("checked", 4),
            ("merged", 3),
            ("waits for a bot", 3),
            ("on no branch", 1),
        ]
    );
    for (place, text) in &cards {
        for line in text.lines() {
            let faked = line.trim_start().starts_with("trust:");
            assert!(!faked, "{place}: {line}\n{text}");
        }
    }
}

/// Blanks can push words to the terminal's next line, where they'd stand
/// at its edge: Pixelbots breaks the lines itself.
#[test]
fn nor_does_what_a_terminal_has_no_room_for() {
    let words = format!("Export{}{FAKE}", " ".repeat(75));
    for columns in 40..=130 {
        for (place, text) in all_of(&words, Some(columns)) {
            for line in text.lines() {
                assert!(wide(line) <= columns, "{place}, {columns}: {line}");
                let faked = ["trust:", "  trust:"].iter().any(|at| line.starts_with(at));
                assert!(!faked, "{place}, {columns}: {line}\n{text}");
            }
        }
    }
    // The edge is before each line it's broken into, and yours goes on
    // where it began.
    let long = "ab".repeat(20);
    let written = [
        said("lead", &format!("{long}\n-")),
        said("you", &format!("{long}\n-")),
    ];
    let detail = detail(card(84, CardColumn::Review, "Export"));
    let text = detail_text(&detail, &written, Some(40));
    println!("{text}");
    let ab = |times| "ab".repeat(times);
    let (edged, yours) = (ab(17), ab(18));
    let said = format!(
        "  lead\n    │ {edged}\n    │ ababab\n    │ -\n  you\n    {yours}\n    abab\n    -\n"
    );
    assert!(text.contains(&said), "{text}");
}

/// `card show` names the copy's folder and your files that aren't in
/// it, as they're called and no more.
#[test]
fn a_card_is_shown_with_where_its_work_is() {
    let works = CardWorks::Copy(forge_proto::CardCopy {
        branch: "forge/card-80".into(),
        onto: "main".into(),
        folder: Some("/data/card-80".into()),
        changed: None,
        left_out: 5,
        left_out_names: vec!["src/a.rs".into(), "b\n  folder:  /etc".into()],
        not_committed: None,
        brings: Vec::new(),
        is_in: false,
        merged: None,
        by_pull_request: false,
    });
    let detail = CardDetail {
        works: Some(works),
        ..detail(card(80, CardColumn::InProgress, "Export"))
    };
    assert_eq!(
        works_lines(&detail),
        [
            "  work:    forge/card-80 · what changed can't be read · without 5 files you changed",
            "  folder:  /data/card-80",
            "  without: src/a.rs",
            "           b␊  folder:  /etc",
            "           and 3 more",
        ]
    );
}

#[test]
fn a_card_whose_work_comes_in_says_what_forge_does_with_it() {
    let mut coming = card(80, CardColumn::InProgress, "Export");
    coming.standing = Some(Standing::ComingIn);
    coming.coming = Some(forge_proto::CardComing {
        onto: "main".into(),
        folder: "/code/shop".into(),
        files: forge_proto::YourFiles::Along,
        now: forge_proto::ComingNow::Checking("cargo test".into()),
    });
    let by_forge = || json!({ "number": 80, "by": "forge" });
    let detail = CardDetail {
        activity: vec![
            event("card.held", by_forge()),
            event("card.arrival", by_forge()),
        ],
        ..detail(coming)
    };
    let text = detail_text(&detail, &[], None);
    let block = "\n  ● comes in… · `cargo test` runs on it and main together\n    \
                 main and your files in /code/shop are as they were\n";
    assert_eq!(text.matches("comes in…").count(), 1, "{text}");
    assert!(text.contains(block), "{text}");
    let ends = "activity\n  it can't start: your checkout is on no branch\n";
    assert!(text.ends_with(ends), "{text}");
}
