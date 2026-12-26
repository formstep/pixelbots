import Foundation
import Testing

@testable import ForgeWire

private func read<Value: Decodable>(_ type: Value.Type, _ json: String) throws -> Value {
    try Wire.decode(type, from: Data(json.utf8))
}

private let run = """
    {"number": 152, "id": "r1", "bot": "ops", "channel": "@ops", "status": "waiting",
     "wait_reason": "provider", "authorization": "you", "mode": "interactive",
     "created_at_ms": 1, "updated_at_ms": 2, "error": null, "tokens_in": 1, "tokens_out": 2,
     "project": "shop", "card": 62, "tainted": false, "taint_sources": [], "routine": null,
     "asked": "x", "said": null}
    """

@Test func aRunReadsAsForgedSendsIt() throws {
    let run = try read(RunSummary.self, run)
    #expect(run.number == 152)
    #expect(run.waitReason == .known(.provider))
    #expect(run.createdAtMs == 1)
    #expect(run.card == 62)
}

/// As crates/forge-proto/src/projects.rs has it.
@Test func aProjectReadsAsForgedSendsIt() throws {
    let shop = """
        {"name": "shop", "about": "The web shop.", "bots": ["developer"], "answers": "lead",
         "open": 8, "waits": true, "last_at_ms": 5, "quiet": false, "folder": "shop",
         "path": "/code/shop", "columns": null, "main": true}
        """
    let read = try read(ProjectInfo.self, shop)
    #expect(
        read
            == ProjectInfo(
                name: "shop", about: "The web shop.", bots: ["developer"], answers: "lead",
                open: 8, waits: true, lastAtMs: 5, quiet: false, folder: "shop", main: true))
    // Where a folder is on the Mac is nothing this app needs.
    let less = shop.replacing("\"folder\": \"shop\"", with: "\"folder\": null")
        .replacing("\"/code/shop\"", with: "null")
        .replacing("\"lead\"", with: "null")
    let without = try Wire.decode(ProjectInfo.self, from: Data(less.utf8))
    #expect(without.answers == nil && without.folder == nil)
}

/// As crates/forge-proto/src/channels.rs has it.
@Test func aMessageReadsAsForgedSendsIt() throws {
    let message = { (kind: String, approval: String) in
        try read(
            MessageInfo.self,
            """
            {"seq": 7, "id": "m", "channel": "shop", "author": "qa", "author_kind": "\(kind)",
             "text": "Done.", "ts_ms": 1, "run_id": null, "reply": null, "visibility": "all",
             "approval": \(approval), "news": null}
            """)
    }
    let said = try message("bot", "null")
    #expect(
        said
            == MessageInfo(
                seq: 7, id: "m", channel: "shop", author: "qa", authorKind: .known(.bot),
                text: "Done.", tsMs: 1))
    #expect(try message("robot", "null").authorKind == .other("robot"))
    #expect(try message("forge", #"{"asks": {"id": 1, "what": "x"}}"#).approval?.asks
            == ApprovalNotice.Asked(id: 1, what: "x"))
    #expect(try message("forge", #"{"answers": {"id": 1}}"#).approval == ApprovalNotice())
}

@Test func aFieldAndAWordFromANewerForgeAreNoError() throws {
    let newer = run.replacing("\"waiting\"", with: "\"dreaming\"")
        .replacing("\"provider\"", with: "\"coffee\"")
        .replacing("\"mode\"", with: "\"mood\": {\"deep\": [1, null]}, \"mode\"")
    let read = try read(RunSummary.self, newer)
    #expect(read.status == .other("dreaming"))
    #expect(read.status.text == "dreaming")
    #expect(read.waitReason == .other("coffee"))
}

@Test(arguments: [
    (#""in_progress""#, "in_progress", "In progress", Word.known(CardColumn.inProgress)),
    (#""parked""#, "parked", "parked", .other("parked")),
    (#"{"id": "sent", "name": "Sent", "as": "review"}"#, "sent", "Sent", .known(.review)),
    (#"{"id": "x", "name": "X", "as": "limbo", "new": 1}"#, "x", "X", .other("limbo")),
])
func aColumnIsAWordOrSaysAllOfItself(
    json: String, id: String, name: String, acts: Word<CardColumn>
) throws {
    let column = try read(ColumnInfo.self, json)
    #expect(column.id == id)
    #expect(column.name == name)
    #expect(column.actsAs == acts)
}

@Test(arguments: [
    (#""you""#, Actor.you),
    (#""forge""#, .forge),
    (#"{"bot": "qa"}"#, .bot("qa")),
    (#""robot""#, .other("robot")),
    (#"{"person": {"name": "kari"}}"#, .other("person")),
])
func whoACardIsForReadsOneWay(json: String, actor: Actor) throws {
    #expect(try read(Actor.self, json) == actor)
}

@Test(arguments: [
    (#"{"kind": "bot", "bot": "qa"}"#, RoutineAction.bot("qa")),
    (#"{"kind": "workflow", "workflow": "heal"}"#, .workflow("heal")),
    (#"{"kind": "script", "path": "x"}"#, .other("script")),
])
func whatARoutineStartsReadsByItsKind(json: String, action: RoutineAction) throws {
    #expect(try read(RoutineAction.self, json) == action)
}

@Test(arguments: [
    (
        #"{"kind": "permission", "tool": "t", "target": {"kind": "command", "line": "ls"}}"#,
        Ask.permission(.command)
    ),
    (
        #"{"kind": "permission", "target": {"kind": "file", "op": "read", "path": "a"}}"#,
        .permission(.file(.known(.read)))
    ),
    (
        #"{"kind": "permission", "target": {"kind": "file", "op": "rename", "path": "a"}}"#,
        .permission(.file(.other("rename")))
    ),
    (#"{"kind": "permission", "target": {"kind": "move", "card": 1}}"#, .permission(.card)),
    (#"{"kind": "permission", "target": {"kind": "tool", "tool": "x"}}"#, .permission(.tool)),
    (#"{"kind": "permission", "target": {"kind": "robot"}}"#, .permission(.other("robot"))),
    (#"{"kind": "budget", "budget": "tokens"}"#, .budget),
    (#"{"kind": "gate", "step": "x"}"#, .gate),
    (#"{"kind": "run_start", "bot": "reviewer", "by": "lead"}"#, .runStart(bot: "reviewer")),
    (#"{"kind": "question", "about": "a mock", "choices": []}"#, .question(about: "a mock")),
    (
        #"{"kind": "done", "card": 61, "title": "x", "workflow": null, "missed": null, "starts": []}"#,
        .done(.init(card: 61))
    ),
    (
        #"{"kind": "done", "card": 61, "workflow": "feature", "missed": {"onto": "main", "again": true}}"#,
        .done(.init(card: 61, workflow: "feature", missed: .init(again: true)))
    ),
    (#"{"kind": "trust", "path": "x"}"#, .other("trust")),
    (#"{"kind": "oracle"}"#, .other("oracle")),
])
func anAskIsReadByItsKind(json: String, ask: Ask) throws {
    #expect(try read(Ask.self, json) == ask)
}

@Test func paramsAreWrittenInTheWiresNames() throws {
    let params = SubscribeParams(factory: "acme", sinceSeq: 7, deltas: true)
    let written = try JSONSerialization.jsonObject(with: Wire.encode(params)) as? NSDictionary
    #expect(written == ["factory": "acme", "since_seq": 7, "deltas": true])
}
