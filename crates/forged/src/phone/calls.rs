//! The phone gate (docs/spec-relay.md §5.3 to §5.6).
//!
//! This owns no transport or daemon access. `serving` asks it for each line
//! before anything is done, and marks a hello answered only once its
//! successful reply is queued. Pairing hellos never open calls; the pairing
//! credentials are `pairing`'s, and other methods' params the handlers',
//! but for a write's `request_id`.

use super::writes::Write;
use forge_proto::{Request, RpcError, code, method, phone};

/// A hello checked for this phone surface, not an authenticated phone.
#[derive(Debug)]
pub(super) struct Hello(phone::HelloParams);

impl Hello {
    fn read(params: &serde_json::Value) -> Result<Self, RpcError> {
        // Inspect this before deserializing: HelloParams deliberately has
        // no bot token, so serde would otherwise ignore the field.
        if params.get("session").is_some() {
            return Err(RpcError::new(
                code::FORBIDDEN,
                "a phone can't be a bot's session",
            ));
        }
        if !params.is_object() {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "a phone hello's params must be an object",
            ));
        }
        if params.get("request_id").is_some() {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "only a write has a request_id",
            ));
        }
        if params.get("protocol").is_some() {
            return Err(RpcError::new(
                code::INVALID_PARAMS,
                "a phone hello uses phone, not protocol",
            ));
        }
        let params: phone::HelloParams = serde_json::from_value(params.clone())
            .map_err(|e| RpcError::new(code::INVALID_PARAMS, format!("invalid params: {e}")))?;
        let (update, message) = if params.phone < phone::MIN_PHONE_VERSION {
            (
                phone::Update::App,
                "this app is too old for the Forge on your Mac; update the app",
            )
        } else if params.phone > phone::PHONE_VERSION {
            (
                phone::Update::Mac,
                "the Forge on your Mac is older than this app; update Forge on the Mac",
            )
        } else {
            return Ok(Self(params));
        };
        Err(
            RpcError::new(code::VERSION_MISMATCH, message).with_data(phone::Mismatch {
                update,
                phone: phone::PHONE_VERSION,
                min_phone: phone::MIN_PHONE_VERSION,
            }),
        )
    }

    pub(super) fn params(&self) -> &phone::HelloParams {
        &self.0
    }

    fn is_pairing(&self) -> bool {
        self.0.pair.is_some()
    }
}

/// Only a checked hello, a listed read or a listed write with its id goes
/// any further.
#[derive(Debug)]
pub(super) enum Call<'a> {
    Hello(Hello),
    Read(&'a Request),
    Write(Write),
}

/// The door a channel came in by, as the relay's `open` and the key proved
/// in the handshake say, never as the hello's untrusted params do.
#[derive(Debug, Clone, Copy)]
pub(super) enum Door {
    /// A paired phone's own.
    Regular,
    /// The one open while a pairing waits.
    Pairing,
}

/// The two doors share no state, so nothing leads from pairing to reads.
#[derive(Debug)]
enum State {
    /// A paired phone that hasn't had its hello answered.
    AwaitingHello,
    Reading,
    /// A pairing channel that hasn't sent its one line.
    AwaitingPairing,
    /// Its line came: whatever the answer is, there's no second (§4.5).
    PairingUsed,
}

#[derive(Debug)]
pub(super) struct Session {
    state: State,
}

impl Session {
    pub(super) fn new(door: Door) -> Self {
        let state = match door {
            Door::Regular => State::AwaitingHello,
            Door::Pairing => State::AwaitingPairing,
        };
        Self { state }
    }

