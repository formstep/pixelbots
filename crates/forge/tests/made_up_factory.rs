//! The iPhone app's made-up factory is written by hand in the wire's shape
//! (docs/spec-ios.md §14). This reads each of its answers into
//! `forge-proto`'s type and back, so it holds what forged would send.

use forge_proto::phone::PhoneApproval;
use forge_proto::{
    ALL, BoardInfo, BoardSummary, BotInfo, CardDetail, FactorySummary, MacSettings, MessageInfo,
    ProjectInfo, ResultInfo, RoutineFire, RoutineList, RunSummary, StepInfo, UsageLimits,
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

#[test]
fn the_made_up_factory_is_in_the_wires_shape() {
    is_wire::<Vec<FactorySummary>>("factory.list", &read("factories.json"));
    // The whole Mac's, and no factory's.
    let mac = read("limits.json");
    is_wire::<UsageLimits>("usage.limits", &mac["usage.limits"]);
    is_wire::<MacSettings>("settings.get", &mac["settings.get"]);
    // Only the Mac app's.
    let desk = read("acme-desk.json");
    is_wire::<Vec<ResultInfo>>("result.list", &desk["results"]);
    for file in ["acme.json", "notes-app.json"] {
        let mut factory = read(file);
        // The app makes each project's board out of this one.
        factory["board.show"]["project"] = json!(ALL);
        let check = |method: &str, is_wire: fn(&str, &Value)| {
            is_wire(&format!("{file} {method}"), &factory[method]);
        };
        check("bot.list", is_wire::<Vec<BotInfo>>);
        check("project.list", is_wire::<Vec<ProjectInfo>>);
        check("run.list", is_wire::<Vec<RunSummary>>);
        // As a phone is sent them: with what its answer signs.
        check("approval.list", is_wire::<Vec<PhoneApproval>>);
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
        // A routine's history is asked for by itself, too.
        if let Some(fires) = factory.get("routine.history") {
            answers += 1;
            let listed = factory["routine.list"]["routines"].as_array();
            let listed = listed.expect("routines");
            for (routine, fires) in fires.as_object().expect("routines") {
                is_wire::<Vec<RoutineFire>>(&format!("{file} routine {routine}"), fires);
                assert!(listed.iter().any(|r| r["name"] == **routine), "{routine}");
            }
        }
        // The app makes each card's page out of its board, with what the file
        // says otherwise of a few.
        if let Some(said) = factory.get("card.show") {
            answers += 1;
            let cards = factory["board.show"]["cards"].as_array().expect("cards");
            for (number, its) in said.as_object().expect("cards") {
                let what = format!("{file} card {number}");
                let numbered: u64 = number.parse().expect("a card's number");
                let card = cards.iter().find(|c| c["number"] == numbered);
                let card = card.unwrap_or_else(|| panic!("{what} is on no board"));
                let mut page = json!({
                    "card": card, "description_by": card["created_by"], "tainted": false,
                    "columns": [], "activity": [], "works": null,
                });
                for (field, value) in its.as_object().expect("fields") {
                    // Only a newer Mac knows a person: the app says "someone".
                    if field == "description_by" && value.get("person").is_some() {
                        continue;
                    }
                    page[field] = value.clone();
                }
                is_wire::<CardDetail>(&what, &page);
            }
        }
        assert_eq!(
            factory.as_object().expect("an object").len(),
            answers,
            "{file}"
        );
    }
}
