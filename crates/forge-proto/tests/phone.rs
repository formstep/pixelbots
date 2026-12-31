//! What the app and forged say to each other, line by line
//! (docs/spec-relay.md §5.3).
//!
//! `tests/phone/v1/` holds what a phone sends and is sent. Each file is read
//! here with today's types and written again, and the app's tests read the
//! same files, so neither side changes a line the other goes by unseen.
//! They're written by hand, and one that's there isn't edited. That forged's
//! events say what theirs do is checked where it writes them, in forged's
//! scenarios.
//!
//! A file's folder says what it is, and its name of what: a method
//! (`params`, `result`), an ask's kind (`ask`), an event's (`event`), an
//! error's code (`error`) or a notification (`delta`). After a `-` stands
//! which one it is, where there are more.

use forge_proto::{
    Answered, ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalParams,
    ApprovalResolveParams, Ask, AskEnded, AskTarget, BoardInfo, BoardParams, BoardSummary, BotInfo,
    CardDetail, CardParams, EventRecord, FactoryParams, FactorySummary, HistoryParams, MacSettings,
    MessageInfo, PingResult, PostParams, PostPreview, PostResult, ProjectInfo,
    QuestionAnswerParams, RoutineFire, RoutineHistoryParams, RoutineList, RpcError, RunChanged,
    RunDelta, RunDetail, RunListParams, RunParams, RunSummary, Standing, SubscribeParams,
    SubscribeResult, UsageLimits, UsageSummary, UsageSummaryParams, code, method, notify, phone,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// The events a phone is sent (docs/spec-relay.md §5.6), each kind forged
/// writes in those groups.
const EVENTS: &[&str] = &[
    "approval.edited",
    "approval.expired",
    "approval.requested",
    "approval.resolved",
    "approval.superseded",
    "artifact.pinned",
    "card.arrival",
    "card.changed",
    "card.copied",
    "card.copy_removed",
    "card.created",
    "card.held",
    "card.mentioned",
    "card.moved",
    "card.started",
    "channel.created",
    "factory.loaded",
    "factory.paused",
    "factory.resumed",
    "message.posted",
    "message.shared",
    "project.changed",
    "project.deleted",
    "project.made",
    "routine.fired",
    "routine.paused_all",
    "routine.resumed_all",
    "routine.switched",
    "run.cancelled",
    "run.completed",
    "run.failed",
    "run.granted",
    "run.interrupted",
    "run.queued",
    "run.running",
    "run.suspended",
    "run.tainted",
    "run.waiting",
];

/// What a permission ask may be about, each shown its own way.
const TARGETS: &[&str] = &["command", "file", "card", "comment", "move", "edit", "tool"];

/// The methods that take no params.
const BARE: &[&str] = &[
    method::PING,
    method::FACTORY_LIST,
    method::USAGE_LIMITS,
    method::SETTINGS_GET,
];

/// A fixture: `ask/permission-file` is folder `ask`, of `permission`, which
/// one `file`.
struct Fixture {
    folder: String,
    of: String,
    which: Option<String>,
    json: Value,
}

/// Every file there is, by its path without `.json`.
fn fixtures() -> BTreeMap<String, Fixture> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/phone/v1");
    let entries = |dir: &Path| {
        let read = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        read.map(|entry| entry.expect("an entry").path())
            .filter(|path| !path.ends_with(".DS_Store"))
            .collect::<Vec<_>>()
    };
    let mut found = BTreeMap::new();
    for path in entries(&root).iter().flat_map(|folder| entries(folder)) {
        let path = path.strip_prefix(&root).expect("under it").to_path_buf();
        let named = path.to_str().and_then(|path| path.strip_suffix(".json"));
        let named = named.unwrap_or_else(|| panic!("{} is no fixture", path.display()));
        let (folder, name) = named.split_once('/').expect("a folder and a file");
        let (of, which) = match name.split_once('-') {
            Some((of, which)) => (of, Some(which.to_owned())),
            None => (name, None),
        };
        let text = fs::read_to_string(root.join(&path)).expect("it's read");
        let json = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{named}: {e}"));
        let fixture = Fixture {
            folder: folder.to_owned(),
            of: of.to_owned(),
            which,
            json,
        };
        found.insert(named.to_owned(), fixture);
    }
    found
}

