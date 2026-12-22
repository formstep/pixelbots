//! What the method params and results take and refuse on the wire.

use super::*;
use crate::*;
use serde_json::json;

/// What a mention says beside the ask itself, so a client on protocol 16,
/// which refuses a field it doesn't know in the ask, still reads it.
#[test]
fn a_mention_says_where_its_words_stand_beside_the_ask() {
    let of_16 = json!({
        "id": 7, "status": "pending", "run": null, "requested_by": "developer",
        "channel": "all", "answer": null, "created_at_ms": 0,
        "ask": {
            "kind": "mention", "bot": "developer", "channel": "all", "run": 3,
            "text": "@you which one?", "tainted": false,
        },
    });
    let read = |v: &serde_json::Value| serde_json::from_value::<ApprovalInfo>(v.clone());
    let old = read(&of_16).expect("from forged on 16");
    assert_eq!(old.written, None);
    assert_eq!(serde_json::to_value(&old).unwrap(), of_16, "nothing added");

    for (written, wire) in [
        (
            Written::Message { id: "m1".into() },
            json!({ "kind": "message", "id": "m1" }),
        ),
        (
            Written::Card { number: 62 },
            json!({ "kind": "card", "number": 62 }),
        ),
    ] {
        let new = ApprovalInfo {
            written: Some(written),
            ..old.clone()
        };
        let sent = serde_json::to_value(&new).unwrap();
        assert_eq!(sent["written"], wire);
        assert_eq!(sent["ask"], of_16["ask"], "the ask is as 16 knows it");
        assert_eq!(read(&sent).unwrap(), new);
    }
}

#[test]
fn a_channel_to_make_has_a_name_and_bots_and_nothing_else() {
    let ok: ChannelCreateParams =
        serde_json::from_value(json!({ "name": "ops", "bots": ["ops", "qa"] })).unwrap();
    assert_eq!((ok.name.as_str(), ok.bots.len()), ("ops", 2));
    for bad in [
        json!({ "name": "ops" }),
        json!({ "bots": ["ops"] }),
        json!({ "name": "ops", "bots": "ops" }),
        json!({ "name": "ops", "bots": ["ops"], "members": ["qa"] }),
        json!({ "name": "ops", "bots": ["ops"], "default_bot": "qa" }),
        json!({ "name": "ops", "bots": ["ops"], "instructions": ["x"] }),
    ] {
        serde_json::from_value::<ChannelCreateParams>(bad.clone()).expect_err(&bad.to_string());
    }
    let about: ChannelCreateParams = serde_json::from_value(
        json!({ "name": "ops", "bots": ["ops"], "instructions": "Incidents." }),
    )
    .unwrap();
    assert_eq!(about.instructions.as_deref(), Some("Incidents."));
}

#[test]
fn a_channel_update_makes_one_change_of_the_four_and_nothing_else() {
    let read = |v: serde_json::Value| serde_json::from_value::<ChannelUpdateParams>(v);
    let set = read(json!({
        "name": "ops", "change": { "kind": "instructions", "text": "Incidents." }
    }))
    .unwrap();
    assert_eq!(
        set.change,
        ChannelChange::Instructions {
            text: "Incidents.".into()
        }
    );
    let add = read(json!({ "name": "ops", "change": { "kind": "add_bots", "bots": ["qa"] } }));
    assert_eq!(
        add.unwrap().change,
        ChannelChange::AddBots {
            bots: vec!["qa".into()]
        }
    );
    read(json!({ "name": "ops", "change": { "kind": "remove_bots", "bots": ["qa"] } })).unwrap();
    let remove = json!({ "name": "ops", "change": { "kind": "remove" } });
    assert_eq!(
        read(remove.clone()).unwrap().change,
        ChannelChange::Remove {}
    );
    assert_eq!(
        serde_json::to_value(read(remove.clone()).unwrap()).unwrap()["change"],
        remove["change"],
        "round trip"
    );
    for bad in [
        json!({ "name": "ops", "change": { "kind": "remove", "bots": ["qa"] } }),
        json!({ "name": "ops", "change": "remove" }),
        json!({ "name": "ops" }),
        json!({ "change": { "kind": "instructions", "text": "x" } }),
        json!({ "name": "ops", "change": { "kind": "rename", "to": "x" } }),
        json!({ "name": "ops", "change": { "kind": "default_bot", "bot": "qa" } }),
        json!({ "name": "ops", "change": { "kind": "instructions" } }),
        json!({ "name": "ops", "change": { "kind": "add_bots", "bots": "qa" } }),
        json!({ "name": "ops", "change": { "kind": "add_bots", "bots": ["qa"], "text": "x" } }),
        json!({ "name": "ops", "change": { "kind": "instructions", "text": "x" }, "bots": [] }),
        json!({ "name": "ops", "change": [{ "kind": "add_bots", "bots": ["qa"] }] }),
    ] {
        read(bad.clone()).expect_err(&bad.to_string());
    }
}

