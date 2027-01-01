import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeUI

/// The made-up factory with some answers changed, refused or held back.
final class StagedLink: Link {
    typealias Method = ForgeWire.Method

    let states: AsyncStream<LinkState>
    let notes: AsyncStream<Note>
    /// As the relay's link, if a test says so.
    let writesOnce: Bool
    let answerMeans: AnswerMeans
    private let state: AsyncStream<LinkState>.Continuation
    private let demo = DemoLink()
    private let answers: Mutex<[Method: String]>
    private let held: Mutex<Set<Method>>
    private let refused = Mutex<[Method: String]>([:])
    private let asked = Mutex<[(method: Method, params: Data)]>([])

    /// `answers` are JSON as it is on the wire. Unless `isWriting`, no bot is
    /// at a reply.
    init(
        answers: [Method: String] = [:], held: Set<Method> = [], isWriting: Bool = true,
        writesOnce: Bool = false, answerMeans: AnswerMeans = .none
    ) {
        (self.writesOnce, self.answerMeans) = (writesOnce, answerMeans)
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
        self.answers = Mutex(answers)
        self.held = Mutex(held)
    }

    static let isDone = """
        {"kind": "done", "card": 83, "title": "Semicolons, not commas", "works_on": "backend-developer", "starts": []}
        """

    /// backend-developer's run on #83 has ended by itself, and Forge asks whether the
    /// card is done.
    static let finished: [Method: String] = [
        .approvalList: """
        [{"id": 31, "status": "pending", "run": 151, "requested_by": "backend-developer",
          "channel": "#83", "created_at_ms": 1798109000000,
          "ask": {"kind": "done", "card": 83, "title": "Semicolons, not commas",
                  "starts": []}}]
        """,
        .cardShow: """
        {"card": {"number": 83, "column": "in_progress", "title": "Semicolons, not commas",
                  "project": "shop", "priority": "normal", "assignee": {"bot": "backend-developer"},
                  "created_at_ms": 1798100000000, "updated_at_ms": 1798109000000,
                  "standing": "finished",
                  "run": {"number": 151, "bot": "backend-developer", "status": "completed"}},
         "description_by": "you"}
        """,
        .channelHistory: """
        [{"seq": 1, "id": "m", "channel": "#83", "ts_ms": 1798109000000, "author": "backend-developer",
          "author_kind": "bot", "approval": null, "text": "The export writes semicolons."}]
        """, .runList: "[]",
        .channelPreview: """
        {"mentioned": false, "channel": "#83", "runs": [{"bot": "backend-developer", "card": 83}],
         "note": null, "unknown_mentions": []}
        """,
    ]

    /// The same card, whose work didn't come in twice in a row.
    static let missed = finished.merging([
        .cardShow: finished[.cardShow]!.replacing(
            #""standing": "finished""#, with: #""standing": "didnt_come_in""#),
        .approvalList: finished[.approvalList]!.replacing(
            #""starts": []"#, with: #""starts": [], "missed": {"onto": "main", "why": "gone", "at_ms": 7, "again": true}"#)
    ]) { $1 }

    func connect() { state.yield(.open(Hello(mac: "studio-mac"))) }
    func close() { state.yield(.closed(.left)) }
    func lose(_ why: Why) { state.yield(.closed(why)) }
    /// From now on forged answers it with this.
    func answer(_ method: Method, _ json: String) { answers.withLock { $0[method] = json } }
    func hold(_ method: Method) { held.withLock { _ = $0.insert(method) } }
    /// What was held back is answered, and from now on at once.
    func release(_ method: Method) { held.withLock { _ = $0.remove(method) } }
    /// From now on forged refuses it, in these words.
    func refuse(_ method: Method, _ words: String) { refused.withLock { $0[method] = words } }

    /// Everything it was called for.
    var calls: [Method] { asked.withLock { $0.map(\.method) } }
    /// The messages it was given to post.
    var posts: [PostParams] { get throws { try given(.channelPost) } }
    /// Those it was asked about before.
    var previews: [PostParams] { get throws { try given(.channelPreview) } }

    private func given(_ method: Method) throws -> [PostParams] {
        try asked.withLock { all in
            try all.filter { $0.method == method }
                .map { try Wire.decode(PostParams.self, from: $0.params) }
        }
    }

    func call(_ method: Method, _ params: Data) async throws -> Data {
        asked.withLock { $0.append((method, params)) }
        while held.withLock({ $0.contains(method) }) {
            try await Task.sleep(for: .milliseconds(20))
        }
        if let words = refused.withLock({ $0[method] }) {
            throw LinkError.refused(RpcError(code: RpcError.invalidFactory, message: words))
        }
        if let answer = answers.withLock({ $0[method] }) { return Data(answer.utf8) }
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
            session.shown?.hasNews(in: "shop") == true
        }
        await session.settled()
        session.choose(factory)
        store = try #require(session.shown)
        let open = project ?? store.busyProjects.first?.name
        store.show(store.busyBoards.union([
            .boards, .routines, .usage, .newest(in: Leader.everyones),
        ]))
        if let open { store.show([.board(project: open), .newest(in: open)]) }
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
