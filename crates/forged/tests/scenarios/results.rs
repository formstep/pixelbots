//! What a card's work came to, shown to you (spec §10.5, ADR 70): a run on
//! a card shows it, another isn't offered to, no picture comes from a file
//! its bot would have to ask you about, and only you look at them.

use crate::card_work::{export, ready};
use crate::harness::{Daemon, call, event, file_permissions, last_results, post, refusal};
use forge_llm::FakeTurn;
use forge_proto::{PictureSide, ResultInfo, ToolImage, code, method};
use serde_json::{Value, json};
use std::path::Path;

#[path = "results/phone.rs"]
mod phone;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x05\0\0\0\x02\xd0now";

fn show(before: Option<&str>) -> FakeTurn {
    let mut args = json!({
        "words": "The export opens in Excel",
        "after": "now.png",
        "tried": [{ "words": "Opens in Excel", "worked": true }],
    });
    if let Some(before) = before {
        args["before"] = json!(before);
    }
    FakeTurn::call("", "show_result", &args)
}

fn offered(d: &Daemon, request: usize) -> bool {
    let requests = d.fake.requests();
    requests[request]
        .tools
        .iter()
        .any(|t| t.name == "show_result")
}

/// A daemon whose developer may read files as `read` says, with the picture
/// `now.png` in the project's folder, once the developer's run on card #1
/// that calls `turn` is over.
async fn shown(read: &str, turn: FakeTurn) -> (Daemon, tempfile::TempDir) {
    let rules = format!("read = \"{read}\"");
    let setup = |f: &Path| file_permissions(f, "developer", &rules);
    let (d, dir) = Daemon::start_in_app([turn, FakeTurn::text("Done.")], setup).await;
    std::fs::write(dir.path().join("now.png"), PNG).expect("a picture");
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    (d, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn you_look_at_what_a_cards_work_came_to() {
    let (d, _dir) = shown("always", show(None)).await;
    assert!(offered(&d, 0));
    assert!(last_results(&d)[0].contains("under card #1"));
    let client = d.client().await;
    let listed: Vec<ResultInfo> = call(&client, method::RESULT_LIST, Value::Null).await;
    let [result] = listed.as_slice() else {
        panic!("{listed:?}");
    };
    assert_eq!((result.card, result.run, result.tainted), (1, 1, false));
    assert_eq!(result.words, "The export opens in Excel");
    assert!(result.tried[0].worked);
    assert_eq!(result.pictures, [PictureSide::After]);

    let after = json!({ "card": 1, "side": "after" });
    let picture: ToolImage = call(&client, method::RESULT_PICTURE, after).await;
    assert_eq!(picture.mime_type, "image/png");
    assert_eq!(picture.data, "iVBORw0KGgoAAAANSUhEUgAABQAAAALQbm93");
    for (card, side) in [(1, "before"), (2, "after")] {
        let asked = json!({ "card": card, "side": side });
        let refused = refusal(&client, method::RESULT_PICTURE, asked).await;
        assert_eq!(refused.0, code::NOT_FOUND, "{card} {side}");
    }
}

/// A run in a chat works on no card, so there's nothing it could show.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_without_a_card_isnt_offered_it() {
    let turns = [show(None), FakeTurn::text("Done.")];
    let (d, _dir) = Daemon::start_in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer show me").await;
    event(&mut notes, "run.completed", "run:1").await;
    assert!(!offered(&d, 0));
    let listed: Vec<ResultInfo> = call(&client, method::RESULT_LIST, Value::Null).await;
    assert_eq!(listed, []);
}

/// It would show you a file its bot can't read without your yes: refused
/// before the file is opened, and nothing is asked of you.
#[tokio::test(flavor = "multi_thread")]
async fn no_picture_comes_from_a_file_its_bot_would_ask_about() {
    for read in ["ask", "never"] {
        let (d, _dir) = shown(read, show(Some("gone.png"))).await;
        let told = last_results(&d);
        assert!(
            told[0].starts_with("Nothing was shown: your rules"),
            "{told:?}"
        );
        let client = d.client().await;
        let listed: Vec<ResultInfo> = call(&client, method::RESULT_LIST, Value::Null).await;
        assert_eq!(listed, [], "{read}");
    }
}
