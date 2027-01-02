import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Observation

/// Something a screen shows of a factory, and one request to forged.
public enum Need: Hashable, Sendable {
    case bots, projects, runs, asks, boards, routines, usage
    case board(project: String)
    /// The newest messages of a chat, for how the newest begins.
    case newest(in: String)
    /// An open conversation, including its visible outgoing messages.
    case chat(Talk)
    /// History on a read-only page, never a destination for automatic sending.
    case history(Talk)
    case card(Int)
    /// What a run did.
    case run(Int)
    /// What last happened to a routine, by its name.
    case fires(of: String)
    // What only the Mac app asks for.
    case documents
    case document(Int)
    case files(project: String)
    case file(project: String, name: String, version: Int?)
    case memories(of: String)
    /// What a bot is told and may do.
    case about(String)
    case settings, atOnce, phones, secrets, servers
    case snapshots, workflows, checks, status
    case results
    case projectResults(String, before: ResultCursor?)
    case picture(ofCard: Int, PictureSide)

    /// Whether it also changes without an event that says so: what's used,
    /// and that a card can start once your checkout is on a branch. It's
    /// asked for again after a minute on screen.
    var goesStale: Bool {
        [.usage, .phones, .secrets, .servers, .snapshots, .status].contains(self)
            || saysHowCardsStand || isWritten || isResult
    }

    /// Phones receive no result.shown, including when a preview is replaced.
    var isResult: Bool {
        switch self {
        case .results, .projectResults, .picture: true
        default: false
        }
    }

    /// A document and a bot's files change without an event that says which.
    private var isWritten: Bool {
        switch self {
        case .documents, .document, .about: true
        default: false
        }
    }

