//! The events forged writes, against what the iPhone app is told they hold:
//! `crates/forge-proto/tests/phone/v1/event/` (docs/spec-relay.md §5.3).
//! Their data has no type for most kinds, so only what forged writes shows
//! that a fixture is right.

use forge_proto::EventRecord;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::mem::discriminant;
use std::path::Path;
use std::sync::LazyLock;

/// The groups a phone is sent (docs/spec-relay.md §5.6).
const GROUPS: &[&str] = &[
    "message.",
    "run.",
    "approval.",
    "card.",
    "channel.",
    "routine.",
    "artifact.",
    "factory.loaded",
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

/// Fails if a phone is sent `event` and no fixture of its kind says so, or
/// one of its fields: a phone would read past it.
pub fn is_as_recorded(event: &EventRecord) {
    if !GROUPS.iter().any(|group| event.kind.starts_with(group)) {
        return;
    }
    let kind = &event.kind;
    let recorded = FIXTURES.get(kind);
    let recorded = recorded.unwrap_or_else(|| panic!("no fixture for a phone of {kind}"));
    let fields = event.data.as_object().expect("an object");
    for (field, value) in fields {
        let mut kept = recorded.iter().filter_map(|data| data.get(field));
        let alike = |kept: &Value| {
            kept.is_null() || value.is_null() || discriminant(kept) == discriminant(value)
        };
        assert!(
            kept.any(alike),
            "{kind} says {field}: {value}, which no fixture for a phone does"
        );
    }
}