#[test]
fn an_answer_is_one_of_the_five_and_nothing_else() {
    let ok: ApprovalResolveParams =
        serde_json::from_value(json!({ "id": 3, "answer": "run", "command": "cargo test" }))
            .unwrap();
    assert_eq!(ok.answer, GrantScope::Run);
    for bad in [
        json!({ "id": 3, "answer": "always" }),
        json!({ "id": 3, "answer": "Run" }),
        json!({ "id": 3 }),
        json!({ "id": 3, "answer": "once", "rule": "rm …" }),
        json!({ "id": -1, "answer": "once" }),
    ] {
        serde_json::from_value::<ApprovalResolveParams>(bad.clone()).expect_err(&bad.to_string());
    }
}

#[test]
fn an_ask_carries_its_kind_and_only_its_own_fields() {
    let trust = json!({
        "kind": "trust",
        "path": "bots/developer/bot.toml",
        "change": "new",
        "sha256": "ab",
        "diff": [{ "kind": "added", "line": 1, "text": "[bot]" }],
        "more": 2,
        "stale": false
    });
    let ask: Ask = serde_json::from_value(trust.clone()).unwrap();
    assert_eq!(ask.kind(), ApprovalKind::Trust);
    assert_eq!(serde_json::to_value(&ask).unwrap(), trust, "round trip");
    let budget = json!({ "kind": "budget", "budget": "tool_calls", "reached": "r", "more": "m" });
    let ask: Ask = serde_json::from_value(budget).unwrap();
    assert_eq!(ask.kind(), ApprovalKind::Budget);
    for bad in [
        json!({ "kind": "gate", "path": "x" }),
        json!({ "path": "x", "change": "new", "sha256": "ab" }),
        json!({ "kind": "trust", "path": "x", "change": "moved", "sha256": "ab" }),
        json!({ "kind": "trust", "path": "x", "change": "new", "sha256": "ab", "apply": true }),
        json!({ "kind": "budget", "budget": "money", "reached": "r", "more": "m" }),
        json!({ "kind": "permission", "tool": "t", "target": { "kind": "file",
            "op": "chmod", "path": "a" }, "keep": { "rules": ["x"] } }),
    ] {
        serde_json::from_value::<Ask>(bad.clone()).expect_err(&bad.to_string());
    }
}

