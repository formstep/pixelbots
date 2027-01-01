import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Synchronization

/// The made-up factory of the mockups behind `Link`, for a look without a
/// Mac, for tests and for pictures. Its answers are the files in
/// `Factories/`, in the wire's shape and read by the wire's types. The
/// boards are made here, each of the factory's one list of cards, and its
/// chats go on: what you write is there, and a bot answers it from a script.
public final class DemoLink: DeskLink {
    public let states: AsyncStream<LinkState>
    public let notes: AsyncStream<Note>

    private let state: AsyncStream<LinkState>.Continuation
    private let note: AsyncStream<Note>.Continuation
    private let factories: [FactorySummary]
    /// By factory and method, each answer as it is on the wire. The Mac's own
    /// have no factory.
    private let answers: [String: [String: Data]]
    private let desks: [String: DemoDesk]
    private let schedules = Mutex<[String: Data]>([:])
    private let chats: Mutex<[String: DemoChats]>
    /// Between two pieces of a reply.
    private let pace: Duration
    /// Until a phone asks to be let in, and until you've signed in somewhere.
    private let others: @Sendable () async throws -> Void
    private let clock: WallClock
    /// The asks you answered, by factory.
    private let answered = Mutex<[String: Set<Int>]>([:])
    /// The projects you deleted, by factory.
    private let deleted = Mutex<[String: Set<String>]>([:])
    /// And the bots.
    private let deletedBots = Mutex<[String: DemoGone]>([:])

    /// What the mockups' Mac is called.
    private static let mac = Hello(mac: "studio-mac", signedAnswers: true)
    /// It signs without Face ID, as no Mac hears of it.
    private let key = DemoKey()
    public var answerMeans: AnswerMeans { .signed(by: key) }
    /// The newest event before the phone first came.
    private static let before = 900

    /// Whether what its bots did before yesterday is there too: the mockups
    /// are of a factory without it.
    private let hasPast: Bool

    public init(
        pace: Duration = .milliseconds(70), clock: WallClock = .demo(), hasPast: Bool = false,
        others: @escaping @Sendable () async throws -> Void = { try await Task.sleep(for: .seconds(6)) }
    ) {
        self.hasPast = hasPast
        (self.pace, self.clock, self.others) = (pace, clock, others)
        (states, state) = AsyncStream.makeStream()
        (notes, note) = AsyncStream.makeStream()
        let list = Self.file("factories")
        factories = list.flatMap { try? Wire.decode([FactorySummary].self, from: $0) } ?? []
        let ids = factories.map(\.id)
        let macs = Self.answers(in: Self.file("limits"))
            .merging([Method.factoryList.rawValue: list ?? Data()]) { $1 }
        answers = Dictionary(uniqueKeysWithValues: ids.map { ($0, Self.answers(of: $0)) })
            .merging(["": macs]) { $1 }
        desks = Dictionary(
            uniqueKeysWithValues: ids.map { ($0, DemoDesk(Self.file("\($0)-desk"))) })
        chats = Mutex(Dictionary(uniqueKeysWithValues: ids.map { ($0, Self.chats(of: $0)) }))
    }

    public func connect() {
        state.yield(.connecting)
        state.yield(.open(Self.mac))
    }

    public func close() {
        state.yield(.closed(.left))
    }

