import ForgeWire
import struct Foundation.Data
import Synchronization

/// The network a phone is on. Two are the same if nothing has to be connected
/// anew between them.
public struct PhoneNetwork: Hashable, Sendable {
    public var name: String

    public init(name: String) { self.name = name }
}

/// A link that comes back by itself: from `connect()` to `close()` it tries
/// again whenever its connection ends, until the Mac doesn't let it in
/// (docs/spec-ios.md §10.1).
public final class LastingLink: Link {
    public typealias Sleep = @Sendable (Duration) async throws -> Void

    public let states: AsyncStream<LinkState>
    public let notes: AsyncStream<Note>
    public let writesOnce = true
    public let answerMeans: AnswerMeans

    private let happen: AsyncStream<Life.Event>.Continuation
    private let calls = OpenCalls()
    private let watching: Task<Void, Never>
    private let living: Task<Void, Never>

    /// `networks` gives the network the phone is on whenever it changes, and
    /// nil while there's none.
    public init(
        over connector: any Connector, networks: AsyncStream<PhoneNetwork?>,
        answerMeans: AnswerMeans = .none, patience: Patience = Patience(),
        sleep: @escaping Sleep = { try await Task.sleep(for: $0) }
    ) {
        self.answerMeans = answerMeans
        let (states, state) = AsyncStream<LinkState>.makeStream()
        let (notes, note) = AsyncStream<Note>.makeStream()
        let (events, happen) = AsyncStream<Life.Event>.makeStream()
        (self.states, self.notes, self.happen) = (states, notes, happen)
        watching = Task {
            for await network in networks { happen.yield(.network(network)) }
        }
        living = Task { [calls] in
            var life = Life(
                connector: connector, patience: patience, sleep: sleep, calls: calls,
                state: state, note: note, happen: happen)
            await life.live(through: events)
        }
    }

    deinit {
        watching.cancel()
        living.cancel()
    }

    /// Connects now, unless it's connecting or connected. Once the Mac didn't
    /// let it in, each call is one try.
    public func connect() { happen.yield(.connect) }

    /// Ends the connection, and tries no more. A `connect()` right after it
    /// makes a new one.
    public func close() { happen.yield(.close) }

    public func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        guard let calls = calls.now else { throw LinkError.notConnected }
        return try await calls.call(method, params)
    }

    /// For `LocalLink` alone.
    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        guard let calls = calls.now else { throw LinkError.notConnected }
        return try await calls.call(method, params)
    }
}

/// The calls of the connection that's open.
private final class OpenCalls: Sendable {
    private let calls = Mutex<Calls?>(nil)

    var now: Calls? {
        get { calls.withLock(\.self) }
        set { calls.withLock { $0 = newValue } }
    }
}

/// What a lasting link does, one event after the other. At most one
/// connection is there at a time: the next begins once the last has ended.
private struct Life {
    enum Event: Sendable {
        case connect, close
        case network(PhoneNetwork?)
        /// The connection that's there has ended.
        case ended(Ending)
        /// Of the connection with this number.
        case opened(Int, Hello, Calls)
        case lasted(Int)
        /// The wait after it is over.
        case due(Int)
    }

    private let connector: any Connector
    private let patience: Patience
    private let sleep: LastingLink.Sleep
    private let calls: OpenCalls
    private let state: AsyncStream<LinkState>.Continuation
    private let note: AsyncStream<Note>.Continuation
    private let happen: AsyncStream<Event>.Continuation

    private var tries: Tries
    /// Whether the app wants to be connected.
    private var isOn = false
    private var network: PhoneNetwork?
    /// The phone has no network. Until one is seen it isn't known.
    private var isOffline = false

    /// The number of the last connection that was begun.
    private var number = 0
    private var stage = Stage.idle

    private enum Stage {
        case idle
        /// For the next try.
        case waiting(Task<Void, Never>)
        /// A connection is there, open or not yet. Once it's open, `steady`
        /// waits until it has lasted.
        case connected(Task<Void, Never>, steady: Task<Void, Never>?)
        /// The connection is being ended from here, and what it says no
        /// longer counts. The next one begins after it if it `goesOn`.
        case ending(goesOn: Bool)
    }