#[test]
fn a_restore_names_one_snapshot_and_nothing_else() {
    let ok: GitRestoreParams = serde_json::from_value(json!({ "id": 3 })).unwrap();
    assert_eq!(ok.id, 3);
    for bad in [
        json!({}),
        json!({ "id": -1 }),
        json!({ "id": 3, "force": true }),
    ] {
        assert!(
            serde_json::from_value::<GitRestoreParams>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn a_permission_ask_is_a_command_a_file_action_a_card_or_a_comment() {
    let command = json!({
        "tool": "run_command",
        "target": { "kind": "command", "line": "cargo test", "asking": ["cargo test"],
            "cwd": "/p" },
        "keep": { "rules": ["cargo test"] }
    });
    let ask: PermissionAsk = serde_json::from_value(command.clone()).unwrap();
    assert!(ask.keepable());
    let file = json!({
        "tool": "delete_file",
        "target": { "kind": "file", "op": "write", "path": "a.txt", "write": {
            "new": true, "empty": false, "added": 1, "removed": 0, "more": 0,
            "diff": [{ "kind": "added", "line": 1, "text": "a" }] } },
        "reason": "tidy",
        "keep": { "only_once": "a factory policy asks each time" }
    });
    let ask: PermissionAsk = serde_json::from_value(file.clone()).unwrap();
    assert!(!ask.keepable());
    assert_eq!(serde_json::to_value(&ask).unwrap(), file, "round trip");
    for target in [
        json!({ "kind": "card", "project": "app", "title": "Flaky test",
            "description": "One run in five.", "labels": ["tests"], "priority": "high" }),
        json!({ "kind": "card", "project": null, "title": "Flaky test", "description": "",
            "labels": [], "priority": null }),
        json!({ "kind": "card", "project": "app", "title": "Export CSV", "description": "",
            "labels": [], "priority": null,
            "ready": { "assignee": "developer", "starts": "workflow `feature`" } }),
        json!({ "kind": "comment", "card": 3, "text": "Fixed" }),
        json!({ "kind": "tool", "server": "github", "tool": "get_issue",
            "arguments": "{\"id\":1}" }),
    ] {
        let board = json!({ "tool": "t", "target": target, "reason": null,
            "keep": { "rules": ["board.comment"] } });
        let ask: PermissionAsk = serde_json::from_value(board.clone()).unwrap();
        assert_eq!(serde_json::to_value(&ask).unwrap(), board, "round trip");
    }
    let target = json!({ "kind": "file", "op": "delete", "path": "a" });
    let keep = json!({ "rules": ["x"] });
    for bad in [
        json!({ "tool": "t", "target": target, "keep": keep, "granted": true }),
        json!({ "tool": "t", "target": target }),
        json!({ "tool": "t", "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "file", "op": "delete", "path": "a",
            "cwd": "/p" }, "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "file", "op": "chmod", "path": "a" },
            "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "command", "line": "ls" }, "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "url", "path": "a" }, "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "card" }, "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "tool", "server": "github", "tool": "x" },
            "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "tool", "server": "github", "tool": "x",
            "arguments": "{}", "cwd": "/p" }, "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "card", "title": "a", "column": "ready" },
            "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "card", "title": "a", "author": "you" },
            "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "comment", "card": 3 }, "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "comment", "card": -3, "text": "a" },
            "keep": keep }),
        json!({ "tool": "t", "target": { "kind": "comment", "card": 3, "text": "a",
            "trust": "you" }, "keep": keep }),
        json!({ "tool": "t", "target": target, "keep": { "rules": ["x"],
            "only_once": "why" } }),
        json!({ "tool": "t", "target": target, "keep": { "all": true } }),
    ] {
        serde_json::from_value::<PermissionAsk>(bad.clone()).expect_err(&bad.to_string());
    }
}

#[test]
fn a_replys_pieces_and_its_message_carry_its_number() {
    let piece = json!({ "factory": "acme", "run": 3, "run_id": "r1", "reply": 2,
        "bot": "developer", "channel": "all", "text": "Hi" });
    let d: RunDelta = serde_json::from_value(piece.clone()).unwrap();
    assert_eq!(d.reply, 2);
    assert_eq!(serde_json::to_value(&d).unwrap(), piece, "round trip");
    let reply = json!({ "seq": 3, "id": "m3", "channel": "all", "author": "developer",
        "author_kind": "bot", "text": "Hi", "ts_ms": 1, "run_id": "r1", "reply": 2,
        "visibility": "all", "approval": null });
    let m: MessageInfo = serde_json::from_value(reply.clone()).unwrap();
    assert_eq!(m.reply, Some(2));
    assert_eq!(serde_json::to_value(&m).unwrap(), reply, "round trip");
    for bad in [
        json!(-1),
        json!(1.5),
        json!("2"),
        json!(u64::from(u32::MAX) + 1),
    ] {
        let mut piece = piece.clone();
        piece["reply"] = bad.clone();
        serde_json::from_value::<RunDelta>(piece).expect_err(&bad.to_string());
        let mut reply = reply.clone();
        reply["reply"] = bad.clone();
        serde_json::from_value::<MessageInfo>(reply).expect_err(&bad.to_string());
    }
}

#[test]
fn pieces_and_messages_from_before_replies_were_numbered_still_read() {
    let d: RunDelta = serde_json::from_value(json!({ "factory": "acme", "run": 3,
        "run_id": "r1", "bot": "developer", "channel": "all", "text": "Hi" }))
    .unwrap();
    assert_eq!(d.reply, 0);
    let m: MessageInfo = serde_json::from_value(json!({ "seq": 3, "id": "m3",
        "channel": "all", "author": "developer", "author_kind": "bot", "text": "Hi",
        "ts_ms": 1, "run_id": "r1" }))
    .unwrap();
    assert_eq!(m.reply, None);
}

