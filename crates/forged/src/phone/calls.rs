//! The read-only phone gate (docs/spec-relay.md §5.3, §5.4, §5.6).
//!
//! This owns no transport or daemon access. The channel's server must use
//! it before dispatch, and mark a hello answered only after queuing its
//! successful reply. Pairing and method-specific params are not checked here.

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
}

/// Only a checked hello or a listed read may reach the future server.
#[derive(Debug)]
pub(super) enum Call<'a> {
    Hello(Hello),
    Read(&'a Request),
}

#[derive(Debug, Default)]
enum State {
    #[default]
    AwaitingHello,
    Reading,
}

#[derive(Debug, Default)]
pub(super) struct Session {
    state: State,
}

impl Session {
    pub(super) fn check<'a>(&self, req: &'a Request) -> Result<Call<'a>, RpcError> {
        if req.method == method::HELLO {
            return Hello::read(&req.params).map(Call::Hello);
        }
        if matches!(self.state, State::AwaitingHello) {
            return Err(RpcError::new(
                code::HELLO_REQUIRED,
                "say session.hello first",
            ));
        }
        match phone::access(&req.method) {
            Some(phone::Access::Read) => Ok(Call::Read(req)),
            // Writes join with R5, not just because they're on the list.
            Some(phone::Access::Write) | None => Err(RpcError::new(
                code::FORBIDDEN,
                format!("a phone can't call `{}`", req.method),
            )),
        }
    }

    pub(super) fn hello_answered(&mut self, _hello: Hello) {
        self.state = State::Reading;
    }
}

/// Applies equally to stored replay and live events, before encoding them.
pub(super) fn event(kind: &str) -> bool {
    kind == "factory.loaded"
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
    use serde_json::{Value, json};

    fn hello() -> Request {
        Request::new(
            1,
            method::HELLO,
            json!({"client": "forge-ios/test", "phone": 1}),
        )
    }

    fn reading() -> Session {
        let mut session = Session::default();
        let Call::Hello(hello) = session.check(&hello()).unwrap() else {
            panic!("hello must be checked before it can be answered");
        };
        session.hello_answered(hello);
        session
    }

    #[test]
    fn every_method_but_hello_requires_an_answered_hello() {
        let session = Session::default();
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
        let mut session = Session::default();
        let Call::Hello(hello) = session.check(&hello()).unwrap() else {
            panic!("hello is not an ordinary read");
        };
        assert_eq!(hello.params().phone, phone::PHONE_VERSION);
        let req = Request::new(2, method::CHANNEL_HISTORY, json!({}));
        assert_eq!(session.check(&req).unwrap_err().code, code::HELLO_REQUIRED);
        session.hello_answered(hello);
        let Call::Read(checked) = session.check(&req).unwrap() else {
            panic!("a listed read must reach the server after the hello");
        };
        assert_eq!(checked, &req);
    }

    #[test]
    fn every_listed_read_reaches_the_server_after_hello() {
        let session = reading();
        for name in phone::READS
            .iter()
            .copied()
            .filter(|name| *name != method::HELLO)
        {
            let req = Request::new(2, name, json!({}));
            assert!(matches!(session.check(&req), Ok(Call::Read(_))), "{name}");
        }
    }

    #[test]
    fn every_method_outside_the_list_is_forbidden_after_hello() {
        let session = reading();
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

    #[test]
    fn even_listed_writes_are_refused_while_the_phone_is_read_only() {
        let session = reading();
        for name in phone::WRITES {
            let req = Request::new(
                2,
                *name,
                json!({"request_id": "00000000-0000-4000-8000-000000000001"}),
            );
            let error = session.check(&req).unwrap_err();
            assert_eq!(error.code, code::FORBIDDEN, "{name}");
            assert_eq!(error.message, format!("a phone can't call `{name}`"));
        }
    }

    #[test]
    fn unknown_names_and_near_misses_are_not_reads() {
        let session = reading();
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
        let session = Session::default();
        for value in [
            json!("synthetic-token"),
            Value::Null,
            json!(false),
            json!({}),
        ] {
            for params in [
                json!({"client": "forge-ios/test", "phone": 1, "session": value}),
                json!({"session": value, "phone": "bad"}),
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
            Session::default().check(&req).unwrap_err().code,
            code::INVALID_PARAMS
        );
    }

    #[test]
    fn malformed_hello_params_do_not_open_the_gate() {
        let session = Session::default();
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
    fn a_version_too_old_says_to_update_the_app() {
        let session = Session::default();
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
        let session = Session::default();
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
        let session = Session::default();
        for text in [
            include_str!("../../../forge-proto/tests/phone/v1/params/session.hello.json"),
            include_str!("../../../forge-proto/tests/phone/v1/params/session.hello-pairing.json"),
        ] {
            let params: Value = serde_json::from_str(text).unwrap();
            let req = Request::new(1, method::HELLO, params.clone());
            let Call::Hello(checked) = session.check(&req).unwrap() else {
                panic!("hello is checked separately");
            };
            assert_eq!(serde_json::to_value(checked.params()).unwrap(), params);
        }
    }

    #[test]
    fn only_factory_loaded_and_the_seven_event_groups_are_sent() {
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

    #[test]
    fn events_outside_the_seven_groups_never_reach_a_phone() {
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
            "project.made",
            "project.changed",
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