    /// What `req` asks for, if this channel may ask it now. After a refusal
    /// on the pairing door the server must end the channel and its pairing.
    pub(super) fn check<'a>(&mut self, req: &'a Request) -> Result<Call<'a>, RpcError> {
        match self.state {
            State::AwaitingHello => first_line(Door::Regular, req),
            State::AwaitingPairing => {
                self.state = State::PairingUsed;
                first_line(Door::Pairing, req)
            }
            State::PairingUsed => Err(RpcError::new(
                code::FORBIDDEN,
                "a pairing channel can't make calls after its hello",
            )),
            State::Reading if req.method == method::HELLO => first_line(Door::Regular, req),
            State::Reading => listed(req),
        }
    }

    /// Whether its hello was answered.
    pub(super) fn is_reading(&self) -> bool {
        matches!(self.state, State::Reading)
    }

    /// The successful answer to `hello` is queued. Only a regular hello, on
    /// a paired phone's channel, opens reads.
    pub(super) fn hello_answered(&mut self, hello: &Hello) {
        if matches!(self.state, State::AwaitingHello) && !hello.is_pairing() {
            self.state = State::Reading;
        }
    }
}

/// A hello of the kind this door takes, and no other line.
fn first_line(door: Door, req: &Request) -> Result<Call<'_>, RpcError> {
    if req.method != method::HELLO {
        return Err(RpcError::new(
            code::HELLO_REQUIRED,
            "say session.hello first",
        ));
    }
    let hello = Hello::read(&req.params)?;
    match (door, hello.is_pairing()) {
        (Door::Regular, false) | (Door::Pairing, true) => Ok(Call::Hello(hello)),
        (Door::Pairing, false) => Err(RpcError::new(
            code::FORBIDDEN,
            "a pairing door takes only a pairing hello",
        )),
        (Door::Regular, true) => Err(RpcError::new(
            code::FORBIDDEN,
            "a paired phone can't send a pairing hello",
        )),
    }
}

fn listed(req: &Request) -> Result<Call<'_>, RpcError> {
    match phone::access(&req.method) {
        Some(phone::Access::Read) => Ok(Call::Read(req)),
        Some(phone::Access::Write) => Write::read(req).map(Call::Write),
        None => Err(RpcError::new(
            code::FORBIDDEN,
            format!("a phone can't call `{}`", req.method),
        )),
    }
}