/// Why `kept` isn't all in `now`, by where: each of its fields has to be
/// there with the same value, and what's more in `now` may be.
fn lost(kept: &Value, now: &Value, at: &str) -> Option<String> {
    match (kept, now) {
        (Value::Object(kept), Value::Object(now)) => kept.iter().find_map(|(field, value)| {
            let at = format!("{at}.{field}");
            match now.get(field) {
                Some(now) => lost(value, now, &at),
                None => Some(format!("{at} is gone")),
            }
        }),
        (Value::Array(kept), Value::Array(now)) if kept.len() == now.len() => {
            let each = kept.iter().zip(now).enumerate();
            each.into_iter()
                .find_map(|(n, (kept, now))| lost(kept, now, &format!("{at}[{n}]")))
        }
        _ => (kept != now).then(|| format!("{at} was {kept} and is {now}")),
    }
}

/// `json` read as a `T` and written again.
fn again<T: Serialize + DeserializeOwned>(json: &Value) -> Result<Value, String> {
    let read: T = serde_json::from_value(json.clone()).map_err(|e| e.to_string())?;
    serde_json::to_value(read).map_err(|e| e.to_string())
}

/// The params of `method` read and written again.
fn params(method: &str, json: &Value) -> Result<Value, String> {
    let read = match method {
        method::HELLO => again::<phone::HelloParams>,
        method::SUBSCRIBE => again::<SubscribeParams>,
        method::BOT_LIST | method::PROJECT_LIST | method::BOARD_LIST | method::ROUTINE_LIST => {
            again::<FactoryParams>
        }
        method::FACTORY_WORK_STATE | method::FACTORY_PAUSE | method::FACTORY_RESUME => {
            again::<forge_proto::WorkParams>
        }
        method::CHANNEL_HISTORY => again::<HistoryParams>,
        method::CHANNEL_PREVIEW | method::CHANNEL_POST => again::<PostParams>,
        method::BOARD_SHOW => again::<BoardParams>,
        method::CARD_SHOW => again::<CardParams>,
        method::RUN_LIST => again::<RunListParams>,
        method::RUN_GET | method::RUN_CANCEL => again::<RunParams>,
        method::ROUTINE_HISTORY => again::<RoutineHistoryParams>,
        method::USAGE_SUMMARY => again::<UsageSummaryParams>,
        method::APPROVAL_LIST => again::<ApprovalListParams>,
        method::APPROVAL_GET => again::<ApprovalParams>,
        method::APPROVAL_RESOLVE => again::<ApprovalResolveParams>,
        method::QUESTION_ANSWER => again::<QuestionAnswerParams>,
        method::RESULT_LIST => again::<phone::ResultListParams>,
        method::RESULT_PICTURE => again::<phone::ResultPictureParams>,
        _ => return Err("no type for these params".into()),
    };
    read(json)
}

/// The result of `method` read and written again.
fn result(method: &str, json: &Value) -> Result<Value, String> {
    let read = match method {
        method::HELLO => again::<phone::HelloResult>,
        method::SUBSCRIBE => again::<SubscribeResult>,
        method::PING => again::<PingResult>,
        method::FACTORY_LIST => again::<Vec<FactorySummary>>,
        method::FACTORY_WORK_STATE | method::FACTORY_PAUSE | method::FACTORY_RESUME => {
            again::<forge_proto::WorkState>
        }
        method::BOT_LIST => again::<Vec<BotInfo>>,
        method::PROJECT_LIST => again::<Vec<ProjectInfo>>,
        method::CHANNEL_HISTORY => again::<Vec<MessageInfo>>,
        method::CHANNEL_PREVIEW => again::<PostPreview>,
        method::CHANNEL_POST => again::<PostResult>,
        method::BOARD_LIST => again::<Vec<BoardSummary>>,
        method::BOARD_SHOW => again::<BoardInfo>,
        method::CARD_SHOW => again::<CardDetail>,
        method::RUN_LIST => again::<Vec<RunSummary>>,
        method::RUN_GET => again::<RunDetail>,
        method::RUN_CANCEL => again::<RunSummary>,
        method::ROUTINE_LIST => again::<RoutineList>,
        method::ROUTINE_HISTORY => again::<Vec<RoutineFire>>,
        method::USAGE_SUMMARY => again::<UsageSummary>,
        method::USAGE_LIMITS => again::<UsageLimits>,
        method::SETTINGS_GET => again::<MacSettings>,
        method::APPROVAL_LIST => again::<Vec<phone::PhoneApproval>>,
        method::APPROVAL_GET => again::<phone::PhoneApproval>,
        method::APPROVAL_RESOLVE => again::<ApprovalInfo>,
        method::QUESTION_ANSWER => again::<Answered>,
        method::RESULT_LIST => again::<Vec<forge_proto::ResultInfo>>,
        method::RESULT_PICTURE => again::<phone::ResultPicturePiece>,
        _ => return Err("no type for this result".into()),
    };
    read(json)
}

