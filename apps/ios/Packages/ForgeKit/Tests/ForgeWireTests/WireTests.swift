import Foundation
import Testing

@testable import ForgeWire

private func read<Value: Decodable>(_ type: Value.Type, _ json: String) throws -> Value {
    try Wire.decode(type, from: Data(json.utf8))
}

private let run = """
    {"number": 152, "id": "r1", "bot": "ops", "channel": "@ops", "status": "waiting",
     "wait_reason": "provider", "standing": "waits_for_claude", "authorization": "you", "mode": "interactive",
     "created_at_ms": 1, "updated_at_ms": 2, "error": null, "tokens_in": 1, "tokens_out": 2,
     "project": "shop", "card": 62, "tainted": false, "taint_sources": [], "routine": null,
     "asked": "x", "said": null}
    """

@Test func aRunReadsAsForgedSendsIt() throws {
    let run = try read(RunSummary.self, run)
    #expect(run.number == 152)
    #expect(run.standing == .known(.waitsForClaude))
    #expect(run.createdAtMs == 1)
    #expect(run.card == 62)
}

/// As crates/forge-proto/src/methods.rs has it.
@Test func aBotReadsAsForgedSendsIt() throws {
    let qa = """
        {"id": "qa", "name": "QA", "description": "Tests.", "face": {"shape": 5, "hue": 2},
         "status": "running", "standing": "working", "run": 7, "notes": 0,
         "proposes_projects": true}
        """
    #expect(
        try read(BotInfo.self, qa)
            == BotInfo(
                id: "qa", name: "QA", description: "Tests.", face: Face(shape: 5, hue: 2),
                standing: .known(.working), run: 7, proposesProjects: true))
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
    let answer = try message("forge", #"{"answers": {"id": 1}}"#).approval
    #expect(answer?.asks == nil && answer?.answers == ApprovalNotice.Answered(id: 1))
}

@Test func aFieldAndAWordFromANewerForgeAreNoError() throws {
    let newer = run.replacing("\"waiting\"", with: "\"dreaming\"")
        .replacing("\"waits_for_claude\"", with: "\"has_coffee\"")
        .replacing("\"mode\"", with: "\"mood\": {\"deep\": [1, null]}, \"mode\"")
    let read = try read(RunSummary.self, newer)
    #expect(read.status == .other("dreaming"))
    #expect(read.status.text == "dreaming")
    #expect(read.standing == .other("has_coffee"))
}

/// Of what's under way only the card before it is said, and a kind the app
/// doesn't know takes no card with it.
@Test(arguments: [
    (#"{"after": 81}"#, 81), (#"{"checking": "cargo test"}"#, nil), (#""soon""#, nil),
    (#"{"after": "a while"}"#, nil), ("null", nil),
])
func whatComesInSaysWhatsBeforeIt(now: String, after: Int?) throws {
    let coming = #"{"onto": "main", "folder": "/shop", "files": "along", "now": \#(now)}"#
    #expect(try read(Coming.self, coming).after == after)
    #expect(try read(Coming.self, #""now""#).after == nil)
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

/// A Mac that doesn't say whether a card is tainted isn't one that says no.
@Test(arguments: [(#", "tainted": true"#, true), (#", "tainted": false"#, false), ("", nil)])
func aCardSaysWhetherItsTainted(json: String, tainted: Bool?) throws {
    let detail = try read(
        CardDetail.self,
        """
        {"card": {"number": 91, "column": "ready", "title": "Faster search",
                  "priority": "normal", "updated_at_ms": 1},
         "description_by": {"bot": "lead"}\(json)}
        """)
    #expect(detail.tainted == tainted)
    #expect(detail.descriptionBy == .bot("lead"))
}

@Test(arguments: [
    (#"{"kind": "bot", "bot": "qa"}"#, RoutineAction.bot("qa")),
    (#"{"kind": "workflow", "workflow": "heal"}"#, .workflow("heal")),
    (#"{"kind": "script", "path": "x"}"#, .other("script")),
])
func whatARoutineStartsReadsByItsKind(json: String, action: RoutineAction) throws {
    #expect(try read(RoutineAction.self, json) == action)
}

@Test func paramsAreWrittenInTheWiresNames() throws {
    let params = SubscribeParams(factory: "acme", sinceSeq: 7, deltas: true)
    let written = try JSONSerialization.jsonObject(with: Wire.encode(params)) as? NSDictionary
    #expect(written == ["factory": "acme", "since_seq": 7, "deltas": true])
}