    public func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        if [.resultList, .resultPicture].contains(method) {
            let asked = try Wire.decode(DemoDesk.Asked.self, from: params)
            guard let desk = desks[asked.factory ?? factories.first?.id ?? ""] else {
                throw LinkError.unreadable
            }
            let factory = asked.factory ?? factories.first?.id ?? ""
            let done = Set(cards(of: factory).filter { $0.column == .known(.done) }.map(\.number))
            return try desk.result(to: method, asked, done: done)
        }
        do {
            return try answer(to: method, Wire.decode(Asked.self, from: params))
        } catch let error as LinkError {
            throw error
        } catch {
            throw LinkError.unreadable
        }
    }

    public func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        guard let asked = try? Wire.decode(DemoDesk.Asked.self, from: params),
            let desk = desks[asked.factory ?? factories.first?.id ?? ""]
        else { throw LinkError.unreadable }
        // Long enough to see the code.
        if [.phonePairWait, .serverConnectWait].contains(method) { try await others() }
        if [.projectDeletion, .projectDelete].contains(method) {
            let (project, factory) = (asked.name ?? "", asked.factory ?? "")
            let files = desk.countFiles(of: project)
            return try delete(project, files: files, in: factory, isAsked: method == .projectDeletion)
        }
        if [.botDeletion, .botDelete].contains(method) {
            let (bot, factory) = (asked.bot ?? "", asked.factory ?? "")
            let memories = desk.countMemories(of: bot)
            return try delete(bot: bot, memories: memories, in: factory, isAsked: method == .botDeletion)
        }
        if [.routineOn, .routineOff, .routinesPause, .routinesResume].contains(method), let id = asked.factory {
            let original = try known(id, Method.routineList.rawValue)
            try schedules.withLock { schedules in
                schedules[id] = try DemoDesk.schedule(schedules[id] ?? original, method, asked, now: now)
            }
            return Data("{}".utf8)
        }
        return try desk.answer(to: method, asked)
    }

    private func conflict(_ words: String, _ reason: RpcError.InTheWay) -> LinkError {
        LinkError.refused(RpcError(code: RpcError.conflict, message: words, inTheWay: .known(reason)))
    }

    /// The same for a bot.
    private func delete(bot id: String, memories: Int, in factory: String, isAsked: Bool) throws -> Data {
        let gone = deletedBots.withLock { $0[factory] ?? DemoGone() }
        let bots = try gone.without(known(factory, Method.botList.rawValue), to: .botList)
        guard let bot = try Wire.decode([BotInfo].self, from: bots).first(where: { $0.id == id }) else {
            throw refused("there's no bot `\(id)`")
        }
        if its(factory, \.lead) == id {
            throw conflict(
                "`\(id)` can't be deleted yet: it leads the factory: make another bot the lead first, as "
                    + "`default_bot` under `[chat]` in forge.toml", .lead)
        }
        if let run = its(factory, \.runs).first(where: { $0.isActive && $0.bot == id }) {
            throw conflict(
                "`\(id)` can't be deleted yet: its run #\(run.number) (\(run.status)) isn't over: let it end first, "
                    + "or end it with `pixelbots run cancel \(run.number)`", .run)
        }
        let list = try Wire.decode([ProjectInfo].self, from: projects(Method.projectList, in: factory))
        let cards = cards(of: factory).filter { card in
            card.assignee == .bot(id) && card.column != .known(.done) && !isDeleted(card.project, in: factory)
        }
        if !isAsked {
            deletedBots.withLock { $0[factory, default: DemoGone()].add(bot) }
            for (kind, subject) in [("bot.deleted", "factory"), ("factory.loaded", "factory")]
                + cards.map({ ("card.changed", "card:\($0.number)") })
            {
                say(kind, subject, in: factory, seq: its(factory) { $0.happened() })
            }
        }
        return try JSONSerialization.data(withJSONObject: [
            "bot": id, "folder": "bots/\(id)", "committed": true, "uncommitted": false,
            "memories": memories, "backups": memories > 0, "cards": cards.count,
            "projects": list.filter { $0.bots.contains(id) }.map(\.name),
        ])
    }

    /// What goes with a project, and unless that's all that `isAsked`, it goes.
    /// In forged's words where it can't.
    private func delete(_ name: String, files: Int, in factory: String, isAsked: Bool) throws -> Data {
        let list = try Wire.decode([ProjectInfo].self, from: projects(Method.projectList, in: factory))
        guard let project = list.first(where: { $0.name == name }) else {
            throw refused("there's no project `\(name)`")
        }
        if project.main {
            throw conflict(
                "`\(name)` is the main project, which takes the work that names no other, so it can't be deleted",
                .main)
        }
        let cards = cards(of: factory).filter { $0.project == name }
        if let run = its(factory, \.runs).first(where: { run in
            run.isActive && cards.contains { $0.number == run.card }
        }) {
            throw conflict(
                "`\(name)` can't be deleted yet: run #\(run.number) (\(run.status)) still works in it: let it end "
                    + "first, or end it with `pixelbots run cancel \(run.number)`", .run)
        }
        if !isAsked {
            deleted.withLock { _ = $0[factory, default: []].insert(name) }
            say("project.deleted", "factory", in: factory, seq: its(factory) { $0.happened() })
        }
        return try JSONSerialization.data(withJSONObject: [
            "name": name, "cards": cards.count, "open": project.open, "files": files,
        ])
    }

    /// The projects or the boards, without those you deleted.
    private func projects(_ method: ForgeWire.Method, in factory: String) throws -> Data {
        let gone = deleted.withLock { $0[factory] ?? [] }
        let all = try known(factory, method.rawValue)
        guard !gone.isEmpty else { return all }
        let list = try JSONSerialization.jsonObject(with: all) as? [[String: Any]] ?? []
        let left = list.filter { its in
            !gone.contains((its["name"] ?? its["project"]) as? String ?? "")
        }
        return try JSONSerialization.data(withJSONObject: left)
    }

    private func isDeleted(_ project: String?, in factory: String) -> Bool {
        guard let project else { return false }
        return deleted.withLock { $0[factory]?.contains(project) == true }
    }

    /// What still waits for you.
    private func asks(in factory: String) throws -> [Any] {
        let all = try JSONSerialization.jsonObject(with: known(factory, Method.approvalList.rawValue))
        let gone = answered.withLock { $0[factory] ?? [] }
        return ((all as? [Any] ?? []) + (hasPast ? desks[factory]?.asks ?? [] : []))
            .filter { ask in ((ask as? [String: Any])?["id"] as? Int).map { !gone.contains($0) } ?? true }
    }

    /// As forged does it, for an answer that's signed. The Mac app beside its
    /// forged signs none.
    private func check(_ asked: Asked, in factory: String) throws {
        guard let signed = asked.signed else { return }
        let refused = { (code: Int, words: String) in
            LinkError.refused(RpcError(code: code, message: words))
        }
        let ask = try asks(in: factory).compactMap { $0 as? [String: Any] }
            .first { $0["id"] as? Int == asked.id }
        guard let ask, let id = asked.id else {
            throw refused(RpcError.conflict, "approval \(asked.id ?? 0) is already answered")
        }
        guard signed.shown == ask["shown"] as? String else {
            throw refused(RpcError.conflict, "the ask changed since it was shown; look again")
        }
        guard let answer = asked.answer.flatMap(AnswerParams.Answer.init(rawValue:)),
            let request = asked.requestId.flatMap(UUID.init(uuidString:)),
            key.signed(
                signed.signature,
                for: ToSign(
                    factory: factory, ask: id, answer: answer, shown: signed.shown,
                    requestId: request))
        else { throw refused(RpcError.forbidden, "the answer's signature doesn't match") }
    }

    private func take(_ ask: Int?, in factory: String) {
        guard let ask else { return }
        answered.withLock { _ = $0[factory, default: []].insert(ask) }
        say("approval.resolved", "approval:\(ask)", in: factory, seq: its(factory) { $0.happened() })
    }

    /// The params any method may have that change the answer.
    private struct Asked: Decodable {
        var factory: String?
        var project: String?
        var channel: String?
        var sinceSeq: Int?
        var deltas: Bool?
        var before: Int?
        var limit: Int?
        var text: String?
        var run: Int?
        var number: Int?
        var id: Int?
        var name: String?
        /// The Mac app's are more than a phone's.
        var answer: String?
        var requestId: String?
        var signed: AnswerParams.Signed?
    }

    /// Without the bots you deleted, where one was.
    private func answer(to method: ForgeWire.Method, _ asked: Asked) throws -> Data {
        let answer = try asItWas(method, asked)
        let gone = deletedBots.withLock { $0 }
        if method == .factoryList { return try gone.isEmpty ? answer : DemoGone.named(gone, in: answer) }
        guard let gone = gone[asked.factory ?? ""],
            [.botList, .projectList, .boardShow, .cardShow].contains(method)
        else { return answer }
        return try gone.without(answer, to: method)
    }

    private func asItWas(_ method: ForgeWire.Method, _ asked: Asked) throws -> Data {
        if let macs = answers[""]?[method.rawValue] { return macs }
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
            if asked.deltas == true { goOn(in: id) }
            return try Wire.encode(SubscribeResult(factory: id, lastSeq: last))
        case .projectList, .boardList:
            return try projects(method, in: id)
        case .boardShow:
            guard !isDeleted(asked.project, in: id) else {
                throw refused("there's no project `\(asked.project ?? "")`")
            }
            return try known(id, Self.board(asked.project ?? ""))
        case .channelHistory:
            return try Wire.encode(
                its(id) {
                    $0.history(
                        asked.channel ?? "", before: asked.before, limit: asked.limit ?? 50)
                })
        case .channelPreview:
            let cards = cards(of: id)
            return try Wire.encode(
                its(id) { $0.plan(asked.text ?? "", in: asked.channel ?? "", cards: cards) })
        case .channelPost:
            return try Wire.encode(post(asked.text ?? "", to: asked.channel ?? "", in: id))
        case .runList:
            return try Wire.encode(its(id, \.runs) + (hasPast ? past(of: id) : []))
        case .runGet:
            let all = its(id, \.runs) + (hasPast ? past(of: id) : [])
            guard let run = all.first(where: { $0.number == asked.run }) else {
                throw refused("there's no run #\(asked.run ?? 0)")
            }
            return try Wire.encode(
                DemoDetail(run: run, steps: its(id) { $0.steps[run.number] ?? [] }))
        case .routineList:
            if let changed = schedules.withLock({ $0[id] }) { return changed }
            return try known(id, method.rawValue)
        case .routineHistory:
            return try known(id, Self.fires(asked.name ?? ""))
        case .runCancel:
            return try Wire.encode(stop(asked.run ?? 0, in: id))
        case .cardShow:
            let its = cards(of: id).first { $0.number == asked.number }
            guard let card = answers[id]?[Self.card(asked.number ?? 0)], !isDeleted(its?.project, in: id) else {
                throw refused("there's no card #\(asked.number ?? 0)")
            }
            return card
        case .factoryWorkState:
            return Data(#"{"paused_at_ms":null}"#.utf8)
        case .approvalList:
            return try JSONSerialization.data(withJSONObject: asks(in: id))
        case .approvalResolve, .questionAnswer:
            try check(asked, in: id)
            take(asked.id, in: id)
            return Data("{}".utf8)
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
            subject: "channel:shop")
        if new.seq > seq {
            note.yield(.event(new))
        }
        return seq
    }

    // MARK: Its chats

    private func its<Value: Sendable>(
        _ factory: String, _ take: (inout DemoChats) -> sending Value
    ) -> Value {
        chats.withLock { chats in
            take(&chats[factory, default: DemoChats(file: nil, bots: [], lead: nil, seq: 0)])
        }
    }

    private var now: Int { Int(clock.now().timeIntervalSince1970 * 1_000) }

    private func cards(of factory: String) -> [CardInfo] {
        struct Cards: Decodable { var cards: [CardInfo] }
        let file = answers[factory]?[Method.boardShow.rawValue]
        return file.flatMap { try? Wire.decode(Cards.self, from: $0).cards } ?? []
    }

    /// A run for each card that's done and has none among the newest.
    private func past(of factory: String) -> [DemoRun] {
        let newest = its(factory, \.runs)
        return cards(of: factory).compactMap { card in
            guard card.column == .known(.done), case .bot(let bot) = card.assignee,
                !newest.contains(where: { $0.card == card.number })
            else { return nil }
            return DemoRun(
                number: card.number, id: "past-\(card.number)", bot: bot, channel: "#\(card.number)",
                status: "completed", standing: "finished", createdAtMs: card.updatedAtMs,
                updatedAtMs: card.updatedAtMs, card: card.number, cardTitle: card.title)
        }
    }

    private func say(_ kind: String, _ subject: String, in factory: String, seq: Int) {
        note.yield(.event(EventRecord(seq: seq, factory: factory, kind: kind, subject: subject)))
    }

    /// The reply mobile was writing when the phone came, up to where it was.
    private func goOn(in factory: String) {
        guard factory == "acme",
            let run = its(factory, { $0.runs.first { $0.number == 152 && $0.isActive } })
        else { return }
        let words = """
            The phone finds the till by its name, but many a shop's router keeps the two apart.

            **A fixed port** is one thing to open there, once:

            ```toml
            [pairing]
            name    = "till"
            port    = 47100
            timeout = 30
            ```

            I'm running the tests for pairing again to check both
            """
        let isFirst = its(factory) { $0.begun.insert(run.number).inserted }
        if isFirst { write(words, run, reply: 0, in: factory) }
    }

    private func write(_ piece: String, _ run: DemoRun, reply: Int, in factory: String) {
        note.yield(
            .delta(
                RunDelta(
                    factory: factory, run: run.number, runId: run.id, reply: reply, bot: run.bot,
                    channel: run.channel, text: piece)))
    }

    private func post(_ text: String, to channel: String, in factory: String) -> DemoPosted {
        let (cards, now) = (cards(of: factory), now)
        let posted = its(factory) { its in
            let plan = its.plan(text, in: channel, cards: cards)
            let status = its.modelStatus(text)
            let message = its.write(status ?? text, by: "you", kind: "you", in: channel, at: now)
            let runs = plan.runs.map { run in
                let card = cards.first { $0.number == run.card }
                return its.start(run.bot, in: channel, card: card, at: now)
            }
            return DemoPosted(message: message, runs: runs, note: status ?? plan.note)
        }
        say("message.posted", "channel:\(channel)", in: factory, seq: posted.message.seq)
        for run in posted.runs {
            Task { await play(run, in: factory) }
        }
        return posted
    }

    /// A run does what its script says, a step and a piece at a time.
    private func play(_ run: DemoRun, in factory: String) async {
        say("run.started", "run:\(run.number)", in: factory, seq: its(factory) { $0.happened() })
        let script = DemoScript.of(run.bot, isLead: its(factory) { $0.lead == run.bot })
        for step in script.steps {
            try? await Task.sleep(for: pace * 6)
            let done = DemoStep(
                tool: step.tool, summary: "\(step.tool) \(step.on)", finishedAtMs: now)
            its(factory) { $0.steps[run.number, default: []].append(done) }
        }
        var written = ""
        for piece in script.pieces {
            try? await Task.sleep(for: pace)
            if its(factory, { $0.stopped.contains(run.number) }) { break }
            written += piece
            write(piece, run, reply: 0, in: factory)
        }
        end(run, having: written, in: factory)
    }

    /// Posts what a run wrote, and ends it.
    private func end(_ run: DemoRun, having written: String, in factory: String) {
        let now = now
        if !written.isEmpty {
            let message = its(factory) {
                $0.write(
                    written, by: run.bot, kind: "bot", in: run.channel, at: now, run: run, reply: 0)
            }
            say("message.posted", "channel:\(run.channel)", in: factory, seq: message.seq)
        }
        let seq = its(factory) { its in
            if !its.stopped.contains(run.number) {
                its.end(run.number, as: "completed", standing: "finished", at: now)
            }
            return its.happened()
        }
        say("run.completed", "run:\(run.number)", in: factory, seq: seq)
    }

    private func stop(_ number: Int, in factory: String) -> DemoRun? {
        let now = now
        let (run, seq) = its(factory) { its in
            its.stopped.insert(number)
            its.end(number, as: "cancelled", standing: "stopped", at: now)
            return (its.runs.first { $0.number == number }, its.happened())
        }
        say("run.cancelled", "run:\(number)", in: factory, seq: seq)
        return run
    }

    // MARK: The files

    private static func file(_ name: String) -> Data? {
        let url = Bundle.module.url(forResource: name, withExtension: "json")
        return url.flatMap { try? Data(contentsOf: $0) }
    }

    private static func board(_ project: String) -> String {
        "board.show/\(project)"
    }

    private static func card(_ number: Int) -> String {
        "card.show/\(number)"
    }

    private static func fires(_ routine: String) -> String {
        "routine.history/\(routine)"
    }

    private static func chats(of factory: String) -> DemoChats {
        struct File: Decodable {
            var bots: [BotInfo]
            var projects: [ProjectInfo]

            enum CodingKeys: String, CodingKey {
                case bots = "bot.list"
                case projects = "project.list"
            }
        }
        let data = file(factory)
        let file = data.flatMap { try? Wire.decode(File.self, from: $0) }
        return DemoChats(
            file: data, bots: (file?.bots ?? []).map(\.id),
            lead: file?.projects.first(where: \.main)?.answers, seq: before + 1)
    }

    private static func object(in data: Data?) -> [String: Any] {
        let read = data.flatMap { try? JSONSerialization.jsonObject(with: $0) }
        return read as? [String: Any] ?? [:]
    }

    /// A file's answers, by method.
    private static func answers(in data: Data?) -> [String: Data] {
        object(in: data).compactMapValues { try? JSONSerialization.data(withJSONObject: $0) }
    }

    private static func answers(of factory: String) -> [String: Data] {
        let data = file(factory)
        let file = object(in: data)
        var answers = answers(in: data)
        let boards = file[Method.boardShow.rawValue] as? [String: Any] ?? [:]
        let cards = boards["cards"] as? [[String: Any]] ?? []
        for project in file[Method.projectList.rawValue] as? [[String: Any]] ?? [] {
            guard let name = project["name"] as? String else { continue }
            let its = cards.filter { $0["project"] as? String == name }
            let shown = boards.merging(["project": name, "cards": its]) { $1 }
            answers[board(name)] = try? JSONSerialization.data(withJSONObject: shown)
        }
        for (name, its) in file[Method.routineHistory.rawValue] as? [String: Any] ?? [:] {
            answers[fires(name)] = try? JSONSerialization.data(withJSONObject: its)
        }
        // What a few of them say otherwise.
        let said = file[Method.cardShow.rawValue] as? [String: [String: Any]] ?? [:]
        for shown in cards {
            guard let number = shown["number"] as? Int else { continue }
            let detail: [String: Any] = [
                "card": shown, "description_by": shown["created_by"] ?? "you", "tainted": false,
            ]
            let its = detail.merging(said[String(number)] ?? [:]) { $1 }
            answers[card(number)] = try? JSONSerialization.data(withJSONObject: its)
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