/// Whether `id` is a UUID as a phone writes one: 36 lowercase characters.
fn is_request_id(id: &str) -> bool {
    let groups: Vec<&str> = id.split('-').collect();
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups.iter().all(|group| group.chars().all(hex))
}

/// A write's params without its `request_id`, and an answer's without what
/// it's signed with: forged takes both out before the method's own type
/// reads them (docs/spec-relay.md §5.5, §6.2).
fn of_the_method(method: &str, json: &Value) -> Result<Value, String> {
    let mut json = json.clone();
    let fields = json.as_object_mut().ok_or("params are an object")?;
    if method == method::APPROVAL_RESOLVE
        && let Some(signed) = fields.remove("signed")
    {
        let now = again::<phone::SignedAnswer>(&signed)?;
        lost(&signed, &now, "signed").map_or(Ok(()), Err)?;
    }
    let id = fields.remove("request_id");
    let id = id.as_ref().map(|id| id.as_str().is_some_and(is_request_id));
    match (phone::access(method), id) {
        (Some(phone::Access::Write), Some(true)) | (Some(phone::Access::Read), None) => Ok(json),
        (Some(phone::Access::Write), _) => Err("a write has a UUID as its request_id".into()),
        (Some(phone::Access::Read), Some(_)) => Err("only a write has a request_id".into()),
        (None, _) => Err("a phone may not call it".into()),
    }
}

/// An event read and written again, its data by the type a client reads that
/// with, if it has one.
fn event(kind: &str, json: &Value) -> Result<Value, String> {
    let read: EventRecord = serde_json::from_value(json.clone()).map_err(|e| e.to_string())?;
    if read.kind != kind {
        return Err(format!("it's of kind {}", read.kind));
    }
    match kind {
        "run.granted" => {}
        _ if kind.starts_with("run.") => {
            typed::<RunChanged>(&read.data, &["routine", "source", "via"])?;
        }
        _ if kind.starts_with("message.") => {
            typed::<MessageInfo>(&read.data, &["trust", "tainted", "via"])?;
        }
        _ if kind.starts_with("approval.") => {
            if let Some(ended) = read.data.get("ended") {
                typed::<AskEnded>(ended, &[])?;
            }
        }
        _ => {}
    }
    serde_json::to_value(read).map_err(|e| e.to_string())
}

/// Fails if a `T` loses a field of an event's `data`, but for those that
/// are `untyped`: forged sends them, and a `T` doesn't have them. That they
/// are sent is checked in forged's scenarios.
fn typed<T: Serialize + DeserializeOwned>(data: &Value, untyped: &[&str]) -> Result<(), String> {
    let mut kept = data.clone();
    let fields = kept.as_object_mut().ok_or("an event's data is an object")?;
    // A message without a limit says null here, and nothing as a `T`.
    fields.retain(|field, value| {
        let no_limit = field == "limit_resets_at_ms" && value.is_null();
        !no_limit && !untyped.contains(&field.as_str())
    });
    lost(&kept, &again::<T>(&kept)?, "data").map_or(Ok(()), Err)
}

/// The word `target` has as a file's name.
fn target(target: &AskTarget) -> &'static str {
    match target {
        AskTarget::Command { .. } => "command",
        AskTarget::File { .. } => "file",
        AskTarget::Card { .. } => "card",
        AskTarget::Comment { .. } => "comment",
        AskTarget::Move(_) => "move",
        AskTarget::Edit(_) => "edit",
        AskTarget::Tool { .. } => "tool",
    }
}

fn ask(fixture: &Fixture) -> Result<Value, String> {
    let read: ApprovalInfo =
        serde_json::from_value(fixture.json.clone()).map_err(|e| e.to_string())?;
    let kind = read.ask.kind();
    if kind.as_str() != fixture.of {
        return Err(format!("it's of kind {kind}"));
    }
    if let Ask::Permission(asked) = &read.ask
        && fixture.which.as_deref() != Some(target(&asked.target))
    {
        return Err(format!("it's about a {}", target(&asked.target)));
    }
    serde_json::to_value(read).map_err(|e| e.to_string())
}

