//! The iPhone app's made-up factory is written by hand in the wire's shape
//! (docs/spec-ios.md §14). This reads each of its answers into
//! `forge-proto`'s type and back, so it holds what forged would send.

use forge_proto::{
    ApprovalInfo, BoardInfo, BoardSummary, BotInfo, FactorySummary, RoutineList, RunSummary,
    UsageSummary,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const FACTORIES: &str = "../../apps/ios/Packages/ForgeKit/Sources/ForgeDemo/Factories";

fn read(file: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(FACTORIES)
        .join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Fails unless `value` is, field for field, what a `T` is on the wire.
fn is_wire<T: Serialize + DeserializeOwned>(what: &str, value: &Value) {
    let read: T = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{what}: {e}"));
    let written = serde_json::to_value(read).expect("JSON");
    assert_eq!(&written, value, "{what}");
}

/// A question to you and its wait come with docs/spec-relay.md §7, which
/// `forge-proto` doesn't have yet. Until it does, they're held as the
/// nearest it has.
fn without_questions(factory: &mut Value) {
    let you = |of: &mut Value| {
        if of["wait_reason"] == "you" {
            of["wait_reason"] = json!("permission");
        }
    };
    for run in factory["run.list"].as_array_mut().expect("runs") {
        you(run);
    }
    for board in factory["board.show"].as_array_mut().expect("boards") {
        for card in board["cards"].as_array_mut().expect("cards") {
            if card["run"].is_object() {
                you(&mut card["run"]);
            }
        }
    }
    let asks = factory["approval.list"].as_array_mut().expect("asks");
    asks.retain(|ask| ask["ask"]["kind"] != "question");
}

/// Protocol 23 has every board, card and run in a project, and says a
/// board is linked no more. Until the app speaks it, what it was before is
/// held as what it is now, with `main` for the factory's own.
fn of_projects(answer: &mut Value, main: &str) {
    match answer {
        Value::Array(all) => all.iter_mut().for_each(|one| of_projects(one, main)),
        Value::Object(fields) => {
            fields.remove("linked");
            if let Some(project) = fields.get_mut("project").filter(|p| p.is_null()) {
                *project = json!(main);
            }
            if fields.get("kind") == Some(&json!("run_start")) {
                fields.insert("folder".into(), Value::Null);
            }
            fields.values_mut().for_each(|one| of_projects(one, main));
        }
        _ => {}
    }
}

/// Protocol 24 says of a card how far its work came in and that it can't
/// start. Until the app speaks it, no card of its does either.
fn of_cards(boards: &mut Value) {
    for board in boards.as_array_mut().expect("boards") {
        for card in board["cards"].as_array_mut().expect("cards") {
            for new in ["coming", "on_no_branch"] {
                card[new] = Value::Null;
            }
        }
    }
}

/// Protocol 24 has no channels: a factory doesn't count them, and a routine
/// names none. Until the app speaks it, `field` of each of `all` is left out,
/// and its `channel.list` isn't checked.
fn without(field: &str, all: &mut Value) {
    for one in all.as_array_mut().expect("a list") {
        one.as_object_mut().expect("an object").remove(field);
    }
}

#[test]
fn the_made_up_factory_is_in_the_wires_shape() {
    let mut factories = read("factories.json");
    without("channels", &mut factories);
    is_wire::<Vec<FactorySummary>>("factory.list", &factories);
    for file in ["acme.json", "notes-app.json"] {
        let mut factory = read(file);
        without_questions(&mut factory);
        for method in ["run.list", "approval.list", "board.list", "board.show"] {
            of_projects(&mut factory[method], "notes-app");
        }
        of_cards(&mut factory["board.show"]);
        without("channel", &mut factory["routine.list"]["routines"]);
        let answer = |method: &str| (format!("{file} {method}"), factory[method].clone());
        let check = |method, is_wire: fn(&str, &Value)| {
            let (what, value) = answer(method);
            is_wire(&what, &value);
        };
        check("bot.list", is_wire::<Vec<BotInfo>>);
        check("run.list", is_wire::<Vec<RunSummary>>);
        check("approval.list", is_wire::<Vec<ApprovalInfo>>);
        check("board.list", is_wire::<Vec<BoardSummary>>);
        check("board.show", is_wire::<Vec<BoardInfo>>);
        check("routine.list", is_wire::<RoutineList>);
        check("usage.summary", is_wire::<UsageSummary>);
        assert_eq!(factory.as_object().expect("an object").len(), 8, "{file}");
    }
}
