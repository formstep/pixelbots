import Foundation
import Repository
import Testing

@testable import ForgeWire

/// One line as forged and a phone say it to each other, without what's around
/// it (docs/spec-relay.md §5.3).
struct Fixture: CustomTestStringConvertible {
    /// `result`
    var folder: String
    /// `card.show-gets_copy`
    var name: String

    /// The method, the event's kind or the ask's, without which one of them.
    var of: String { String(name.prefix { $0 != "-" }) }
    var testDescription: String { "\(folder)/\(name)" }

    static let path = "crates/forge-proto/tests/phone/v1"

    static let all: [Fixture] = {
        let files = FileManager.default
        let root = Repository.root.appending(path: path).path
        return (try? files.contentsOfDirectory(atPath: root).sorted().flatMap { folder in
            try files.contentsOfDirectory(atPath: "\(root)/\(folder)").sorted().map {
                Fixture(folder: folder, name: $0.replacing(/\.json$/, with: ""))
            }
        }) ?? []
    }()

    func text() throws -> String {
        try Repository.text("\(Self.path)/\(folder)/\(name).json")
    }

    /// What the app reads it as. None if it has no type for it.
    var type: (any Decodable.Type)? {
        switch folder {
        case "params": params
        case "result": result
        case "ask": ApprovalInfo.self
        case "event": EventRecord.self
        case "delta": RunDelta.self
        case "error": RpcError.self
        default: nil
        }
    }

    /// What the app writes it from.
    var params: (any Codable.Type)? {
        switch of {
        case "session.hello": HelloParams.self
        case "session.subscribe": SubscribeParams.self
        case "bot.list", "project.list", "board.list", "routine.list": FactoryParams.self
        case "channel.history": HistoryParams.self
        case "channel.preview", "channel.post": PostParams.self
        case "board.show", "usage.summary": BoardParams.self
        case "card.show": CardParams.self
        case "run.list": RunsParams.self
        case "run.get", "run.cancel": RunParams.self
        case "routine.history": RoutineParams.self
        case "approval.list": ApprovalsParams.self
        case "approval.get": ApprovalParams.self
        case "approval.resolve": AnswerParams.self
        case "question.answer": ReplyParams.self
        case "result.list": ResultsParams.self
        case "result.picture": PhoneResultPictureParams.self
        case "factory.work_state", "factory.pause", "factory.resume": WorkParams.self
        default: nil
        }
    }

    private var result: (any Decodable.Type)? {
        switch of {
        case "session.hello": Hello.self
        case "session.subscribe": SubscribeResult.self
        case "session.ping": Pong.self
        case "factory.list": [FactorySummary].self
        case "bot.list": [BotInfo].self
        case "project.list": [ProjectInfo].self
        case "channel.history": [MessageInfo].self
        case "channel.preview": PostPreview.self
        case "channel.post": PostResult.self
        case "board.list": [BoardSummary].self
        case "board.show": BoardInfo.self
        case "card.show": CardDetail.self
        case "run.list": [RunSummary].self
        case "run.get": RunDetail.self
        case "run.cancel": RunSummary.self
        case "routine.list": RoutineList.self
        case "routine.history": [RoutineFire].self
        case "usage.summary": UsageSummary.self
        case "usage.limits": UsageLimits.self
        case "settings.get": MacSettings.self
        case "approval.list": [ApprovalInfo].self
        case "approval.get", "approval.resolve": ApprovalInfo.self
        // `{}`: that it was taken.
        case "question.answer": NoParams.self
        case "result.list": [ResultInfo].self
        case "result.picture": ResultPicturePiece.self
        case "factory.work_state", "factory.pause", "factory.resume": WorkState.self
        default: nil
        }
    }

    func read() throws -> any Decodable {
        let type = try #require(type, "\(testDescription) has no type in ForgeWire")
        return try Wire.decode(type, from: Data(text().utf8))
    }
}

/// What a value that was read holds.
private struct Seen {
    /// Where it has something this app doesn't know.
    var unknown: [String] = []
    /// The fields that may be missing, as `CardInfo.place`.
    var optional: Set<String> = []
    /// Those that weren't.
    var found: Set<String> = []