/// Whether a phone is sent events of this `kind`. It's asked where the log
/// is read, so for those that were missed as for those that come.
pub(super) fn event(kind: &str) -> bool {
    // Of projects these three alone: an old log has others, some with a
    // folder's path.
    [
        "factory.loaded",
        "factory.paused",
        "factory.resumed",
        "project.made",
        "project.changed",
        "project.deleted",
    ]
    .contains(&kind)
        || [
            "message.",
            "run.",
            "approval.",
            "card.",
            "channel.",
            "routine.",
            "artifact.",
        ]
        .iter()
        .any(|prefix| kind.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::workflow::{AttemptStatus, WorkflowStatus};
    use serde_json::{Value, json};

    fn hello() -> Request {
        Request::new(
            1,
            method::HELLO,
            json!({"client": "forge-ios/test", "phone": 1}),
        )
    }

    fn pairing_hello() -> Request {
        let params: Value = serde_json::from_str(include_str!(
            "../../../forge-proto/tests/phone/v1/params/session.hello-pairing.json"
        ))
        .unwrap();
        Request::new(1, method::HELLO, params)
    }

    #[test]
    fn a_pairing_door_refuses_a_missing_or_null_pair() {
        for pair in [None, Some(Value::Null)] {
            let mut session = Session::new(Door::Pairing);
            let mut req = hello();
            if let Some(pair) = pair {
                req.params["pair"] = pair;
            }
            let error = session.check(&req).unwrap_err();
            assert_eq!(error.code, code::FORBIDDEN);
            assert_eq!(error.message, "a pairing door takes only a pairing hello");
        }
    }

    #[test]
    fn a_regular_door_refuses_a_pairing_hello_and_stays_closed() {
        let mut session = Session::new(Door::Regular);
        let error = session.check(&pairing_hello()).unwrap_err();
        assert_eq!(error.code, code::FORBIDDEN);
        assert_eq!(error.message, "a paired phone can't send a pairing hello");
        let error = session.check(&history()).unwrap_err();
        assert_eq!(error.code, code::HELLO_REQUIRED);
    }

    #[test]
    fn a_pairing_door_refuses_every_second_line_while_confirmation_is_pending() {
        for req in [hello(), pairing_hello(), history()] {
            let mut session = Session::new(Door::Pairing);
            assert!(matches!(
                session.check(&pairing_hello()),
                Ok(Call::Hello(_))
            ));
            let error = session.check(&req).unwrap_err();
            assert_eq!(error.code, code::FORBIDDEN, "{req:?}");
        }
    }

    /// One try, whatever came of it: guessing on isn't possible.
    #[test]
    fn a_refused_first_line_uses_up_the_pairing_door() {
        let mut old = pairing_hello();
        old.params["phone"] = json!(phone::MIN_PHONE_VERSION - 1);
        let mut a_bots = pairing_hello();
        a_bots.params["session"] = json!("synthetic-token");
        let malformed = Request::new(1, method::HELLO, Value::Null);
        for first in [history(), hello(), malformed, old, a_bots] {
            let mut session = Session::new(Door::Pairing);
            session.check(&first).unwrap_err();
            let error = session.check(&pairing_hello()).unwrap_err();
            assert_eq!(error.code, code::FORBIDDEN, "{first:?}");
        }
    }

    #[test]
    fn a_hello_checked_on_another_channel_opens_no_reads_on_a_pairing_door() {
        let mut regular = Session::new(Door::Regular);
        let Call::Hello(regular) = regular.check(&hello()).unwrap() else {
            panic!("the regular hello must be checked");
        };
        for used in [false, true] {
            let mut session = Session::new(Door::Pairing);
            if used {
                session.check(&pairing_hello()).unwrap();
            }
            session.hello_answered(&regular);
            session.check(&history()).unwrap_err();
        }
    }

    #[test]
    fn a_pairing_hello_opens_no_reads_on_a_paired_phones_channel() {
        let mut pairing = Session::new(Door::Pairing);
        let Call::Hello(pairing) = pairing.check(&pairing_hello()).unwrap() else {
            panic!("the pairing hello must be checked");
        };
        let mut session = Session::new(Door::Regular);
        session.hello_answered(&pairing);
        let error = session.check(&history()).unwrap_err();
        assert_eq!(error.code, code::HELLO_REQUIRED);
    }

    fn history() -> Request {
        Request::new(2, method::CHANNEL_HISTORY, json!({}))
    }

    fn reading() -> Session {
        let mut session = Session::new(Door::Regular);
        let Call::Hello(hello) = session.check(&hello()).unwrap() else {
            panic!("hello must be checked before it can be answered");
        };
        session.hello_answered(&hello);
        session
    }

    #[test]
    fn every_method_but_hello_requires_an_answered_hello() {
        let mut session = Session::new(Door::Regular);
        for name in method::ALL
            .iter()
            .copied()
            .filter(|name| *name != method::HELLO)
            .chain(["future.read", "phone.pair.start", "phone.remove"])
        {
            let error = session
                .check(&Request::new(2, name, json!({})))
                .unwrap_err();
            assert_eq!(error.code, code::HELLO_REQUIRED, "{name}");
            assert_eq!(error.message, "say session.hello first", "{name}");
        }
    }

    #[test]
    fn a_checked_hello_does_not_open_reads_until_its_answer_is_queued() {
        let mut session = Session::new(Door::Regular);
        let Call::Hello(hello) = session.check(&hello()).unwrap() else {
            panic!("hello is not an ordinary read");
        };
        assert_eq!(hello.params().phone, phone::PHONE_VERSION);
        let req = Request::new(2, method::CHANNEL_HISTORY, json!({}));
        assert_eq!(session.check(&req).unwrap_err().code, code::HELLO_REQUIRED);
        session.hello_answered(&hello);
        let Call::Read(checked) = session.check(&req).unwrap() else {
            panic!("a listed read must reach the server after the hello");
        };
        assert_eq!(checked, &req);
    }

    #[test]
    fn an_answered_pairing_hello_never_opens_reads() {
        let mut session = Session::new(Door::Pairing);
        let Call::Hello(hello) = session.check(&pairing_hello()).unwrap() else {
            panic!("the reviewed pairing fixture must be checked as a hello");
        };
        session.hello_answered(&hello);
        for name in phone::READS
            .iter()
            .copied()
            .filter(|name| *name != method::HELLO)
        {
            let req = Request::new(2, name, json!({}));
            assert_eq!(
                session.check(&req).unwrap_err().code,
                code::FORBIDDEN,
                "{name}"
            );
        }
    }

    #[test]
    fn a_pairing_channel_cannot_restart_with_a_regular_hello() {
        let mut session = Session::new(Door::Pairing);
        let Call::Hello(pairing) = session.check(&pairing_hello()).unwrap() else {
            panic!("the reviewed pairing fixture must be checked as a hello");
        };
        session.hello_answered(&pairing);
        assert_eq!(session.check(&hello()).unwrap_err().code, code::FORBIDDEN);
    }

    #[test]
    fn an_earlier_checked_hello_cannot_reopen_an_answered_pairing_session() {
        let mut session = Session::new(Door::Regular);
        let Call::Hello(regular) = session.check(&hello()).unwrap() else {
            panic!("the regular hello must be checked");
        };
        // The authenticated doors now prevent both kinds on one session.
        // Still prove that even a foreign checked hello cannot reopen it.
        let mut session = Session::new(Door::Pairing);
        let Call::Hello(pairing) = session.check(&pairing_hello()).unwrap() else {
            panic!("the pairing hello must be checked");
        };
        session.hello_answered(&pairing);
        session.hello_answered(&regular);
        let req = Request::new(2, method::CHANNEL_HISTORY, json!({}));
        assert_eq!(session.check(&req).unwrap_err().code, code::FORBIDDEN);
    }

    #[test]
    fn every_listed_read_reaches_the_server_after_hello() {
        let mut session = reading();
        for name in phone::READS
            .iter()
            .copied()
            .filter(|name| *name != method::HELLO)
        {
            let req = Request::new(2, name, json!({}));
            assert!(matches!(session.check(&req), Ok(Call::Read(_))), "{name}");
        }
    }

    /// The list has the hello, but it's never answered as a read is.
    #[test]
    fn a_second_hello_is_checked_as_the_first() {
        let mut a_bots = hello();
        a_bots.params["session"] = json!("synthetic-token");
        let mut old = hello();
        old.params["phone"] = json!(phone::MIN_PHONE_VERSION - 1);
        for (second, refusal) in [
            (a_bots, code::FORBIDDEN),
            (pairing_hello(), code::FORBIDDEN),
            (old, code::VERSION_MISMATCH),
        ] {
            let error = reading().check(&second).unwrap_err();
            assert_eq!(error.code, refusal, "{second:?}");
        }
    }

    #[test]
    fn every_method_outside_the_list_is_forbidden_after_hello() {
        let mut session = reading();
        for name in method::ALL
            .iter()
            .copied()
            .filter(|name| phone::access(name).is_none())
        {
            let error = session
                .check(&Request::new(2, name, json!({})))
                .unwrap_err();
            assert_eq!(error.code, code::FORBIDDEN, "{name}");
            assert_eq!(error.message, format!("a phone can't call `{name}`"));
        }
    }

    const REQUEST: &str = "00000000-0000-4000-8000-00000000000a";

    /// Its id is taken out: the handlers' types would refuse it.
    #[test]
    fn a_listed_write_with_its_id_reaches_the_server_after_hello() {
        let mut session = reading();
        for name in phone::WRITES {
            let req = Request::new(2, *name, json!({"request_id": REQUEST, "run": 1}));
            let Call::Write(write) = session.check(&req).unwrap() else {
                panic!("{name} is a write");
            };
            assert_eq!(write.request_id, REQUEST);
            assert_eq!(write.req, Request::new(2, *name, json!({"run": 1})));
        }
    }

    #[test]
    fn a_write_without_a_uuid_as_its_id_is_refused() {
        let mut session = reading();
        let upper = REQUEST.to_uppercase();
        let bare = REQUEST.replace('-', "");
        let braces = format!("{{{REQUEST}}}");
        let urn = format!("urn:uuid:{REQUEST}");
        let spaced = format!("{REQUEST} ");
        for name in phone::WRITES {
            let ids = [&upper, &bare, &braces, &urn, &spaced].map(|id| json!(id));
            let others = [json!(""), json!("1"), json!(1), json!([REQUEST]), json!({})];
            let none = [Value::Null, json!([]), json!(REQUEST), json!({})];
            let named = ids.into_iter().chain(others).chain([Value::Null]);
            let params = named.map(|id| json!({ "request_id": id, "run": 1 }));
            for params in params.chain(none) {
                let req = Request::new(2, *name, params);
                let error = session.check(&req).unwrap_err();
                assert_eq!(error.code, code::INVALID_PARAMS, "{req:?}");
                assert_eq!(error.message, "a phone's write needs a request_id");
            }
        }
    }

    /// Before its hello was answered, and on a pairing's door.
    #[test]
    fn a_write_with_its_id_opens_no_door() {
        for name in phone::WRITES {
            let req = Request::new(2, *name, json!({ "request_id": REQUEST }));
            for door in [Door::Regular, Door::Pairing] {
                let error = Session::new(door).check(&req).unwrap_err();
                assert_eq!(error.code, code::HELLO_REQUIRED, "{name}");
            }
        }
    }

    #[test]
    fn unknown_names_and_near_misses_are_not_reads() {
        let mut session = reading();
        for name in [
            "",
            "future.read",
            "run.*",
            "Run.List",
            " run.list",
            "run.list ",
            "run.list\0",
            "session.unsubscribe",
            "card.comment",
            "phone.pair.start",
            "phone.remove",
            "phone.push",
            "tool.list",
            "tool.call",
            "read_card_comments",
        ] {
            let error = session
                .check(&Request::new(2, name, json!({})))
                .unwrap_err();
            assert_eq!(error.code, code::FORBIDDEN, "{name:?}");
        }
    }

    #[test]
    fn a_phone_cannot_name_a_bots_session_even_with_invalid_other_params() {
        let mut session = Session::new(Door::Regular);
        for value in [
            json!("synthetic-token"),
            Value::Null,
            json!(false),
            json!({}),
        ] {
            for params in [
                json!({"client": "forge-ios/test", "phone": 1, "session": value}),
                json!({"session": value, "phone": "bad"}),
                json!({"session": value, "protocol": 1, "request_id": null}),
            ] {
                let req = Request::new(1, method::HELLO, params);
                let error = session.check(&req).unwrap_err();
                assert_eq!(error.code, code::FORBIDDEN);
                assert_eq!(error.message, "a phone can't be a bot's session");
            }
        }
    }

    #[test]
    fn a_phone_hello_has_no_mac_protocol() {
        let mut req = hello();
        req.params["protocol"] = json!(forge_proto::PROTOCOL_VERSION);
        assert_eq!(
            Session::new(Door::Regular).check(&req).unwrap_err().code,
            code::INVALID_PARAMS
        );
    }

    #[test]
    fn malformed_hello_params_do_not_open_the_gate() {
        let mut session = Session::new(Door::Regular);
        for params in [
            Value::Null,
            json!([]),
            json!({}),
            json!({"phone": 1}),
            json!({"client": "forge-ios/test"}),
            json!({"client": false, "phone": 1}),
            json!({"client": "forge-ios/test", "phone": -1}),
            json!({"client": "forge-ios/test", "phone": "1"}),
            json!({"client": "forge-ios/test", "phone": 1, "pair": {}}),
        ] {
            let error = session
                .check(&Request::new(1, method::HELLO, params))
                .unwrap_err();
            assert_eq!(error.code, code::INVALID_PARAMS);
            let req = Request::new(2, method::PING, json!({}));
            assert_eq!(session.check(&req).unwrap_err().code, code::HELLO_REQUIRED);
        }
    }

    #[test]
    fn a_hello_requires_object_params_even_when_an_array_would_deserialize() {
        let mut session = Session::new(Door::Regular);
        for params in [
            Value::Null,
            json!(false),
            json!(1),
            json!("hello"),
            json!([]),
            json!(["forge-ios/test", 1]),
            json!(["forge-ios/test", 1, null]),
            json!(["forge-ios/test", 1, pairing_hello().params["pair"]]),
        ] {
            let req = Request::new(1, method::HELLO, params);
            assert_eq!(
                session.check(&req).unwrap_err().code,
                code::INVALID_PARAMS,
                "{req:?}"
            );
            assert_eq!(
                session
                    .check(&Request::new(2, method::PING, json!({})))
                    .unwrap_err()
                    .code,
                code::HELLO_REQUIRED
            );
        }
    }

    #[test]
    fn a_hello_cannot_have_a_request_id_even_when_it_is_null() {
        let mut session = Session::new(Door::Regular);
        for id in [
            json!("00000000-0000-4000-8000-000000000001"),
            Value::Null,
            json!(false),
            json!(1),
            json!([]),
            json!({}),
        ] {
            for mut req in [hello(), pairing_hello()] {
                req.params["request_id"] = id.clone();
                assert_eq!(
                    session.check(&req).unwrap_err().code,
                    code::INVALID_PARAMS,
                    "{req:?}"
                );
                assert_eq!(
                    session
                        .check(&Request::new(2, method::PING, json!({})))
                        .unwrap_err()
                        .code,
                    code::HELLO_REQUIRED
                );
            }
        }
    }

    #[test]
    fn a_version_too_old_says_to_update_the_app() {
        let mut session = Session::new(Door::Regular);
        let mut req = hello();
        req.params["phone"] = json!(phone::MIN_PHONE_VERSION - 1);
        let error = session.check(&req).unwrap_err();
        assert_eq!(error.code, code::VERSION_MISMATCH);
        assert_eq!(
            error.message,
            "this app is too old for the Forge on your Mac; update the app"
        );
        assert_eq!(
            error.data,
            Some(
                json!({"update": "app", "phone": phone::PHONE_VERSION, "min_phone": phone::MIN_PHONE_VERSION})
            )
        );
        assert_eq!(
            session
                .check(&Request::new(2, method::PING, json!({})))
                .unwrap_err()
                .code,
            code::HELLO_REQUIRED
        );
    }

    #[test]
    fn a_version_too_new_says_to_update_the_mac() {
        let mut session = Session::new(Door::Regular);
        let mut req = hello();
        req.params["phone"] = json!(phone::PHONE_VERSION + 1);
        let error = session.check(&req).unwrap_err();
        assert_eq!(error.code, code::VERSION_MISMATCH);
        assert_eq!(
            error.message,
            "the Forge on your Mac is older than this app; update Forge on the Mac"
        );
        assert_eq!(
            error.data,
            Some(
                json!({"update": "mac", "phone": phone::PHONE_VERSION, "min_phone": phone::MIN_PHONE_VERSION})
            )
        );
        assert_eq!(
            session
                .check(&Request::new(2, method::PING, json!({})))
                .unwrap_err()
                .code,
            code::HELLO_REQUIRED
        );
    }

    #[test]
    fn the_reviewed_hello_fixtures_are_accepted_without_changing_their_fields() {
        for (door, text) in [
            (
                Door::Regular,
                include_str!("../../../forge-proto/tests/phone/v1/params/session.hello.json"),
            ),
            (
                Door::Pairing,
                include_str!(
                    "../../../forge-proto/tests/phone/v1/params/session.hello-pairing.json"
                ),
            ),
        ] {
            let mut session = Session::new(door);
            let params: Value = serde_json::from_str(text).unwrap();
            let req = Request::new(1, method::HELLO, params.clone());
            let Call::Hello(checked) = session.check(&req).unwrap() else {
                panic!("hello is checked separately");
            };
            assert_eq!(serde_json::to_value(checked.params()).unwrap(), params);
        }
    }

    #[test]
    fn factory_loaded_and_the_seven_event_groups_are_sent_and_no_name_near_them() {
        assert!(event("factory.loaded"));
        for group in [
            "message", "run", "approval", "card", "channel", "routine", "artifact",
        ] {
            assert!(event(&format!("{group}.future")), "{group}");
            for kind in [
                group.to_owned(),
                format!("{group}s.future"),
                format!("{group}_future"),
                format!(" {group}.posted"),
                format!("other.{group}.posted"),
            ] {
                assert!(!event(&kind), "{kind}");
            }
        }
        for kind in [
            "factory",
            "factory.loaded.more",
            "factory.loaded ",
            "Factory.loaded",
            "future.kind",
            "",
        ] {
            assert!(!event(kind), "{kind}");
        }
    }

    /// By their whole names: what else is said of projects later is for
    /// whoever adds it to decide.
    #[test]
    fn of_projects_only_that_one_is_made_changed_or_deleted_is_sent() {
        for kind in ["project.made", "project.changed", "project.deleted"] {
            assert!(event(kind), "{kind}");
            for other in [
                format!("{kind}.more"),
                format!("{kind}_since"),
                format!("{kind} "),
                format!(" {kind}"),
                format!("other.{kind}"),
                kind.to_uppercase(),
            ] {
                assert!(!event(&other), "{other}");
            }
        }
        for kind in ["project", "project.", "project.mad", "project.removed"] {
            assert!(!event(kind), "{kind}");
        }
    }

    #[test]
    fn a_paired_device_sees_exactly_the_two_pause_state_events() {
        for kind in ["factory.paused", "factory.resumed"] {
            assert!(event(kind));
            for other in [
                format!("{kind}.more"),
                format!(" {kind}"),
                format!("{kind} "),
                kind.to_uppercase(),
            ] {
                assert!(!event(&other), "{other}");
            }
        }
    }

    /// Results are fetched by explicit factory, and pictures in pieces;
    /// their events never carry result data to a phone.
    #[test]
    fn result_events_never_reach_a_phone() {
        for kind in ["result.shown", "result.", "result", "results.shown"] {
            assert!(!event(kind), "{kind}");
        }
    }

    #[test]
    fn permission_decisions_never_reach_a_phone() {
        assert!(!event("permission.decided"));
    }

    #[test]
    fn every_workflow_status_event_is_refused() {
        for status in WorkflowStatus::ALL {
            let kind = format!("workflow.{status}");
            assert!(!event(&kind), "{kind}");
        }
    }

    #[test]
    fn every_workflow_step_event_is_refused() {
        assert!(!event("workflow.step.started"));
        for status in AttemptStatus::ALL {
            let kind = format!("workflow.step.{status}");
            assert!(!event(&kind), "{kind}");
        }
    }

    #[test]
    fn every_other_kind_of_event_never_reaches_a_phone() {
        for kind in [
            "memory.saved",
            "memory.updated",
            "memory.deleted",
            "git.snapshot",
            "git.restored",
            "mcp.connected",
            "mcp.disconnected",
            "mcp.trusted",
            "mcp.tools_changed",
            "mcp.called",
            // From before projects were the store's: some say a folder's path.
            "project.linked",
            "project.unlinked",
            "project.default_set",
            "note.sent",
            "note.delivered",
            "note.applied",
            "note.returned",
            "setup.started",
            "setup.finished",
            "workflow.started",
            "workflow.completed",
            "workflow.failed",
            "workflow.paused",
            "factory.trusted",
            "file.written",
            "file.deleted",
            "file.changed",
            "tool.called",
            "folder.linked",
            "folder.unlinked",
            "folder.changed",
        ] {
            assert!(!event(kind), "{kind}");
        }
        for group in [
            "memory", "git", "mcp", "project", "note", "setup", "workflow", "factory", "future",
        ] {
            assert!(!event(&format!("{group}.future")), "{group}");
        }
    }
}