    init(
        connector: any Connector, patience: Patience, sleep: @escaping LastingLink.Sleep,
        calls: OpenCalls, state: AsyncStream<LinkState>.Continuation,
        note: AsyncStream<Note>.Continuation, happen: AsyncStream<Event>.Continuation
    ) {
        (self.connector, self.patience, self.sleep, self.calls) =
            (connector, patience, sleep, calls)
        (self.state, self.note, self.happen) = (state, note, happen)
        tries = Tries(patience)
    }

    mutating func live(through events: AsyncStream<Event>) async {
        for await event in events { take(event) }
        halt(goesOn: false)
    }

    private mutating func take(_ event: Event) {
        switch event {
        case .connect: connect()
        case .close: close()
        case .network(let new): move(to: new)
        case .opened(let its, let hello, let calls):
            guard its == number, case .connected(let connection, _) = stage else { return }
            self.calls.now = calls
            tries.opened()
            state.yield(.open(hello))
            stage = .connected(connection, steady: timer(patience.steady, .lasted(number)))
        case .lasted(let its):
            if its == number, case .connected = stage { tries.lasted() }
        case .ended(let ending): ended(ending)
        case .due(let its):
            if its == number, case .waiting = stage { begin() }
        }
    }

    private mutating func connect() {
        isOn = true
        tries.startOver()
        switch stage {
        case .idle, .waiting: begin()
        case .connected: break
        case .ending: stage = .ending(goesOn: true)
        }
    }

    private mutating func close() {
        guard isOn else { return }
        isOn = false
        halt(goesOn: false)
        state.yield(.closed(.left))
    }

    private mutating func move(to new: PhoneNetwork?) {
        let (old, wasOffline) = (network, isOffline)
        (network, isOffline) = (new, new == nil)
        guard isOn, !tries.isStopped else { return }
        if isOffline {
            if !wasOffline {
                halt(goesOn: false)
                state.yield(.closed(.offline))
            }
        } else if wasOffline || old != nil && old != new {
            tries.startOver()
            switch stage {
            case .idle, .waiting: begin()
            case .connected, .ending:
                halt(goesOn: true)
                state.yield(.closed(.unknown))
            }
        }
    }

    /// Ends what's going on, a connection or a wait for one. Only after a
    /// connection can it go on.
    private mutating func halt(goesOn: Bool) {
        switch stage {
        case .idle: break
        case .waiting(let wait):
            wait.cancel()
            stage = .idle
        case .connected(let connection, let steady):
            steady?.cancel()
            calls.now = nil
            connection.cancel()
            stage = .ending(goesOn: goesOn)
        case .ending: stage = .ending(goesOn: goesOn)
        }
    }

    private mutating func begin() {
        if case .waiting(let wait) = stage { wait.cancel() }
        number += 1
        tries.begins()
        state.yield(.connecting)
        let connection = Task { [connector, note, happen, number] in
            let ending = await connector.connect { hello, calls in
                happen.yield(.opened(number, hello, calls))
            } take: {
                note.yield($0)
            }
            happen.yield(.ended(ending))
        }
        stage = .connected(connection, steady: nil)
    }

    private mutating func ended(_ ending: Ending) {
        let was = stage
        (stage, calls.now) = (.idle, nil)
        switch was {
        case .idle, .waiting: return
        case .ending(let goesOn):
            if goesOn { begin() }
            return
        case .connected(_, let steady): steady?.cancel()
        }
        let (why, next) = tries.ended(ending)
        // Without a network, that's the reason, and only a network helps.
        if isOffline, !why.stops {
            state.yield(.closed(.offline))
            return
        }
        state.yield(.closed(why))
        switch next {
        case .atOnce: begin()
        case .after(let wait): stage = .waiting(timer(wait, .due(number)))
        case .whenAsked: break
        }
    }

    /// Says `event` once the time is over, unless it's cancelled.
    private func timer(_ time: Duration, _ event: Event) -> Task<Void, Never> {
        Task { [sleep, happen] in
            guard (try? await sleep(time)) != nil else { return }
            happen.yield(event)
        }
    }
}