    mutating func take(_ value: Any, at place: String) {
        let mirror = Mirror(reflecting: value)
        if mirror.displayStyle == .enum {
            let name = mirror.children.first?.label ?? "\(value)"
            if name == "other" { unknown.append("\(place): \(value)") }
        }
        if let info = value as? ApprovalInfo, info.holdsMore {
            unknown.append("\(place): the ask holds more")
        }
        for child in mirror.children {
            let field = "\(type(of: value)).\(child.label ?? "")"
            let its = Mirror(reflecting: child.value)
            if its.displayStyle == .optional {
                optional.insert(field)
                guard let there = its.children.first else { continue }
                found.insert(field)
                take(there.value, at: field)
            } else {
                take(child.value, at: field)
            }
        }
    }
}

/// JSON with its fields in order, so that `false` isn't 0.
private func inOrder(_ json: Data) throws -> String {
    let read = try JSONSerialization.jsonObject(with: json)
    let written = try JSONSerialization.data(withJSONObject: read, options: .sortedKeys)
    return String(decoding: written, as: UTF8.self)
}

@Test func everyFolderHasFixtures() {
    #expect(
        Set(Fixture.all.map(\.folder)) == ["ask", "delta", "error", "event", "params", "result"])
}

/// One of a word or a kind the app doesn't know, or that it has no type for,
/// is one to add to ForgeWire.
@Test(arguments: Fixture.all)
func everyFixtureIsReadWhole(fixture: Fixture) throws {
    var seen = Seen()
    seen.take(try fixture.read(), at: fixture.name)
    #expect(seen.unknown == [])
}

@Test(arguments: Fixture.all.filter { $0.folder == "params" })
func paramsAreWrittenAsTheyWereRead(fixture: Fixture) throws {
    let text = Data(try fixture.text().utf8)
    let type = try #require(fixture.params, "\(fixture.name) has no type in ForgeWire")
    let written = try Wire.encode(Wire.decode(type, from: text))
    #expect(try inOrder(written) == inOrder(text))
}

/// A field that may be missing is missing, too, if its name is misspelt here
/// or Forge has another for it. So each is in some fixture, but for these,
/// which no fixture has set. One that does takes it off here.
@Test func everyFieldThatMayBeMissingIsInAFixture() throws {
    var seen = Seen()
    for fixture in Fixture.all { seen.take(try fixture.read(), at: fixture.name) }
    #expect(seen.optional.count > 50)
    #expect(
        seen.optional.subtracting(seen.found) == [
            "PostResult.note", "Was<Optional<Actor>>.now", "Plan.stale", "ProjectChange.stale",
            "BotInfo.proposesProjects", "BotInfo.proposesBots", "RoutineFire.run",
            "NewBotAsk.stale", "BotChange.stale", "RpcError.needsPassFor",
            // Only the Mac app is told them: no phone deletes a project or a bot.
            "RpcError.inTheWay", "RpcError.card", "RpcError.name", "RpcError.references",
        ])
}

/// By the word in its data, never by forged's sentence.
@Test(arguments: RpcError.Unpaired.allCases)
func whyAPhoneIsntPairedIsReadFromTheData(why: RpcError.Unpaired) throws {
    let fixture = Fixture(folder: "error", name: "forbidden-\(why.rawValue)")
    let refusal = try #require(try fixture.read() as? RpcError)
    #expect(refusal.code == RpcError.forbidden && refusal.why == .known(why))
    let other = #"{"code":7,"message":"pairing was refused on the Mac","data":{"why":"later"}}"#
    #expect(try Wire.decode(RpcError.self, from: Data(other.utf8)).why == .other("later"))
}

@Test func aSecretIsNeverPrinted() throws {
    let fixture = Fixture(folder: "params", name: "session.hello-pairing")
    let pair = try #require((try fixture.read() as? HelloParams)?.pair)
    #expect(try fixture.text().contains(pair.secret.bare))
    var dumped = ""
    dump(pair, to: &dumped)
    for printed in ["\(pair)", "\(pair.secret)", String(reflecting: pair), dumped] {
        #expect(!printed.contains(pair.secret.bare))
    }
}
