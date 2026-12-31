//! The events forged writes, against what the iPhone app is told they hold:
//! `crates/forge-proto/tests/phone/v1/event/` (docs/spec-relay.md §5.3).
//! Their data has no type for most kinds, so only what forged writes shows
//! that a fixture is right.

use forge_proto::EventRecord;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::mem::discriminant;
use std::path::Path;
use std::sync::LazyLock;

/// The groups a phone is sent (docs/spec-relay.md §5.6), and the kinds that
/// are sent of others.
const GROUPS: &[&str] = &[
    "message.",
    "run.",
    "approval.",
    "card.",
    "channel.",
    "routine.",
    "artifact.",
    "factory.loaded",
    "project.made",
    "project.changed",
    "project.deleted",
];

/// The data of each kind's fixtures.
static FIXTURES: LazyLock<BTreeMap<String, Vec<Map<String, Value>>>> = LazyLock::new(|| {
    let events = Path::new(env!("CARGO_MANIFEST_DIR")).join("../forge-proto/tests/phone/v1/event");
    let mut by_kind = BTreeMap::<_, Vec<_>>::new();
    for file in fs::read_dir(events).expect("the fixtures") {
        let text = fs::read_to_string(file.expect("a file").path()).expect("it's read");
        let event: EventRecord = serde_json::from_str(&text).expect("an event");
        let Value::Object(data) = event.data else {
            panic!("{}'s data is no object", event.kind);
        };
        by_kind.entry(event.kind).or_default().push(data);
    }
    by_kind
});

/// Whether a phone is sent events of this kind.
pub fn is_for_a_phone(kind: &str) -> bool {
    GROUPS.iter().any(|group| kind.starts_with(group))
}

/// Fails if a phone is sent `event` and the fixtures of its kind don't say
/// so: a phone would read past a field, or wait for one that never comes.
pub fn is_as_recorded(event: &EventRecord) {
    if !is_for_a_phone(&event.kind) {
        return;
    }
    let kind = &event.kind;
    let recorded = FIXTURES.get(kind);
    let recorded = recorded.unwrap_or_else(|| panic!("no fixture for a phone of {kind}"));
    let data = event.data.as_object().expect("an object");
    if let Some(why) = unlike(data, recorded) {
        panic!("{kind} {why}: {}", event.data);
    }
}

/// What of `data` isn't as `recorded`, if anything is. One fixture has to
/// have the same fields, no more and no fewer. What a field holds, null
/// too, has to be in some fixture of the kind: which fields are null
/// together says nothing to a phone, so not each such set has its own.
fn unlike(data: &Map<String, Value>, recorded: &[Map<String, Value>]) -> Option<String> {
    let same_fields = |kept: &Map<String, Value>| {
        kept.len() == data.len() && data.keys().all(|field| kept.contains_key(field))
    };
    if !recorded.iter().any(same_fields) {
        return Some("has the fields of no fixture for a phone".into());
    }
    data.iter().find_map(|(field, value)| {
        let mut kept = recorded.iter().filter_map(|data| data.get(field));
        let known = kept.any(|kept| discriminant(kept) == discriminant(value));
        (!known).then(|| format!("has a {field} like that in no fixture for a phone"))
    })
}

/// The check itself, on an event of a card or a routine, one of which says
/// why.
#[test]
fn an_event_unlike_every_fixture_is_seen() {
    let data = |json: &Value| json.as_object().expect("an object").clone();
    let recorded = [
        data(&json!({ "run": 1, "card": 80, "routine": null })),
        data(&json!({ "run": 1, "card": null, "routine": "nightly", "why": "x" })),
    ];
    for same in [
        json!({ "run": 2, "card": 81, "routine": null }),
        json!({ "run": 2, "card": null, "routine": null }),
        json!({ "run": 2, "card": 81, "routine": "nightly", "why": "y" }),
    ] {
        assert_eq!(unlike(&data(&same), &recorded), None, "{same}");
    }
    let fields = "has the fields of no fixture for a phone";
    for (other, why) in [
        (json!({ "run": 2, "routine": null }), fields),
        (json!({ "run": 2, "card": 81, "why": "y" }), fields),
        (
            json!({ "run": 2, "card": 81, "routine": null, "bot": "qa" }),
            fields,
        ),
        (
            json!({ "run": 2, "card": "81", "routine": null }),
            "has a card like that in no fixture for a phone",
        ),
        (
            json!({ "run": null, "card": 81, "routine": null }),
            "has a run like that in no fixture for a phone",
        ),
    ] {
        let seen = unlike(&data(&other), &recorded);
        assert_eq!(seen.as_deref(), Some(why), "{other}");
    }
}
