//! What a card prints.

use super::*;
use crate::cmd::cards::tests::card;
use forge_proto::{Actor, CardColumn, CardInfo, EventRecord, Standing};
use serde_json::json;

/// `card` as forged answers about it: yours, and with nothing on it.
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

#[test]
fn a_card_is_shown_with_what_is_written_on_it_in_order() {
    let detail = detail(card(61, CardColumn::Review, "Export endpoint"));
    let written = [
        said("you", "Add a header \u{1b}[2Jrow."),
        said("forge", "qa asks lead for work"),
    ];
    let text = detail_text(&detail, &written);
    let block = "\ncomments\n  you · Add a header row.\n  forge · qa asks lead for work\n\n";
    assert!(text.contains(block), "{text}");
    assert!(!detail_text(&detail, &[]).contains("comments"));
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
    let text = detail_text(&detail, &[]);
    let block = "\n  ● comes in… · `cargo test` runs on it and main together\n    \
                 main and your files in /code/shop are as they were\n";
    assert_eq!(text.matches("comes in…").count(), 1, "{text}");
    assert!(text.contains(block), "{text}");
    let ends = "activity\n  it can't start: your checkout is on no branch\n";
    assert!(text.ends_with(ends), "{text}");
}
