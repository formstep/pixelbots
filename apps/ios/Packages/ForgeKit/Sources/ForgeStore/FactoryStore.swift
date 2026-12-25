import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Observation

/// Something a screen shows, and one request to forged.
public enum Need: Hashable, Sendable {
    case bots, projects, runs, asks, boards, routines, usage
    /// One project's, or `BoardParams.all`; none is the main one's.
    case board(project: String?)

    /// Whether it changes without an event that says so: what the day used,
    /// and how a card's run stands (docs/spec-ios.md §8.4 has none for
    /// them). It's asked for again after a minute on screen.
    var goesStale: Bool {
        switch self {
        case .usage, .board: true
        case .bots, .projects, .runs, .asks, .boards, .routines: false
        }
    }
}

/// What the app knows of one factory. Nothing in it comes from an event's
/// data: an event says what changed, and the store asks for that again
/// (docs/spec-ios.md §8.4).
@MainActor @Observable
public final class FactoryStore: Identifiable {
    public nonisolated let id: String

    public private(set) var bots = Loaded<[BotInfo]>()
    /// The oldest first, as forged lists them.
    public private(set) var projects = Loaded<[ProjectInfo]>()
    public private(set) var runs = Loaded<[RunSummary]>()
    /// What waits for you here.
    public private(set) var asks = Loaded<[ApprovalInfo]>()
    public private(set) var boards = Loaded<[BoardSummary]>()
    public private(set) var routines = Loaded<RoutineList>()
    public private(set) var usage = Loaded<UsageSummary>()
    private var shownBoards: [String?: Loaded<BoardInfo>] = [:]
    /// The project whose board is open, or `BoardParams.all`; none until
    /// forged says which it shows first.
    public private(set) var openBoard: String?

    /// The newest message in each chat this phone was told of, and the
    /// newest it had when it was last open, by event number.
    private var news: [String: Int] = [:]
    private var read: [String: Int] = [:]

    private static let most = 50
    private static let fresh: TimeInterval = 60

    @ObservationIgnored private let link: any Link
    @ObservationIgnored private let clock: WallClock
    /// When each was last read, for what's as forged has it.
    @ObservationIgnored private var readAt: [Need: Date] = [:]
    @ObservationIgnored private var asking: [Need: Task<Void, Never>] = [:]
    @ObservationIgnored private var again: Set<Need> = []
    @ObservationIgnored private var front: Set<Need> = []

    // The events (the session subscribes).
    @ObservationIgnored var lastSeq: Int?
    @ObservationIgnored var isCatchingUp = false
    @ObservationIgnored var caughtUpAt = 0

    init(id: String, link: any Link, clock: WallClock) {
        self.id = id
        self.link = link
        self.clock = clock
    }

    // MARK: What screens ask

    /// Asks for what the screen in front shows, unless it's as forged has
    /// it. A screen says it when it comes, and each minute it stays.
    public func show(_ needs: Set<Need>) {
        front = needs
        for need in needs where !isFresh(need) && asking[need] == nil {
            ask(need)
        }
    }

    /// Asks again for what couldn't be read.
    public func retry(_ needs: Set<Need>) {
        needs.forEach(ask)
    }

    public private(set) subscript(board project: String?) -> Loaded<BoardInfo> {
        get { shownBoards[project] ?? Loaded() }
        set { shownBoards[project] = newValue }
    }

    public func open(board project: String?) {
        openBoard = project
    }

    /// What the menu of boards holds: every project's on one, then each
    /// project's that isn't quiet. A quiet one stays while it's open, last.
    /// Empty where there's nothing to choose.
    public var openableBoards: [String] {
        guard let all = projects.value, all.count > 1 else { return [] }
        let open = quietProjects.filter { $0.name == openBoard }
        return [BoardParams.all] + (busyProjects + open).map(\.name)
    }

    /// The projects on the first tab: the main one, then the newest.
    public var busyProjects: [ProjectInfo] {
        let busy = (projects.value ?? []).reversed().filter { !$0.quiet }
        return busy.filter(\.main) + busy.filter { !$0.main }
    }

