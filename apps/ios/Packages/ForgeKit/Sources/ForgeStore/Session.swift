import ForgeLink
import ForgeText
import ForgeWire
import Foundation
import Observation

/// The connection to a Mac, its factories, and which one is shown.
@MainActor @Observable
public final class Session {
    public private(set) var factories = Loaded<[FactorySummary]>()
    public private(set) var stores: [String: FactoryStore] = [:]
    /// Factory-wide work controls, kept beside their stores for both apps.
    public private(set) var work: [String: FactoryWork] = [:]
    public var shownWork: FactoryWork? { shown.flatMap { work[$0.id] } }
    /// The factory on all three tabs. None until the Mac first answered.
    public private(set) var shown: FactoryStore?
    /// The line that says the Mac isn't reached, while it isn't.
    public private(set) var reach: Reach?
    /// Why none of the screens may be shown, until a connection opens.
    public private(set) var stop: Stop?
    /// How much of your subscriptions' limits is used: the whole Mac's, and
    /// no factory's.
    public private(set) var limits = Loaded<KnownLimits>()
    public let clock: WallClock
    /// Your answers from here, to any factory of the Mac.
    public let answers: PhoneAnswers
    /// Connection availability is distinct from a factory's load state.
    public var macConnected: Bool { isOpen }
    /// As `FactoryStore.isHere`.
    public var isHere: Bool { link is any DeskLink }

    /// How long the Mac may be gone before a screen says so.
    private static let grace: Duration = .seconds(2)
    /// How long forged is asked for what was missed.
    private static let replays: TimeInterval = 7 * 24 * 60 * 60

    @ObservationIgnored private let link: any Link
    @ObservationIgnored private let grace: Duration
    @ObservationIgnored private var listening: [Task<Void, Never>] = []
    @ObservationIgnored private var opening: Task<Void, Never>?
    @ObservationIgnored private var following: Task<Void, Never>?
    @ObservationIgnored private var telling: Task<Void, Never>?
    @ObservationIgnored private var readingLimits: Task<Void, Never>?
    @ObservationIgnored private(set) var isOpen = false
    /// When what's on screen stopped being kept up to date: from the loss of
    /// a connection until all is loaded over the next one.
    @ObservationIgnored private var lostAt: Date?
    /// What the reach line says, or is about to.
    @ObservationIgnored private var lost: Reach?
    /// Whether the Mac has been gone for so long that a screen says why, once
    /// that's known.
    @ObservationIgnored private var isLate = false
    /// Whether the app isn't in front.
    @ObservationIgnored private var isAway = false
    /// Whether the phone was paired just now and hasn't been back at its Mac,
    /// which forgets it unless it comes within 30 seconds. Until then it
    /// connects even while the app is away.
    @ObservationIgnored private(set) var isNew: Bool
    /// How long it's new at most.
    @ObservationIgnored private let newFor: Duration?
    @ObservationIgnored private var aging: Task<Void, Never>?
    /// How long leaving the app waits for the answers to what was sent.
    @ObservationIgnored private let patience: Duration
    @ObservationIgnored private let writes = Writes()
    /// Runs while the app was left and waits for them.
    @ObservationIgnored private var leaving: Task<Void, Never>?
    /// What's kept of this Mac. None for the one the app runs on.
    @ObservationIgnored private let folder: URL?

    public convenience init(link: any Link, clock: WallClock, isNew: Bool = false, in folder: URL? = nil) {
        self.init(
            link: link, clock: clock, grace: Self.grace, newFor: isNew ? .seconds(30) : nil,
            in: folder)
    }

    /// The phone is new if there's a `newFor`.
    init(
        link: any Link, clock: WallClock, grace: Duration, newFor: Duration? = nil,
        patience: Duration = .seconds(3), in folder: URL? = nil
    ) {
        self.link = link
        self.clock = clock
        answers = PhoneAnswers(link, writes: writes)
        self.grace = grace
        self.newFor = newFor
        self.patience = patience
        self.folder = folder
        isNew = newFor != nil
    }

