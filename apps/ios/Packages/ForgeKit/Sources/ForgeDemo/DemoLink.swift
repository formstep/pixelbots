import ForgeLink
import ForgeWire
import Foundation

/// The made-up factory of the mockups behind `Link`, for a look without a
/// Mac, for tests and for pictures. Its answers are the files in
/// `Factories/`, in the wire's shape and read by the wire's types. Only the
/// boards are made here, each of the factory's one list of cards, and its
/// chats are told apart.
public final class DemoLink: Link {
    public let states: AsyncStream<LinkState>
    public let notes: AsyncStream<Note>

    private let state: AsyncStream<LinkState>.Continuation
    private let note: AsyncStream<Note>.Continuation
    private let factories: [FactorySummary]
    /// By factory and method, each answer as it is on the wire.
    private let answers: [String: [String: Data]]

    /// What the mockups' Mac is called.
    private static let mac = Hello(mac: "studio-mac")
    /// The newest event before the phone first came.
    private static let before = 900

    public init() {
        (states, state) = AsyncStream.makeStream()
        (notes, note) = AsyncStream.makeStream()
        let list = Self.file("factories")
        factories = list.flatMap { try? Wire.decode([FactorySummary].self, from: $0) } ?? []
        let ids = factories.map(\.id)
        answers = Dictionary(uniqueKeysWithValues: ids.map { ($0, Self.answers(of: $0)) })
            .merging(["": ["factory.list": list ?? Data()]]) { ours, _ in ours }
    }

    public func connect() {
        state.yield(.connecting)
        state.yield(.open(Self.mac))
    }

    public func close() {
        state.yield(.closed(.left))
    }

    public func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        _ method: ForgeWire.Method, _ params: P
    ) async throws -> R {
        do {
            let asked = try Wire.decode(Asked.self, from: Wire.encode(params))
            let answer = try answer(to: method, asked)
            return try Wire.decode(R.self, from: answer)
        } catch let error as LinkError {
            throw error
        } catch {
            throw LinkError.noAnswer
        }
    }

    /// The params any method may have that change the answer.
    private struct Asked: Decodable {
        var factory: String?
        var project: String?
        var channel: String?
        var sinceSeq: Int?
    }

    private func answer(to method: ForgeWire.Method, _ asked: Asked) throws -> Data {
        guard method != .factoryList else { return try known("", method.rawValue) }
        let id = asked.factory ?? ""
        guard let factory = factories.first(where: { $0.id == id }) else {
            throw refused("there's no factory \(id) on this Mac")
        }
        guard factory.state == .known(.ok) else {
            throw refused(factory.problem ?? "not loaded")
        }
        switch method {
        case .subscribe:
            let last = news(of: id, after: asked.sinceSeq ?? Self.before)
            return try Wire.encode(SubscribeResult(factory: id, lastSeq: last))
        case .boardShow:
            return try known(id, Self.board(asked.project ?? ""))
        case .channelHistory:
            // Nothing was said in the others.
            return answers[id]?[Self.chat(asked.channel ?? "")] ?? Data("[]".utf8)
        default:
            return try known(id, method.rawValue)
        }
    }

    private func known(_ factory: String, _ key: String) throws -> Data {
        guard let answer = answers[factory]?[key] else {
            throw LinkError.noAnswer
        }
        return answer
    }

    private func refused(_ words: String) -> LinkError {
        .refused(RpcError(code: RpcError.invalidFactory, message: words))
    }

    /// Sends what happened in acme just after the phone came: something new
    /// in one of its projects. Gives the newest event there was before.
    private func news(of factory: String, after seq: Int) -> Int {
        guard factory == "acme" else { return seq }
        let new = EventRecord(
            seq: Self.before + 1, factory: factory, kind: "message.posted",
            subject: "channel:csv-export")
        if new.seq > seq {
            note.yield(.event(new))
        }
        return seq
    }

    // MARK: The files

    private static func file(_ name: String) -> Data? {
        let url = Bundle.module.url(forResource: name, withExtension: "json")
        return url.flatMap { try? Data(contentsOf: $0) }
    }

    private static func board(_ project: String) -> String {
        "board.show/\(project)"
    }

    private static func chat(_ channel: String) -> String {
        "channel.history/\(channel)"
    }

    private static func answers(of factory: String) -> [String: Data] {
        guard let data = file(factory),
            let file = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return [:] }
        var answers = file.compactMapValues { try? JSONSerialization.data(withJSONObject: $0) }
        let boards = file[Method.boardShow.rawValue] as? [String: Any] ?? [:]
        let cards = boards["cards"] as? [[String: Any]] ?? []
        for project in file[Method.projectList.rawValue] as? [[String: Any]] ?? [] {
            guard let name = project["name"] as? String else { continue }
            let its = cards.filter { $0["project"] as? String == name }
            let shown = boards.merging(["project": name, "cards": its]) { $1 }
            answers[board(name)] = try? JSONSerialization.data(withJSONObject: shown)
        }
        let chats = file[Method.channelHistory.rawValue] as? [String: Any] ?? [:]
        for (channel, messages) in chats {
            answers[chat(channel)] = try? JSONSerialization.data(withJSONObject: messages)
        }
        return answers
    }

    private typealias Method = ForgeWire.Method
}

extension WallClock {
    /// The mockups' time, 10:44 on Thursday 24 December 2026, going on from
    /// there.
    public static func demo() -> WallClock {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .gmt
        let start = Date(timeIntervalSince1970: 1_798_109_040)
        let made = Date()
        return WallClock(calendar: calendar) { start + Date().timeIntervalSince(made) }
    }
}