fn error(name: &str, json: &Value) -> Result<Value, String> {
    let read: RpcError = serde_json::from_value(json.clone()).map_err(|e| e.to_string())?;
    let named = code::ALL.iter().find(|(_, code)| *code == read.code);
    if named.map(|(name, _)| name.to_lowercase()).as_deref() != Some(name) {
        return Err(format!("its code is {}", read.code));
    }
    if read.code == code::VERSION_MISMATCH {
        let data = read.data.as_ref().ok_or("it says which side to update")?;
        again::<phone::Mismatch>(data)?;
    }
    if read.code == code::FORBIDDEN
        && let Some(data) = &read.data
    {
        // All it holds, so that no more is told than why.
        let now = again::<phone::NotPaired>(data)?;
        if now != *data {
            return Err(format!("its data is {data} and is read as {now}"));
        }
    }
    serde_json::to_value(read).map_err(|e| e.to_string())
}

/// What's wrong with a fixture, if anything is.
fn problem(fixture: &Fixture) -> Option<String> {
    let (of, json) = (fixture.of.as_str(), &fixture.json);
    let mut kept = json.clone();
    let now = match fixture.folder.as_str() {
        "params" => of_the_method(of, json).and_then(|own| {
            kept = own;
            params(of, &kept)
        }),
        "result" if phone::access(of).is_none() => Err("a phone may not call it".into()),
        "result" => result(of, json),
        "ask" => ask(fixture),
        "event" if !EVENTS.contains(&of) => Err("a phone isn't sent it".into()),
        "event" => event(of, json),
        "error" => error(of, json),
        "delta" if of == notify::RUN_DELTA => again::<RunDelta>(json),
        _ => Err("no type for it".into()),
    };
    match now {
        Ok(now) => lost(&kept, &now, "it"),
        Err(why) => Some(why),
    }
}

/// The kinds of ask there are: what [`Ask`] reads, of the kinds approvals
/// have a word for.
fn kinds_of_ask() -> impl Iterator<Item = &'static str> {
    let is_one = |kind: &&str| {
        let empty = serde_json::from_value::<Ask>(json!({ "kind": kind }));
        let why = empty.expect_err("no ask is empty").to_string();
        !why.contains("unknown variant")
    };
    let kinds = ApprovalKind::ALL.iter().map(|kind| kind.as_str());
    kinds.filter(is_one)
}

/// The files there have to be.
fn wanted() -> Vec<String> {
    let mut wanted = Vec::new();
    for method in phone::READS.iter().chain(phone::WRITES) {
        wanted.push(format!("result/{method}"));
        if !BARE.contains(method) {
            wanted.push(format!("params/{method}"));
        }
    }
    let kinds = kinds_of_ask().filter(|kind| *kind != "permission");
    wanted.extend(kinds.map(|kind| format!("ask/{kind}")));
    wanted.extend(TARGETS.iter().map(|on| format!("ask/permission-{on}")));
    wanted.extend(EVENTS.iter().map(|kind| format!("event/{kind}")));
    let codes = code::ALL.iter().map(|(name, _)| name.to_lowercase());
    let codes = codes.filter(|name| name != "version_mismatch");
    wanted.extend(codes.map(|name| format!("error/{name}")));
    wanted.push("error/version_mismatch-app".into());
    wanted.push("error/version_mismatch-mac".into());
    let not_paired = ["bad_code", "refused", "not_confirmed"];
    wanted.extend(not_paired.map(|why| format!("error/forbidden-{why}")));
    wanted.push(format!("delta/{}", notify::RUN_DELTA));
    wanted
}