    /// Connects, and from then on keeps up with the Mac. While the app is
    /// away it waits for `comeBack()`, unless the phone is new.
    public func start() {
        guard listening.isEmpty else { return }
        let (states, notes) = (link.states, link.notes)
        listening = [
            Task { [weak self] in
                for await state in states { self?.take(state) }
            },
            Task { [weak self] in
                for await note in notes { self?.take(note) }
            },
        ]
        if let newFor {
            aging = Task { [weak self] in
                guard (try? await Task.sleep(for: newFor)) != nil else { return }
                self?.isNewNoMore()
            }
        }
        if !isAway || isNew { link.connect() }
    }

    /// The app isn't in front any more: in the background it does nothing,
    /// but for a new phone's first connection, which is closed once it opens,
    /// is refused or took too long. What was sent has a moment to be answered.
    func leave() {
        isAway = true
        guard !isNew, leaving == nil else { return }
        guard isOpen, writes.areUnderWay else { return link.close() }
        opening?.cancel()
        following?.cancel()
        // Nothing new is sent.
        stores.values.forEach { connection(false, to: $0) }
        writes.onceDone = { [weak self] in self?.close() }
        leaving = Task { [weak self, patience] in
            try? await Task.sleep(for: patience)
            if !Task.isCancelled { self?.close() }
        }
    }

    /// The wait is over.
    private func close() {
        leaving?.cancel()
        (leaving, writes.onceDone) = (nil, nil)
        link.close()
    }

    /// Back once the connection is closed, after the app was left. iOS stops
    /// the app then.
    func hasLeft() async {
        await leaving?.value
        for _ in 0..<20 where isAway && isOpen {
            try? await Task.sleep(for: .milliseconds(50))
        }
    }

    /// From here on the phone is only connected in front.
    private func isNewNoMore() {
        guard isNew else { return }
        isNew = false
        if isAway { link.close() }
    }

    /// The app is in front again. A stop stays one until you try again.
    func comeBack() {
        isAway = false
        // The stores were told that it's gone, so the next one begins anew.
        if leaving != nil { close() }
        if listening.isEmpty {
            start()
        } else if stop == nil {
            link.connect()
        }
    }

    /// Leaves the Mac for good: another session takes this one's place.
    public func end() {
        let tasks = [opening, following, telling, readingLimits, aging]
        (listening + tasks.compactMap(\.self)).forEach { $0.cancel() }
        // Nobody listens any more, so they're told here: what's still queued
        // isn't sent, nor kept again where it was deleted.
        stores.values.forEach { connection(false, to: $0) }
        close()
    }

    /// Connects once more, after a stop.
    func tryAgain() {
        guard stop?.isTrying == false else { return }
        link.connect()
    }

    func clearStopsReach() { stop?.reach = nil }

    /// The factory the menu shows as chosen.
    public var shownFactory: FactorySummary? {
        factories.value?.first { $0.id == shown?.id }
    }

    /// Whether asks wait in a factory that isn't shown.
    public var waitsElsewhere: Bool {
        stores.values.contains { $0.id != shown?.id && $0.waiting > 0 }
    }

    /// How many asks wait, in all factories.
    public var waitingInAll: Int { stores.values.reduce(0) { $0 + $1.waiting } }

    /// Shows another factory on all three tabs.
    public func choose(_ factory: String) {
        guard let store = stores[factory], store.id != shown?.id else { return }
        let left = shown
        shown = store
        guard isOpen else { return }
        store.isShown()
        // Only the shown factory's replies are sent as they're written.
        follow { [self] in
            for store in [store, left].compactMap(\.self) where isLoaded(store.id) {
                _ = await subscribe(store)
            }
        }
    }

    /// Tries again: to connect while the Mac isn't reached, else to read
    /// what the screen shows. A factory that wasn't loaded may be by now.
    public func retry(_ needs: Set<Need>) {
        if !isOpen {
            link.connect()
        } else if let shown, isLoaded(shown.id) {
            shown.retry(needs)
        } else {
            open()
        }
    }

    /// A list was pulled down. Back once it's read, with what the screen
    /// `alsoReads` at the same time.
    public func pull(
        _ needs: Set<Need>, alsoReads: (@MainActor () async -> Void)? = nil
    ) async {
        async let also: Void? = alsoReads?()
        retry(needs)
        if isOpen {
            await settled()
        }
        _ = await also
    }