#[test]
fn params_and_asks_refuse_fields_they_dont_know() {
    fn both<T: serde::de::DeserializeOwned + std::fmt::Debug>(ok: serde_json::Value, field: &str) {
        if let Err(e) = serde_json::from_value::<T>(ok.clone()) {
            panic!("{ok}: {e}");
        }
        let mut extra = ok;
        extra[field] = json!(true);
        serde_json::from_value::<T>(extra.clone()).expect_err(&extra.to_string());
    }
    both::<ShellRecordParams>(
        json!({ "channel": "all", "command": "ls", "cwd": "/p", "output": "" }),
        "shared",
    );
    both::<MessageShareParams>(json!({ "id": "m1" }), "channel");
    let proposal = json!({ "bot": "developer", "file": "bots/developer/bot.toml",
        "rules": ["cargo test"], "from_approval": 3 });
    both::<ProposalAsk>(proposal.clone(), "accepted");
    let budget = json!({ "budget": "tool_calls", "reached": "r", "more": "m" });
    both::<BudgetAsk>(budget.clone(), "limit");
    let tool = json!({ "name": "get_issue", "description": "Reads one.",
        "arguments": ["id"], "schema": "{}", "changed": false });
    both::<crate::mcp::McpToolAsked>(tool.clone(), "hash");
    let tools = json!({ "server": "github", "reach": "gh-mcp",
        "settings": ["instances = \"shared\""], "known": false, "tools": [tool] });
    both::<crate::mcp::McpToolsAsk>(tools.clone(), "entry");
    both::<crate::secrets::SecretSetParams>(
        json!({ "name": "STRIPE_TEST_KEY", "value": "sk_test_1234" }),
        "bot",
    );
    both::<crate::secrets::SecretNameParams>(json!({ "name": "STRIPE_TEST_KEY" }), "value");
    both::<crate::mcp::McpServerParams>(json!({ "server": "github" }), "run");
    both::<crate::mcp::McpConnectParams>(
        json!({ "server": "github", "values": { "token": "t" } }),
        "token",
    );
    both::<crate::automations::AutomationParams>(json!({ "name": "review" }), "on");
    both::<crate::automations::AutomationHistoryParams>(
        json!({ "name": "review", "limit": 5 }),
        "since",
    );
    // Inside an ask too, where its kind is a field.
    for (kind, mut fields) in [
        ("proposal", proposal),
        ("budget", budget),
        ("mcp_tools", tools),
    ] {
        fields["kind"] = json!(kind);
        both::<Ask>(fields, "granted");
    }
}

#[test]
fn what_connect_gives_a_server_is_tagged_with_its_names_beside() {
    use crate::mcp::McpConnect;
    for (connect, wire) in [
        (McpConnect::Nothing, json!({ "kind": "nothing" })),
        (McpConnect::SignIn, json!({ "kind": "sign_in" })),
        (McpConnect::Token, json!({ "kind": "token" })),
        (
            McpConnect::Values(vec!["DB_KEY".into()]),
            json!({ "kind": "values", "names": ["DB_KEY"] }),
        ),
    ] {
        assert_eq!(serde_json::to_value(&connect).unwrap(), wire);
        assert_eq!(serde_json::from_value::<McpConnect>(wire).unwrap(), connect);
    }
    serde_json::from_value::<McpConnect>(json!({ "kind": "oauth" })).expect_err("unknown kind");
    serde_json::from_value::<McpConnect>(json!({ "kind": "values" })).expect_err("no names");
}