#[test]
fn every_fixture_reads_with_todays_types_and_is_written_the_same() {
    let wrong: Vec<String> = fixtures()
        .iter()
        .filter_map(|(name, fixture)| Some(format!("{name}: {}", problem(fixture)?)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn all_that_a_phone_may_send_and_is_sent_has_a_fixture() {
    let found = fixtures();
    let wanted = wanted();
    let missing = wanted.iter().filter(|name| !found.contains_key(*name));
    let missing: Vec<&String> = missing.collect();
    assert!(missing.is_empty(), "no fixture for {missing:?}");
    assert!(wanted.len() > 100, "the walk is over all of them");
}

/// What `json` says stands how, wherever in it.
fn standings<'a>(json: &'a Value, found: &mut BTreeSet<&'a str>) {
    match json {
        Value::Object(fields) => {
            found.extend(fields.get("standing").and_then(Value::as_str));
            fields.values().for_each(|value| standings(value, found));
        }
        Value::Array(all) => all.iter().for_each(|value| standings(value, found)),
        _ => {}
    }
}

/// The app has words of its own for each, so its tests have to meet each.
#[test]
fn each_way_things_stand_is_in_a_result() {
    let all = fixtures();
    let mut found = BTreeSet::new();
    let results = all.values().filter(|fixture| fixture.folder == "result");
    results.for_each(|fixture| standings(&fixture.json, &mut found));
    let each: BTreeSet<&str> = Standing::ALL.iter().map(|it| it.as_str()).collect();
    assert_eq!(found, each);
}

/// The check itself: a field that's gone, renamed or of another value is
/// seen wherever it stands, and one that's new passes.
#[test]
fn a_field_that_is_lost_is_seen() {
    let kept = json!({ "a": 1, "in": [{ "b": null }, { "c": "x" }] });
    assert_eq!(lost(&kept, &kept, "it"), None);
    let more = json!({ "a": 1, "in": [{ "b": null, "d": 2 }, { "c": "x" }], "e": 3 });
    assert_eq!(lost(&kept, &more, "it"), None);
    for (now, why) in [
        (
            json!({ "in": [{ "b": null }, { "c": "x" }] }),
            "it.a is gone",
        ),
        (
            json!({ "a": 1, "in": [{}, { "c": "x" }] }),
            "it.in[0].b is gone",
        ),
        (
            json!({ "a": 1, "in": [{ "b": null }, { "c": "y" }] }),
            "it.in[1].c was \"x\" and is \"y\"",
        ),
        (
            json!({ "a": 1, "in": [{ "b": null }] }),
            "it.in was [{\"b\":null},{\"c\":\"x\"}] and is [{\"b\":null}]",
        ),
    ] {
        assert_eq!(lost(&kept, &now, "it").as_deref(), Some(why));
    }
}

/// An event's data is read by a client's type, and a field that type has no
/// more is seen in it.
#[test]
fn a_field_of_an_event_that_its_type_loses_is_seen() {
    let all = fixtures();
    for (name, gone) in [("run.waiting", "card"), ("message.posted-ask", "approval")] {
        let fixture = &all[&format!("event/{name}")];
        assert_eq!(event(&fixture.of, &fixture.json).err(), None, "{name}");
        // As if the type now called it something else.
        let mut json = fixture.json.clone();
        let data = json["data"].as_object_mut().expect("an object");
        let value = data.remove(gone).expect("it's there");
        data.insert(format!("{gone}_before"), value);
        let why = event(&fixture.of, &json).expect_err(name);
        assert_eq!(why, format!("data.{gone}_before is gone"));
    }
}

/// What isn't a phone's is refused as a fixture too.
#[test]
fn a_file_without_a_type_or_of_another_kind_is_seen() {
    let of = |folder: &str, of: &str, json: Value| {
        let fixture = Fixture {
            folder: folder.into(),
            of: of.into(),
            which: None,
            json,
        };
        problem(&fixture)
    };
    let cancel = |id: &str| json!({ "run": 1, "request_id": id });
    let good = "0193e0c2-7d4b-7a10-9c3e-5b1f0a6d2e77";
    assert_eq!(of("params", method::RUN_CANCEL, cancel(good)), None);
    for (folder, name, json) in [
        ("params", method::RUN_CANCEL, json!({ "run": 1 })),
        ("params", method::RUN_CANCEL, cancel(&good.to_uppercase())),
        ("params", method::RUN_CANCEL, cancel(&good.replace('-', ""))),
        ("params", method::RUN_GET, cancel(good)),
        ("params", method::CARD_MOVE, json!({ "number": 1 })),
        (
            "result",
            method::SETTINGS_SET,
            json!({ "go_on_after_limit": true }),
        ),
        (
            "params",
            method::APPROVAL_RESOLVE,
            json!({ "id": 1, "answer": "once", "request_id": good, "signed": { "shown": "ab" } }),
        ),
        (
            "params",
            method::QUESTION_ANSWER,
            json!({ "id": 1, "choice": 1, "request_id": good, "signed": {} }),
        ),
        ("event", "memory.saved", json!({})),
        ("error", "conflict", json!({ "code": 2, "message": "no" })),
        (
            "error",
            "version_mismatch",
            json!({ "code": 1, "message": "no" }),
        ),
        (
            "error",
            "forbidden",
            json!({ "code": 7, "message": "no", "data": { "why": "late" } }),
        ),
        (
            "error",
            "forbidden",
            json!({ "code": 7, "message": "no", "data": { "why": "bad_code", "was": "wrong" } }),
        ),
        ("event", "project.linked", json!({})),
        ("knowledge", "read", json!({})),
    ] {
        assert!(of(folder, name, json).is_some(), "{folder}/{name}");
    }
}
