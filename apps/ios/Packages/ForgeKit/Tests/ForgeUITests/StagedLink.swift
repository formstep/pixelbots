import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The made-up factory with some answers changed, refused or never given.
final class StagedLink: Link {
    typealias Method = ForgeWire.Method

    let states: AsyncStream<LinkState>
    let notes: AsyncStream<Note>
    private let state: AsyncStream<LinkState>.Continuation
    private let demo = DemoLink()
    private let answers: [Method: String]
    private let held: Set<Method>
    private let refused = Mutex<[Method: String]>([:])

    /// `answers` are JSON as it is on the wire. Unless `isWriting`, no bot is
    /// at a reply.
    init(answers: [Method: String] = [:], held: Set<Method> = [], isWriting: Bool = true) {
        (states, state) = AsyncStream.makeStream()
        let (all, some) = (demo.notes, AsyncStream<Note>.makeStream())
        notes = isWriting ? all : some.stream
        if !isWriting {
            Task {
                for await note in all {
                    if case .delta = note { continue }
                    some.continuation.yield(note)
                }
            }
        }
        (self.answers, self.held) = (answers, held)
    }

    /// developer's run on #61 has ended by itself, and Forge asks whether the
    /// card is done.
    static let finished: [Method: String] = [
        .approvalList: """
        [{"id": 31, "status": "pending", "run": 151, "requested_by": "developer",
          "channel": "#61", "created_at_ms": 1798109000000,
          "ask": {"kind": "done", "card": 61, "title": "Export endpoint GET /orders.csv",
                  "starts": []}}]
        """,
        .cardShow: """
        {"card": {"number": 61, "column": "in_progress", "title": "Export endpoint GET /orders.csv",
                  "project": "csv-export", "priority": "normal", "assignee": {"bot": "developer"},
                  "created_at_ms": 1798100000000, "updated_at_ms": 1798109000000,
                  "run": {"number": 151, "bot": "developer", "status": "completed"}},
         "description_by": "you"}
        """,
        .channelHistory: """
        [{"seq": 1, "id": "m", "channel": "#61", "ts_ms": 1798109000000, "author": "developer",
          "author_kind": "bot", "approval": null, "text": "The export streams."}]
        """, .runList: "[]",
        .channelPreview: """
        {"mentioned": false, "channel": "#61", "runs": [{"bot": "developer", "card": 61}],
         "note": null, "unknown_mentions": []}
        """,
    ]

    /// The same card, whose work didn't come in twice in a row.
    static let missed = finished.merging([
        .approvalList: finished[.approvalList]!.replacing(
            #""starts": []"#, with: #""starts": [], "missed": {"again": true}"#)
    ]) { $1 }

    func connect() { state.yield(.open(Hello(mac: "studio-mac"))) }
    func close() { state.yield(.closed(.left)) }
    func lose(_ why: Why) { state.yield(.closed(why)) }
    /// From now on forged refuses it, in these words.
    func refuse(_ method: Method, _ words: String) { refused.withLock { $0[method] = words } }

    func call<P: Encodable & Sendable, R: Decodable & Sendable>(
        _ method: Method, _ params: P
    ) async throws -> R {
        if held.contains(method) {
            try await Task.sleep(for: .seconds(3_600))
        }
        if let words = refused.withLock({ $0[method] }) {
            throw LinkError.refused(RpcError(code: RpcError.invalidFactory, message: words))
        }
        if let answer = answers[method] {
            do {
                return try Wire.decode(R.self, from: Data(answer.utf8))
            } catch {
                throw LinkError.unreadable
            }
        }
        return try await demo.call(method, params)
    }
}

/// The app on the made-up factory, as it stands in the mockups.
@MainActor
struct Demo {
    let session: Session
    let store: FactoryStore

    /// `project` is the one that's open; none is the main one.
    init(
        factory: String = "acme", project: String? = nil, link: any Link = DemoLink()
    ) async throws {
        session = Session(link: link, clock: .demo(), grace: .zero)
        session.start()
        try await until { [session] in
            session.shown?.hasNews(in: "csv-export") == true
        }
        await session.settled()
        session.choose(factory)
        store = try #require(session.shown)
        let open = project ?? store.busyProjects.first?.name
        store.show([.boards, .routines, .usage])
        if let open { store.show([.board(project: open), .newest(in: open)]) }
        await session.settled()
        store.show(store.boardsOfRuns)
        await session.settled()
    }

    func seen(isAway: Bool = false) -> Seen {
        let clock = session.clock
        return Seen(store, at: Moment(clock.now(), calendar: clock.calendar), isAway: isAway)
    }
}

@MainActor
func until(_ isSo: () throws -> Bool) async throws {
    // A `for` with `where` would go on asking once it's so.
    for _ in 0..<2_000 {
        if try isSo() { return }
        try await Task.sleep(for: .milliseconds(1))
    }
    try #require(try isSo(), "it never came")
}
