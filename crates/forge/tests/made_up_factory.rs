//! The iPhone app's made-up factory is written by hand in the wire's shape
//! (docs/spec-ios.md §14). This reads each of its answers into
//! `forge-proto`'s type and back, so it holds what forged would send.

use forge_proto::{
    ALL, ApprovalInfo, BoardInfo, BoardSummary, BotInfo, FactorySummary, MessageInfo, ProjectInfo,
    RoutineList, RunSummary, StepInfo, UsageSummary,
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
    let cards = factory["board.show"]["cards"].as_array_mut();
    for card in cards.expect("cards") {
        if card["run"].is_object() {
            you(&mut card["run"]);
        }
    }
    let asks = factory["approval.list"].as_array_mut().expect("asks");
    asks.retain(|ask| ask["ask"]["kind"] != "question");
}

/// How a run, a bot and a card stands came after the app's factory was
/// written, and the app doesn't read it yet (card #180). Until it does, each
/// has one here that no test reads.
fn with_standings(factory: &mut Value) {
    let of_a_run = |run: &mut Value| {
        if run.is_object() {
            run["standing"] = json!("working");
        }
    };
    for run in factory["run.list"].as_array_mut().expect("runs") {
        of_a_run(run);
    }
    for bot in factory["bot.list"].as_array_mut().expect("bots") {
        bot["standing"] = Value::Null;
    }
    let cards = factory["board.show"]["cards"].as_array_mut();
    for card in cards.expect("cards") {
        card["standing"] = Value::Null;
        of_a_run(&mut card["run"]);
        of_a_run(&mut card["workflow_run"]);
    }
}

#[test]
fn the_made_up_factory_is_in_the_wires_shape() {
    is_wire::<Vec<FactorySummary>>("factory.list", &read("factories.json"));
    for file in ["acme.json", "notes-app.json"] {
        let mut factory = read(file);
        without_questions(&mut factory);
        with_standings(&mut factory);
        // The app makes each project's board out of this one.
        factory["board.show"]["project"] = json!(ALL);
        let check = |method: &str, is_wire: fn(&str, &Value)| {
            is_wire(&format!("{file} {method}"), &factory[method]);
        };
        check("bot.list", is_wire::<Vec<BotInfo>>);
        check("project.list", is_wire::<Vec<ProjectInfo>>);
        check("run.list", is_wire::<Vec<RunSummary>>);
        check("approval.list", is_wire::<Vec<ApprovalInfo>>);
        check("board.list", is_wire::<Vec<BoardSummary>>);
        check("board.show", is_wire::<BoardInfo>);
        check("routine.list", is_wire::<RoutineList>);
        check("usage.summary", is_wire::<UsageSummary>);
        // The app asks for one chat at a time; the file has them by name.
        let chats = factory["channel.history"].as_object().expect("chats");
        for (channel, messages) in chats {
            is_wire::<Vec<MessageInfo>>(&format!("{file} {channel}"), messages);
            let messages = messages.as_array().expect("messages");
            assert!(messages.iter().all(|m| m["channel"] == **channel));
        }
        let mut answers = 9;
        // A run is asked for by itself, and only one with steps has its own.
        if let Some(runs) = factory.get("run.get") {
            answers += 1;
            let listed = factory["run.list"].as_array().expect("runs");
            for (run, steps) in runs.as_object().expect("runs") {
                is_wire::<Vec<StepInfo>>(&format!("{file} run {run}"), steps);
                let number: u64 = run.parse().expect("a run's number");
                assert!(listed.iter().any(|r| r["number"] == number), "{run}");
            }
        }
        assert_eq!(
            factory.as_object().expect("an object").len(),
            answers,
            "{file}"
        );
    }
}