    /// Reads the limits again. Back once that's done, or at once without the
    /// Mac. A screen that leaves meanwhile doesn't end the read.
    public func readLimits() async {
        guard isOpen else { return }
        let reading = readingLimits ?? Task {
            await loadLimits()
            readingLimits = nil
        }
        readingLimits = reading
        await reading.value
    }

    private func loadLimits() async {
        do {
            let read: UsageLimits = try await link.call(.usageLimits, NoParams())
            // Without it the limits still show, and nothing is said of what
            // goes on after one.
            let settings: MacSettings? = try? await link.call(.settingsGet, NoParams())
            limits = Loaded(value: KnownLimits(read, goesOn: settings?.goOnAfterLimit))
        } catch {
            if let words = FactoryStore.words(for: error) { limits.problem = words }
        }
    }

    // MARK: The connection

    private func take(_ state: LinkState) {
        switch state {
        case .connecting:
            stop?.isTrying = true
            stop?.reach = nil
        case .open(let hello):
            answers.opened(hello)
            (isNew, stop) = (false, nil)
            guard !isAway else { return link.close() }
            isOpen = true
            telling?.cancel()
            telling = nil
            open()
        case .closed(let why):
            opening?.cancel()
            following?.cancel()
            isOpen = false
            stores.values.forEach { connection(false, to: $0) }
            // Tries that fail one after the other lose it once.
            lostAt = lostAt ?? clock.now()
            if let new = Stop(why) {
                stop = new
                isNewNoMore()
            } else if stop?.isTrying == true {
                stop?.isTrying = false
                stop?.reach = Reach(why, at: clock.now(), stoodAt: nil, goesOn: false)
            }
            lose(why)
        }
    }

    /// Says so once the Mac hasn't been reached for two seconds.
    private func lose(_ why: Why) {
        // While the app is away nobody waits.
        if why == .left { return foundAgain() }
        // What was known before stands until more is.
        if why != .unknown {
            let stood = factories.value == nil ? nil : lostAt
            lost = Reach(why, at: clock.now(), stoodAt: stood)
        }
        if isLate {
            reach = lost
        } else if telling == nil {
            telling = Task {
                try? await Task.sleep(for: grace)
                guard !Task.isCancelled else { return }
                (telling, isLate) = (nil, true)
                reach = lost
            }
        }
    }

    /// Nothing is said of the loss any more, nor about to be.
    private func foundAgain() {
        telling?.cancel()
        (telling, isLate, lost, reach) = (nil, false, nil, nil)
    }

    /// The loading of docs/spec-ios.md §8.4, on every connection. The reach
    /// line leaves once it's done.
    private func open() {
        opening?.cancel()
        opening = Task {
            await loadFactories()
            let loaded = (factories.value ?? []).filter { isLoaded($0.id) }
            for store in loaded.compactMap({ stores[$0.id] }) {
                store.isCatchingUp = true
                let last = await subscribe(store)
                guard !Task.isCancelled else { return }
                store.caughtUpAt = last ?? 0
                store.isCatchingUp = false
                connection(true, to: store)
                store.startOver(isShown: store.id == shown?.id)
                goOn(store)
            }
            if let shown, !isLoaded(shown.id) {
                shown.startOver(isShown: true)
            }
            await shown?.settled()
            guard !Task.isCancelled else { return }
            foundAgain()
            lostAt = nil
        }
    }

    private func loadFactories() async {
        do {
            let list: [FactorySummary] = try await link.call(.factoryList, NoParams())
            guard isOpen, !Task.isCancelled else { return }
            factories = Loaded(value: list)
            for factory in list where stores[factory.id] == nil {
                stores[factory.id] = FactoryStore(
                    id: factory.id, link: link, clock: clock, answers: answers, writes: writes,
                    in: folder)
                work[factory.id] = FactoryWork(factory: factory.id, link: link, writes: writes)
            }
            for factory in list { stores[factory.id]?.deletedBots = factory.deletedBots ?? [] }
            for (id, store) in stores where !isLoaded(id) {
                connection(false, to: store)
            }
            stores = stores.filter { id, _ in list.contains { $0.id == id } }
            for (id, control) in work where stores[id] == nil { control.connection(false) }
            work = work.filter { stores[$0.key] != nil }
            if shownFactory == nil {
                let first = list.first { isLoaded($0.id) } ?? list.first
                shown = first.flatMap { stores[$0.id] }
            }
        } catch {
            if let words = FactoryStore.words(for: error) { factories.problem = words }
        }
    }