    /// Those where nothing goes on, the last used first.
    public var quietProjects: [ProjectInfo] {
        (projects.value ?? []).filter(\.quiet).sorted { $0.lastAtMs > $1.lastAtMs }
    }

    public var leader: Leader {
        Leader(projects: projects.value, bots: bots.value)
    }

    /// The bot that leads, once it's known.
    public var lead: BotInfo? {
        if case .bot(let bot) = leader { bot } else { nil }
    }

    /// Whether something that arose in the lead's chat waits for you,
    /// whoever asked.
    public var asksInLeadsChat: Bool {
        let leader = leader
        return (asks.value ?? []).contains { $0.channel.map(leader.isChat) ?? false }
    }

    /// Whether the lead's chat has something new since it was last open.
    public var hasNewsInLeadsChat: Bool {
        let leader = leader
        return news.keys.contains { leader.isChat($0) && hasNews(in: $0) }
    }

    /// The boards that hold the cards the runs are for, for their titles.
    public var boardsOfRuns: Set<Need> {
        let cards = Set((runs.value ?? []).compactMap(\.card))
        let holding = (boards.value ?? []).filter { !cards.isDisjoint(with: $0.numbers) }
        return Set(holding.map { Need.board(project: $0.project) })
    }

    /// A card's title, once its board is there.
    public func title(ofCard number: Int) -> String? {
        let cards = shownBoards.values.lazy.flatMap { $0.value?.cards ?? [] }
        return cards.first { $0.number == number }?.title
    }

    /// The newest run a bot hasn't ended.
    public func run(of bot: BotInfo) -> RunSummary? {
        bot.run.flatMap { number in runs.value?.first { $0.number == number } }
    }

    /// What a bot's run waits for you to answer.
    public func ask(of bot: BotInfo) -> ApprovalInfo? {
        bot.run.flatMap { number in asks.value?.first { $0.run == number } }
    }

    /// Whether a chat has something new since it was last open.
    public func hasNews(in channel: String) -> Bool {
        news[channel, default: 0] > read[channel, default: 0]
    }

    /// The chat is open: what's in it was read.
    public func opened(chat channel: String) {
        read[channel] = news[channel, default: 0]
    }

    // MARK: What the session tells it

    /// Everything may have changed: a new connection, or the factory was
    /// loaded again. The shown factory reads what its tabs need; the others
    /// only what waits for you.
    func startOver(isShown: Bool) {
        readAt = [:]
        ask(.asks)
        guard isShown else { return }
        front.union([.bots, .projects, .runs]).subtracting([.asks]).forEach(ask)
    }

    /// The factory is shown now: what went stale meanwhile is asked for.
    func isShown() {
        for need in front.union([.bots, .projects, .runs, .asks]) where !isFresh(need) {
            ask(need)
        }
    }

    /// Takes an event: marks what's new, and asks again for what changed.
    func take(_ event: EventRecord, isShown: Bool) {
        lastSeq = max(lastSeq ?? 0, event.seq)
        let kind = event.kind.prefix { $0 != "." }
        if kind == "message", let channel = event.about("channel") {
            news[channel] = max(news[channel, default: 0], event.seq)
        }
        // What's replayed happened before the lists were read.
        guard !isCatchingUp, event.seq > caughtUpAt else { return }
        for need in changed(by: event, kind) {
            changed(need, isShown: isShown)
        }
    }

    private func changed(by event: EventRecord, _ kind: Substring) -> Set<Need> {
        switch kind {
        case "run": [.bots, .runs]
        // A project says how many of its cards are left, and whether
        // something in it waits for you.
        case "approval": [.asks, .projects]
        case "card": boards(ofCard: event.about("card").flatMap { Int($0) }).union([.projects])
        case "project": [.projects, .boards]
        // What's written in a quiet one wakes it.
        case "message": quietProjects.contains { $0.name == event.about("channel") } ? [.projects] : []
        case "routine": [.routines]
        default: []
        }
    }