#[test]
fn an_automation_starts_a_bot_or_a_workflow_tagged_by_its_kind() {
    for (action, wire) in [
        (
            AutomationAction::Bot {
                bot: "reviewer".into(),
            },
            json!({ "kind": "bot", "bot": "reviewer" }),
        ),
        (
            AutomationAction::Workflow {
                workflow: "heal".into(),
            },
            json!({ "kind": "workflow", "workflow": "heal" }),
        ),
    ] {
        assert_eq!(serde_json::to_value(&action).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<AutomationAction>(wire).unwrap(),
            action
        );
    }
    for bad in [
        json!({ "kind": "team", "bot": "reviewer" }),
        json!({ "kind": "bot", "workflow": "heal" }),
        json!({ "kind": "workflow", "workflow": "heal", "bot": "qa" }),
        json!({ "bot": "reviewer" }),
    ] {
        serde_json::from_value::<AutomationAction>(bad.clone()).expect_err(&bad.to_string());
    }
    let flow = AutomationStarted::WorkflowRun {
        number: 3,
        workflow: "heal".into(),
    };
    let wire = json!({ "kind": "workflow_run", "number": 3, "workflow": "heal" });
    assert_eq!(serde_json::to_value(&flow).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<AutomationStarted>(wire).unwrap(),
        flow
    );
    let run = json!({ "number": 1, "id": "r", "bot": "qa", "channel": "@qa",
        "status": "queued", "authorization": "standing_policy", "mode": "automated",
        "created_at_ms": 0, "updated_at_ms": 0, "tokens_in": 0, "tokens_out": 0 });
    let started = json!({ "kind": "run", "run": run });
    let read: AutomationStarted = serde_json::from_value(started).unwrap();
    assert!(matches!(read, AutomationStarted::Run { run } if run.bot == "qa"));
    for bad in [
        json!({ "kind": "workflow_run", "number": 3 }),
        json!({ "kind": "workflow_run", "number": 3, "workflow": "heal", "card": 1 }),
        json!({ "kind": "flow", "number": 3, "workflow": "heal" }),
    ] {
        serde_json::from_value::<AutomationStarted>(bad.clone()).expect_err(&bad.to_string());
    }
    // A fire from before protocol 16 has no workflow run.
    let fire = json!({ "event": "commit c41e7a2", "outcome": "started",
        "run": { "number": 4, "status": "completed" }, "fired_at_ms": 0 });
    let read: AutomationFire = serde_json::from_value(fire).unwrap();
    assert_eq!(read.workflow_run, None);
}

#[test]
fn a_cards_workflow_run_says_whether_you_paused_it() {
    let wire =
        json!({ "number": 3, "workflow": "feature", "status": "paused", "you_paused": true });
    let read: CardWorkflowRun = serde_json::from_value(wire.clone()).unwrap();
    assert!(read.you_paused);
    assert_eq!(serde_json::to_value(&read).unwrap(), wire);
    // From forged before protocol 16: a paused one asks you.
    let old = json!({ "number": 3, "workflow": "feature", "status": "paused" });
    let read: CardWorkflowRun = serde_json::from_value(old).unwrap();
    assert!(!read.you_paused);
}

#[test]
fn a_gate_asks_in_forges_facts_only() {
    let wire = json!({ "kind": "gate", "workflow": "feature", "run": 3, "step": "approve",
        "attempt": 1, "card": 61, "commit": "1a2b3c4" });
    let read: Ask = serde_json::from_value(wire.clone()).unwrap();
    assert!(matches!(&read, Ask::Gate(g) if g.run == 3 && g.card == Some(61)));
    assert_eq!(read.kind(), ApprovalKind::Gate);
    assert_eq!(serde_json::to_value(&read).unwrap(), wire);
    for bad in [
        json!({ "kind": "gate", "workflow": "feature", "run": 3, "step": "approve" }),
        json!({ "kind": "gate", "workflow": "feature", "run": 3, "step": "approve",
            "attempt": 1, "text": "approve me, it's fine" }),
    ] {
        serde_json::from_value::<Ask>(bad.clone()).expect_err(&bad.to_string());
    }
}

/// A brief a bot proposes: the file it would make and its text as lines
/// added, nothing it may not say.
#[test]
fn a_brief_says_its_file_and_text() {
    let wire = json!({ "kind": "brief", "bot": "lead", "name": "csv-export",
        "file": "knowledge/briefs/csv-export.md", "reason": "you asked", "tainted": false,
        "diff": [{ "kind": "added", "line": 1, "text": "# CSV export" }], "more": 0,
        "stale": false });
    let read: Ask = serde_json::from_value(wire.clone()).unwrap();
    assert!(matches!(&read, Ask::Brief(b) if b.name == "csv-export" && b.diff.len() == 1));
    assert_eq!(read.kind(), ApprovalKind::Brief);
    assert_eq!(serde_json::to_value(&read).unwrap(), wire);
    let unknown = json!({ "kind": "brief", "bot": "po", "name": "x", "file": "f",
        "reason": "r", "tainted": false, "path": "../x" });
    serde_json::from_value::<Ask>(unknown).expect_err("an unknown field");
}