    /// Has forged make a factory, and shows it. Gives what to say if it
    /// didn't.
    func make(_ factory: NewFactoryParams) async -> String? {
        guard let link = link as? any DeskLink else { return Unanswered.noWay.said }
        do {
            _ = try await link.call(.factoryInit, Wire.encode(factory))
        } catch {
            return FactoryStore.words(for: error) ?? FactoryStore.notReached
        }
        await loadFactories()
        open()
        return nil
    }

    private func isLoaded(_ factory: String) -> Bool {
        factories.value?.first { $0.id == factory }?.state == .known(.ok)
    }

    // MARK: Events

    /// Gives the newest event there was. None when it couldn't.
    private func subscribe(_ store: FactoryStore) async -> Int? {
        let away = lostAt.map { clock.now().timeIntervalSince($0) } ?? 0
        let since = away < Self.replays ? store.lastSeq : nil
        let params = SubscribeParams(
            factory: store.id, sinceSeq: since, deltas: store.id == shown?.id)
        let result: SubscribeResult? = try? await link.call(.subscribe, params)
        // With nothing replayed, the next connection goes on from here.
        if let result, since == nil {
            store.lastSeq = max(store.lastSeq ?? 0, result.lastSeq)
        }
        return result?.lastSeq
    }

    private func take(_ note: Note) {
        // Replayed once you're back, as nothing is read for it now.
        guard leaving == nil else { return }
        if case .delta(let delta) = note { stores[delta.factory]?.take(delta) }
        guard case .event(let event) = note, let store = stores[event.factory] else { return }
        store.take(event, isShown: store.id == shown?.id)
        if ["factory.paused", "factory.resumed"].contains(event.kind),
            !store.isCatchingUp, event.seq > store.caughtUpAt
        {
            work[store.id]?.refresh()
        }
        if event.kind == "factory.loaded", !store.isCatchingUp, event.seq > store.caughtUpAt {
            follow { [self] in
                await loadFactories()
                guard isOpen, !Task.isCancelled else { return }
                for recovered in stores.values where isLoaded(recovered.id) && !recovered.isConnected {
                    _ = await subscribe(recovered)
                    guard isOpen, !Task.isCancelled else { return }
                    connection(true, to: recovered)
                    if recovered.id != store.id {
                        recovered.startOver(isShown: recovered.id == shown?.id)
                    }
                    goOn(recovered)
                }
                store.startOver(isShown: store.id == shown?.id)
            }
        }
    }

    private func connection(_ connected: Bool, to store: FactoryStore) {
        store.isConnected = connected
        work[store.id]?.connection(connected)
    }

    /// A factory is reached again: what waited for that is sent.
    private func goOn(_ store: FactoryStore) {
        store.sendWaiting(isShown: store === shown)
        answers.goOn(in: store)
    }

    /// Does `work` after what it was last given is done.
    private func follow(_ work: @escaping @MainActor () async -> Void) {
        let before = following
        following = Task {
            await before?.value
            await work()
        }
    }

    /// Waits until what's going on is done.
    func settled() async {
        await opening?.value
        await following?.value
        await readingLimits?.value
        for store in stores.values {
            await store.settled()
        }
        for control in work.values { await control.settled() }
    }
}

extension FactoryStore {
    /// How much needs a look here: asks and work that waits without one.
    public var waiting: Int {
        (asks.value?.count ?? 0) + leftRuns.count
    }

    /// The runs that wait for you without an ask. Only their own Mac lets
    /// them go on.
    public var leftRuns: [LeftRun] {
        LeftRun.all(in: runs.value ?? [], leader)
    }
}