    /// A card on no board this phone has read is new, or was moved: which
    /// board has it is asked for too.
    private func boards(ofCard number: Int?) -> Set<Need> {
        let holding = number.flatMap { number in
            boards.value?.first { $0.numbers.contains(number) }
        }
        if let holding {
            return [.board(project: holding.project), .board(project: BoardParams.all)]
        }
        return Set(shownBoards.keys.map { Need.board(project: $0) }).union([.boards])
    }

    /// Asks again for what has been read before; the rest isn't shown yet.
    /// A factory that isn't shown reads it once it is.
    private func changed(_ need: Need, isShown: Bool) {
        let wasRead = readAt.removeValue(forKey: need) != nil || asking[need] != nil
        if need == .asks || isShown && (wasRead || front.contains(need)) {
            ask(need)
        }
    }

    // MARK: Asking forged

    private func isFresh(_ need: Need) -> Bool {
        guard let at = readAt[need] else { return false }
        return !need.goesStale || clock.now().timeIntervalSince(at) < Self.fresh
    }

    /// One request of a kind at a time, with one more after it if something
    /// changed meanwhile.
    private func ask(_ need: Need) {
        guard asking[need] == nil else {
            again.insert(need)
            return
        }
        asking[need] = Task {
            repeat {
                again.remove(need)
                await load(need)
            } while again.contains(need)
            asking[need] = nil
        }
    }

    private func load(_ need: Need) async {
        let factory = FactoryParams(factory: id)
        let list = ListParams(factory: id, limit: Self.most)
        switch need {
        case .bots: await load(need, \.bots) { try await $0.call(.botList, factory) }
        case .projects: await load(need, \.projects) { try await $0.call(.projectList, factory) }
        case .runs: await load(need, \.runs) { try await $0.call(.runList, list) }
        case .asks: await load(need, \.asks) { try await $0.call(.approvalList, list) }
        case .boards: await load(need, \.boards) { try await $0.call(.boardList, factory) }
        case .routines: await load(need, \.routines) { try await $0.call(.routineList, factory) }
        case .usage: await load(need, \.usage) { try await $0.call(.usageSummary, factory) }
        case .board(let project):
            let board = BoardParams(factory: id, project: project)
            await load(need, \.[board: project]) {
                try await $0.call(.boardShow, board)
            }
            if project == nil {
                nameFirstBoard()
            }
        }
    }

    private func load<Value: Sendable>(
        _ need: Need, _ path: ReferenceWritableKeyPath<FactoryStore, Loaded<Value>>,
        _ call: @Sendable (any Link) async throws -> Value
    ) async {
        do {
            self[keyPath: path] = Loaded(value: try await call(link))
            readAt[need] = clock.now()
        } catch LinkError.refused(let refusal) {
            self[keyPath: path].problem = refusal.message
        } catch LinkError.notConnected {
            // The reach line says so, and a new connection reads it again.
        } catch {
            self[keyPath: path].problem = "Your Mac didn't answer."
        }
    }

    /// Asked for no project, forged says whose board it showed: from here
    /// on it's that project's.
    private func nameFirstBoard() {
        guard let project = shownBoards[nil]?.value?.project else { return }
        shownBoards[project] = shownBoards.removeValue(forKey: nil)
        readAt[.board(project: project)] = readAt.removeValue(forKey: .board(project: nil))
        if front.remove(.board(project: nil)) != nil {
            front.insert(.board(project: project))
        }
        openBoard = openBoard ?? project
    }

    /// Waits until nothing is being asked for.
    func settled() async {
        while let task = asking.values.first {
            await task.value
        }
    }
}

extension EventRecord {
    /// What it's about, when that's a `what`: `62` of `card:62`.
    fileprivate func about(_ what: String) -> String? {
        subject.hasPrefix("\(what):") ? String(subject.dropFirst(what.count + 1)) : nil
    }
}