    /// Whether how a card stands is in it.
    var saysHowCardsStand: Bool {
        switch self {
        case .board, .card: true
        case .bots, .projects, .runs, .asks, .boards, .routines, .usage, .newest, .chat, .history, .run, .fires,
            .documents, .document, .files, .file, .memories, .about, .settings,
            .atOnce, .phones, .secrets, .servers, .snapshots, .workflows, .checks, .status,
            .results, .projectResults, .picture:
            false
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
    /// Those you deleted, as the list of factories has them.
    var deletedBots: [DeletedBot] = []
    /// The oldest first, as forged lists them.
    public private(set) var projects = Loaded<[ProjectInfo]>()
    public private(set) var runs = Loaded<[RunSummary]>()
    /// What waits for you here.
    public private(set) var asks = Loaded<[ApprovalInfo]>()
    public private(set) var boards = Loaded<[BoardSummary]>()
    public private(set) var routines = Loaded<RoutineList>()
    public internal(set) var routineChangeProblem: String?
    public private(set) var usage = Loaded<UsageSummary>()
    /// By project.
    private var shownBoards: [String: Loaded<BoardInfo>] = [:] {
        didSet { sortedCards = nil }
    }
    @ObservationIgnored private var sortedCards: [CardInfo]?
    /// By chat, the oldest first.
    private var newestIn: [String: Loaded<[MessageInfo]>] = [:]
    /// By number.
    private var cards: [Int: Loaded<CardDetail>] = [:]
    private var runsWhole: [Int: Loaded<RunDetail>] = [:]
    private var firesOf: [String: Loaded<[RoutineFire]>] = [:]
    /// What only the Mac app shows.
    public private(set) var shelf = Shelf()
    /// Whether forged is on this Mac, or made up: then the Mac app does
    /// everything. From another Mac it does what a paired phone may.
    public var isHere: Bool { link is any DeskLink }
    /// Your answers from another device than the Mac.
    public let answers: PhoneAnswers
    /// What the person is doing over the answers, re-read at dispatch too.
    public let answerInteraction = AnswerInteraction()

    /// Whether the Mac is reached: what's written goes, and a run can be
    /// stopped.
    public internal(set) var isConnected = false {
        didSet { models?.connection(isConnected) }
    }
    private var models: ModelsStore?

    /// Each presentation starts a new draft, never a remembered command.
    public func editModels() -> ModelsStore {
        models?.close()
        let editor = ModelsStore(factory: id, link: link, connected: isConnected, writes: writes)
        models = editor
        return editor
    }

    /// The newest message in each chat this phone was told of, and the
    /// newest it had when it was last open, by event number.
    private var news: [String: Int] = [:]
    private var read: [String: Int] = [:]

    private static let most = 50
    /// Enough to find one that somebody wrote among Forge's.
    private static let mostNewest = 5
    private static let fresh: TimeInterval = 60

    @ObservationIgnored let link: any Link
    @ObservationIgnored private let clock: WallClock
    @ObservationIgnored let writes: Writes
    @ObservationIgnored let outbox: Outbox
    /// Those that were opened, or that a bot writes in.
    var chats: [Talk: ChatStore] = [:]
    /// The request to stop a run that has no answer yet, by the run's id.
    @ObservationIgnored var stopping: [String: UUID] = [:]
    // Retain the last rows while reading, but only confirm inactivity
    // once all three lists have answered since their last change.
    private static let activity: Set<Need> = [.bots, .runs, .asks]
    private var confirmed: Set<Need> = []
    public var hasCurrentActivity: Bool { isConnected && confirmed == Self.activity }

    /// When each was last read, for what's as forged has it.
    @ObservationIgnored private var readAt: [Need: Date] = [:]
    @ObservationIgnored private var asking: [Need: Task<Void, Never>] = [:]
    @ObservationIgnored private var again: Set<Need> = []
    @ObservationIgnored private(set) var front: Set<Need> = []

    // The events (the session subscribes).
    @ObservationIgnored var lastSeq: Int?
    @ObservationIgnored var isCatchingUp = false
    @ObservationIgnored var caughtUpAt = 0

    /// `folder` is what's kept of the Mac, if anything is.
    init(
        id: String, link: any Link, clock: WallClock, answers: PhoneAnswers? = nil,
        writes: Writes = Writes(), in folder: URL? = nil
    ) {
        self.id = id
        self.link = link
        self.answers = answers ?? PhoneAnswers(link, writes: writes)
        self.clock = clock
        self.writes = writes
        outbox = Outbox(of: id, in: folder)
        for (place, kept) in Dictionary(grouping: outbox.read(), by: \.place) {
            chat(Talk(place: place, .unknown)).finds(kept.map(Outgoing.init))
        }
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

    /// Asks for something that came into view on the screen in front.
    public func want(_ need: Need) {
        if !isFresh(need), asking[need] == nil { ask(need) }
    }

    /// Asks again for what couldn't be read.
    public func retry(_ needs: Set<Need>) {
        needs.forEach(ask)
    }

    public private(set) subscript(board project: String) -> Loaded<BoardInfo> {
        get { shownBoards[project] ?? Loaded() }
        set { shownBoards[project] = newValue }
    }

    public private(set) subscript(newest channel: String) -> Loaded<[MessageInfo]> {
        get { newestIn[channel] ?? Loaded() }
        set { newestIn[channel] = newValue }
    }

    public private(set) subscript(card number: Int) -> Loaded<CardDetail> {
        get { cards[number] ?? Loaded() }
        set { cards[number] = newValue }
    }

    public private(set) subscript(run number: Int) -> Loaded<RunDetail> {
        get { runsWhole[number] ?? Loaded() }
        set { runsWhole[number] = newValue }
    }

    /// The newest first.
    public private(set) subscript(fires routine: String) -> Loaded<[RoutineFire]> {
        get { firesOf[routine] ?? Loaded() }
        set { firesOf[routine] = newValue }
    }

    /// Cards already read through board.show, for the prompt's references.
    /// Phones use the same allowed board calls; no search method is added.
    public var referenceCards: [CardInfo] {
        let boards = shownBoards // Keep observing board changes even on a cache hit.
        if let sortedCards { return sortedCards }
        let cards = boards.values.flatMap { $0.value?.cards ?? [] }.sorted { $0.number > $1.number }
        sortedCards = cards
        return cards
    }

    public func project(_ name: String) -> ProjectInfo? {
        projects.value?.first { $0.name == name }
    }

    /// The projects on their tab: the main one, then the newest.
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

    /// Whether something that arose in a chat itself waits for you, and not
    /// on a card of its project.
    public func asks(in channel: String) -> Bool {
        (asks.value ?? []).contains { $0.channel == channel }
    }

    /// What its bots look like.
    public var looks: Looks {
        Looks(bots.value ?? [], deleted: deletedBots)
    }

    /// Whether any run of a bot's works. Its own standing is its newest
    /// run's, which may be queued behind the one that works: it says so only
    /// where that run isn't listed, as before the runs are read.
    public func works(_ bot: BotInfo) -> Bool {
        let isListed = run(of: bot) != nil
        return (runs.value ?? []).contains { $0.bot == bot.id && $0.standing == .known(.working) }
            || !isListed && bot.standing == .known(.working)
    }

    /// Whether a bot is at work on another run than this one.
    public func isBusy(_ bot: String, but run: String) -> Bool {
        (runs.value ?? []).contains { $0.bot == bot && $0.id != run && $0.isActive }
    }

    /// Whether the factory's chat has something new since it was last open.
    public var hasNewsInFactorysChat: Bool {
        let leader = leader
        return news.keys.contains { leader.isChat($0) && hasNews(in: $0) }
    }

    /// The boards of the projects where something goes on.
    public var busyBoards: Set<Need> {
        Set(busyProjects.map { Need.board(project: $0.name) })
    }

    /// The cards on them that are for a bot, by project as the tab has them.
    public func cards(for bot: String) -> [CardInfo] {
        busyProjects.flatMap { cards(for: bot, in: $0.name) }
    }

    public func cards(for bot: String, in project: String) -> [CardInfo] {
        (shownBoards[project]?.value?.cards ?? []).filter { $0.assignee == .bot(bot) }
    }

    /// A card's title, from its newest run or a board that was read.
    public func title(ofCard number: Int) -> String? {
        if let run = runs.value?.first(where: { $0.card == number }), let title = run.cardTitle {
            return title
        }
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

    /// Forge's question whether a card is done, while it waits.
    public func askIfDone(ofCard number: Int) -> ApprovalInfo? {
        asks.value?.first { info in
            if case .done(let done) = info.ask { done.card == number } else { false }
        }
    }

    /// Whether a chat has something new since it was last open.
    public func hasNews(in channel: String) -> Bool {
        news[channel, default: 0] > read[channel, default: 0]
    }

    /// The chat is on screen: what's in it was read.
    public func opened(_ talk: Talk) {
        let leader = leader
        for (channel, newest) in news where Talk(place: channel, leader) == talk {
            read[channel] = newest
        }
    }

    // MARK: What the session tells it

    /// Everything may have changed: a new connection, or the factory was
    /// loaded again. The shown factory reads what its tabs need; the others
    /// only what waits for you.
    func startOver(isShown: Bool) {
        confirmed.removeAll()
        readAt = [:]
        ask(.asks)
        guard isShown else {
            // Pre-reconnect replies cannot settle the hidden team either.
            for need in [Need.bots, .runs] where asking[need] != nil { again.insert(need) }
            return
        }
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
        if ["run", "approval"].contains(kind) { cardsMayStandOtherwise(isShown: isShown) }
    }

    /// A card stands otherwise with its run and with your answer, and the
    /// event doesn't say which card that is. Those on screen are asked for
    /// again, and one that's being read once more: that answer may be from
    /// before. The rest is asked for once it's shown.
    private func cardsMayStandOtherwise(isShown: Bool) {
        let known = front.union(readAt.keys).union(asking.keys)
        for need in known where need.saysHowCardsStand {
            readAt[need] = nil
            if asking[need] != nil || isShown && front.contains(need) { ask(need) }
        }
    }

    private func changed(by event: EventRecord, _ kind: Substring) -> Set<Need> {
        switch kind {
        case "run":
            Set([.bots, .runs]).union(
                event.about("run").flatMap { Int($0) }.map { [.run($0)] } ?? [])
                .union(resultsChanged())
        // A project says how many of its cards are left, and whether
        // something in it waits for you.
        // Accepting a brief can add a project document.
        case "approval":
            Set([.asks, .projects]).union(resultsChanged()).union(onShelf("artifact"))
                .union(chats.keys.flatMap { [Need.chat($0), .history($0)] })
        case "card":
            changed(card: event.about("card").flatMap { Int($0) })
                .union(event.data?.toProject.map { [.board(project: $0), .boards] } ?? [])
                .union(resultsChanged(ofCard: event.about("card").flatMap { Int($0) }))
        // Deletion returns its disk documents to factory Knowledge.
        case "project": Set([.projects, .boards]).union(onShelf("artifact"))
        // What's written in a quiet one wakes it.
        case "message": written(in: event.about("channel"))
        case "routine": Set([.routines]).union(firesOf.keys.map(Need.fires))
        // Neither event says of which project or bot.
        case "file", "memory", "artifact": onShelf(kind)
        case "result": resultsChanged(ofCard: event.about("card").flatMap { Int($0) })
        default: []
        }
    }

    /// Phones receive lifecycle events but no result.shown. A run/ask
    /// doesn't identify its card, so all known previews go stale then.
    private func resultsChanged(ofCard number: Int? = nil) -> Set<Need> {
        let known = front.union(readAt.keys).union(asking.keys)
        return Set([.results]).union(known.filter { need in
            if case .projectResults = need { return true }
            guard case .picture(let card, _) = need else { return false }
            return number == nil || card == number
        })
    }

    private func onShelf(_ kind: Substring) -> Set<Need> {
        front.union(readAt.keys).filter { need in
            switch need {
            case .files, .file: kind == "file"
            case .memories: kind == "memory"
            case .documents, .document: kind == "artifact"
            default: false
            }
        }
    }

    private func written(in channel: String?) -> Set<Need> {
        guard let channel else { return [] }
        let wakes = quietProjects.contains { $0.name == channel }
        // A run's message ends what it did before it.
        let writing = (runs.value ?? []).filter { $0.channel == channel && $0.isActive }
        return Set([.newest(in: channel), .chat(Talk(place: channel, leader)), .history(Talk(place: channel, leader))])
            .union(wakes ? [.projects] : []).union(writing.map { .run($0.number) })
    }

    /// A run says its card's title, which may be another now.
    private func changed(card number: Int?) -> Set<Need> {
        boards(ofCard: number).union([.projects, .runs]).union(number.map { [.card($0)] } ?? [])
    }

    /// A card on no board this phone has read is new: which board has it is
    /// asked for too.
    private func boards(ofCard number: Int?) -> Set<Need> {
        let holding = number.flatMap { number in
            boards.value?.first { $0.numbers.contains(number) }
        }
        if let holding {
            return [.board(project: holding.project)]
        }
        return Set(shownBoards.keys.map { Need.board(project: $0) }).union([.boards])
    }

    /// Asks again for what has been read before; the rest isn't shown yet.
    /// A factory that isn't shown reads it once it is.
    func changed(_ need: Need, isShown: Bool) {
        if confirmed.contains(need) { confirmed.remove(need) }
        let wasRead = isWanted(need)
        readAt[need] = nil
        let outstanding = (need.isResult || Self.activity.contains(need)) && asking[need] != nil
        if need == .asks || outstanding || isShown && (wasRead || front.contains(need)) {
            ask(need)
        }
    }

    /// Whether it was read before, or is being read.
    func isWanted(_ need: Need) -> Bool {
        readAt[need] != nil || asking[need] != nil
    }

    /// Lets go of all that was read of a project that's gone, so that none of
    /// its words show again (ADR 71). A card of it that's on screen is asked
    /// for once more, and forged says that it isn't there.
    private func forget(project: String) {
        let listed = (boards.value ?? []).filter { $0.project == project }.flatMap(\.numbers)
        let shown = (self[board: project].value?.cards ?? []).map(\.number)
        let opened = cards.filter { $0.value.value?.card.project == project }.map(\.key)
        let numbers = Set(listed + shown + opened)
        let channels = Set(numbers.map { "#\($0)" } + [project])
        let itsRuns = Set(
            runsWhole.filter { _, run in
                guard let run = run.value?.run else { return false }
                return channels.contains(run.channel) || run.card.map(numbers.contains) == true
            }.keys)

        boards.value?.removeAll { $0.project == project }
        shownBoards[project] = nil
        shelf.forget(project: project)
        for number in numbers { cards[number] = nil }
        for talk in numbers.map(Talk.card) + [.project(project)] {
            chats.removeValue(forKey: talk)?.letsGoOfWhatYouWrote()
        }
        for channel in channels {
            (newestIn[channel], news[channel], read[channel]) = (nil, nil, nil)
        }
        for run in itsRuns { runsWhole[run] = nil }

        let isIts = { (need: Need) in
            switch need {
            case .board(let name), .files(let name), .file(let name, _, _), .chat(.project(let name)), .history(.project(let name)):
                name == project
            case .newest(let channel): channels.contains(channel)
            case .card(let number), .chat(.card(let number)), .history(.card(let number)), .picture(let number, _):
                numbers.contains(number)
            case .run(let number): itsRuns.contains(number)
            default: false
            }
        }
        for need in front.union(readAt.keys).filter(isIts) {
            readAt[need] = nil
            if front.contains(need) { ask(need) }
        }
        // They name its cards, and what was learned there.
        for need in onShelf("memory").union([.runs, .results]) { changed(need, isShown: true) }
    }

    /// Those with a message of yours the Mac doesn't have yet, which the app
    /// may have kept since before their project was deleted.
    private var projectsWrittenTo: [String] {
        chats.values.compactMap { chat in
            if case .project(let name) = chat.talk, !chat.outgoing.isEmpty { name } else { nil }
        }
    }

    private var cardsWrittenTo: Set<Int> {
        Set(
            chats.values.compactMap { chat in
                if case .card(let number) = chat.talk, !chat.outgoing.isEmpty { number } else { nil }
            })
    }

    /// Every card there is, on whichever board.
    private var listedCards: Set<Int> { Set((boards.value ?? []).flatMap(\.numbers)) }

    // MARK: Asking forged

    private func isFresh(_ need: Need) -> Bool {
        guard let at = readAt[need] else { return false }
        return !need.goesStale || clock.now().timeIntervalSince(at) < Self.fresh
    }

    /// One request of a kind at a time, with one more after it if something
    /// changed meanwhile.
    func ask(_ need: Need) {
        if confirmed.contains(need) { confirmed.remove(need) }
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
        switch need {
        case .bots: await load(need, \.bots) { try await $0.call(.botList, factory) }
        case .projects:
            let before = Set((projects.value ?? []).map(\.name)).union(projectsWrittenTo)
            guard await load(need, \.projects, { try await $0.call(.projectList, factory) }) else { return }
            for name in before where project(name) == nil { forget(project: name) }
            if !cardsWrittenTo.isSubset(of: listedCards) { want(.boards) }
        case .runs:
            await load(need, \.runs, upTo: Self.most) {
                try await $0.call(.runList, RunsParams(factory: id, limit: $1))
            }
            runsWereRead()
        case .asks:
            await load(need, \.asks, upTo: Self.most) {
                try await $0.call(.approvalList, ApprovalsParams(factory: id, limit: $1))
            }
        case .boards:
            let before = cardsWrittenTo
            guard await load(need, \.boards, { try await $0.call(.boardList, factory) }) else { return }
            for number in before.subtracting(listedCards) { chats[.card(number)]?.letsGoOfWhatYouWrote() }
        case .routines: await load(need, \.routines) { try await $0.call(.routineList, factory) }
        case .usage: await load(need, \.usage) { try await $0.call(.usageSummary, factory) }
        case .board(let project):
            let board = BoardParams(factory: id, project: project)
            await load(need, \.[board: project]) {
                try await $0.call(.boardShow, board)
            }
        case .newest(let channel):
            await load(need, \.[newest: channel], upTo: Self.mostNewest) {
                try await $0.call(
                    .channelHistory, HistoryParams(factory: id, channel: channel, limit: $1))
            }
        case .chat(let talk), .history(let talk): await loadChat(talk, as: need)
        case .card(let number):
            let card = CardParams(factory: id, number: number)
            await load(need, \.[card: number]) { try await $0.call(.cardShow, card) }
        case .run(let number):
            let run = RunParams(factory: id, run: number)
            await load(need, \.[run: number]) { try await $0.call(.runGet, run) }
        case .fires(let routine):
            await load(need, \.[fires: routine], upTo: Self.most) {
                try await $0.call(
                    .routineHistory, RoutineParams(factory: id, name: routine, limit: $1))
            }
        case .documents:
            await take(need, \.documents) { try await $0.call(.documentList, factory) }
        case .document(let number):
            let one = DocumentParams(factory: id, id: number)
            await take(need, \.[document: number]) { try await $0.call(.documentGet, one) }
        case .files(let project):
            let its = FilesParams(factory: id, project: project)
            await take(need, \.[files: project]) { try await $0.call(.fileList, its) }
        case .file(let project, let name, let version):
            let one = FileParams(factory: id, project: project, name: name, version: version)
            await take(need, \.[file: one]) { try await $0.call(.fileGet, one) }
        case .memories(let bot):
            let its = MemoriesParams(factory: id, bot: bot)
            await take(need, \.[memories: bot]) { try await $0.call(.memoryList, its) }
        case .about(let bot):
            let its = MemoriesParams(factory: id, bot: bot)
            await take(need, \.[about: bot]) { try await $0.call(.botAbout, its) }
        case .results:
            let its = ResultsParams(factory: id, limit: ResultsParams.maximum)
            await takeFromLink(need, \.results) { try await $0.call(Method.resultList, its) }
        case .projectResults(let project, let before):
            let its = ResultsParams(factory: id, limit: ResultsParams.maximum, project: project, before: before)
            await takeFromLink(need, \.[results: project, before: before]) { try await $0.call(Method.resultList, its) }
        case .picture(let card, let side):
            let one = ResultPictureParams(factory: id, card: card, side: side)
            await takeFromLink(need, \.[picture: one]) { try await ResultPictures.read(one, over: $0) }
        case .settings:
            await take(need, \.settings) { try await $0.call(.settingsGet, NoParams()) }
        case .secrets: await take(need, \.secrets) { try await $0.call(.secretList, factory) }
        case .servers: await take(need, \.servers) { try await $0.call(.servers, factory) }
        case .snapshots: await take(need, \.snapshots) { try await $0.call(.snapshots, factory) }
        case .workflows: await take(need, \.workflows) { try await $0.call(.workflows, factory) }
        case .checks: await take(need, \.checks) { try await $0.call(.doctor, NoParams()) }
        case .status: await take(need, \.status) { try await $0.call(.status, NoParams()) }
        case .phones: await take(need, \.phones) { try await $0.call(.phoneStatus, NoParams()) }
        case .atOnce: await take(need, \.atOnce) { try await $0.call(.atOnceGet, factory) }
        }
    }

    /// Whether it was read.
    @discardableResult
    private func load<Value: Sendable>(
        _ need: Need, _ path: ReferenceWritableKeyPath<FactoryStore, Loaded<Value>>,
        _ call: @Sendable (any Link) async throws -> Value
    ) async -> Bool {
        do {
            self[keyPath: path] = Loaded(value: try await call(link))
            if Self.activity.contains(need), !again.contains(need) { confirmed.insert(need) }
            readAt[need] = clock.now()
            return true
        } catch {
            if let words = Self.words(for: error) { self[keyPath: path].problem = words }
            return false
        }
    }

    /// The newest of something, or as many as fit in an answer.
    private func load<Value: Sendable>(
        _ need: Need, _ path: ReferenceWritableKeyPath<FactoryStore, Loaded<Value>>,
        upTo most: Int, _ call: @Sendable (any Link, _ limit: Int) async throws -> Value
    ) async {
        await load(need, path) { link in try await fitting(most) { try await call(link, $0) }.read }
    }

    /// Changes something only the Mac app may, and reads it again. Gives what
    /// to say if it didn't work.
    func change(
        _ method: DeskMethod, _ params: some Encodable & Sendable, then need: Need
    ) async -> String? {
        guard let link = link as? any DeskLink else { return Unanswered.noWay.said }
        do {
            _ = try await link.call(method, Wire.encode(params))
            ask(need)
            return nil
        } catch {
            ask(need)
            return Self.words(for: error) ?? Self.notReached
        }
    }

    /// Results are shared by phone and Mac, though their picture replies differ.
    private func takeFromLink<Value: Sendable>(
        _ need: Need, _ path: WritableKeyPath<Shelf, Loaded<Value>>,
        _ call: @Sendable (any Link) async throws -> Value
    ) async {
        do {
            shelf[keyPath: path] = Loaded(value: try await call(link))
            readAt[need] = clock.now()
        } catch {
            if let words = Self.words(for: error) { shelf[keyPath: path].problem = words }
        }
    }

    /// Something for the shelf, which only a link to this Mac's forged gives.
    private func take<Value: Sendable>(
        _ need: Need, _ path: WritableKeyPath<Shelf, Loaded<Value>>,
        _ call: @Sendable (any DeskLink) async throws -> Value
    ) async {
        guard let link = link as? any DeskLink else {
            shelf[keyPath: path].problem = Unanswered.noWay.said
            return
        }
        do {
            shelf[keyPath: path] = Loaded(value: try await call(link))
            readAt[need] = clock.now()
        } catch {
            if let words = Self.words(for: error) { shelf[keyPath: path].problem = words }
        }
    }

    /// What a screen says of a call that failed. Without a connection the
    /// reach line says so, and the next one reads it again.
    static func words(for error: any Error) -> String? {
        switch error {
        case LinkError.refused(let refusal): refusal.message
        case LinkError.notConnected, LinkError.cut: nil
        case LinkError.tooLong: tooLong
        case LinkError.unreadable: cantRead
        default: noAnswer
        }
    }

    nonisolated static let notReached = "Your Mac isn't reached."
    nonisolated static let cantRead = "This app can't read what your Mac answered."
    nonisolated static let tooLong = "That's too long to send to your Mac."
    nonisolated static let noAnswer = "Your Mac didn't answer."
    /// Those that are the app's own, not forged's.
    nonisolated static let ownFailures: Set = [notReached, cantRead, noAnswer]

    func wasRead(_ need: Need) { readAt[need] = clock.now() }

    /// This moment, as the wire has times.
    var now: Int { Int(clock.now().timeIntervalSince1970 * 1_000) }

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
