import AskSamples
import Foundation
import Testing

@testable import ForgeWire

@Test(arguments: Asks.all.keys.sorted())
func anAskIsReadWhole(kind: String) throws {
    for ask in try #require(Asks.all[kind]) {
        let info = try Asks.info(ask)
        #expect(!info.holdsMore, "\(ask)")
        if case .other = info.ask { Issue.record("wasn't read: \(ask)") }
        if case .permission(let permission) = info.ask, case .other = permission.target {
            Issue.record("wasn't read: \(ask)")
        }
    }
}

/// Wherever in it a newer Forge puts something, the app says that it can't
/// show all of it.
@Test(arguments: Asks.all.keys.sorted())
func anAskWithAFieldTheAppDoesntKnowSaysSo(kind: String) throws {
    let more = try Asks.withOneMore(kind)
    #expect(more.count >= 1)
    for ask in more { #expect(try Asks.info(ask).holdsMore, "\(ask)") }
}

@Test func aWordTheAppDoesntKnowIsMoreToo() throws {
    let rename = Asks.permission(#"{"kind": "file", "op": "rename", "path": "a"}"#)
    #expect(try Asks.info(rename).holdsMore)
    let robot = try Asks.info(Asks.permission(#"{"kind": "robot"}"#))
    #expect(robot.holdsMore)
    guard case .permission(let asked) = robot.ask else { return #expect(Bool(false)) }
    #expect(asked.target == .other("robot") && asked.reason == "why")
}

/// Where a value is one of several shapes, one it doesn't know is more, and
/// the rest of the ask still shows.
@Test(arguments: [
    Asks.permission(Asks.move(to: #""sold""#)),
    Asks.permission(Asks.move(to: #"{"id": "sent", "name": "Sent", "as": "sold"}"#)),
    Asks.permission(Asks.move(from: #""sold""#, to: #""done""#)),
    Asks.permission(Asks.move(to: #""ready""#, assignee: #""everyone""#)),
    Asks.permission(Asks.move(to: #""ready""#, assignee: #"{"team": "web"}"#)),
    Asks.done(branch: Asks.branch(Asks.comesIn(yours: #""stashed""#))),
    Asks.done(branch: Asks.branch(Asks.comesIn(yours: #"{"stashed": "x"}"#))),
    Asks.done(branch: Asks.branch(Asks.comesIn(yours: #"{"stashed": {"at": 1}}"#))),
    Asks.done(missed: Asks.missed(#""paused""#)),
    Asks.done(missed: Asks.missed(#"{"paused": {"by": "you"}}"#)),
])
func aShapeTheAppDoesntKnowIsMoreToo(ask: String) throws {
    let info = try Asks.info(ask)
    #expect(info.holdsMore)
    if case .other = info.ask { Issue.record("the rest of it doesn't show") }
}

/// One that can't be read at all doesn't take the others with it.
@Test func aValueOfAnotherTypeIsMoreToo() throws {
    let odd = Asks.permission(#"{"kind": "file", "op": {"rename": "b"}, "path": "a"}"#)
    let info = try Asks.info(odd)
    #expect(info.holdsMore && info.ask == .other("permission"))
    #expect(try Asks.info(#"{"kind": "budget", "budget": {"x": 1}, "reached": "x", "more": "x"}"#).holdsMore)
}

/// Never left out by forged, so without it the ask can't be read, and stands
/// as something new. The others in the list still show.
@Test func aMoveThatDoesntSayWhatItStartsIsNotGuessedAt() throws {
    let whole = Asks.move(to: #""done""#, starts: "[]")
    let move = whole.replacing(#""starts": [],"#, with: "")
    try #require(move != whole)
    #expect(try Asks.info(Asks.permission(move)).ask == .other("permission"))
    #expect(try Asks.info(#"{"kind": "oracle", "x": 1}"#).ask == .other("oracle"))
    #expect(try Asks.info(#"{"kind": "oracle", "x": 1}"#).holdsMore)
}
