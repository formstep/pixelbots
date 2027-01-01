import ForgeLink
import ForgeWire
import Foundation
import Observation

/// The factory-wide work switch, shared by the Mac and phone. Reads follow
/// connection and lifecycle events; a person's writes are never queued or retried.
@MainActor @Observable
public final class FactoryWork {
    public let factory: String
    public private(set) var state: WorkState?
    public private(set) var changing = false
    public var problem: String? { writeProblem ?? readProblem }
    private var readProblem: String?
    private var writeProblem: String?
    public private(set) var connected = false

    /// An older Mac that doesn't know the read has no switch to offer.
    public var isAvailable: Bool { state != nil }
    public var pausedAtMs: Int? { state?.pausedAtMs }
    public var isPaused: Bool { pausedAtMs != nil }
    public var canChange: Bool { connected && confirmed && !changing && reading == nil }

    private var confirmed = false
    private var generation = UUID()
    private var readAgain = false
    @ObservationIgnored private let link: any Link
    @ObservationIgnored private let writes: Writes
    @ObservationIgnored private var reading: Task<Void, Never>?

    init(factory: String, link: any Link, writes: Writes = Writes()) {
        self.factory = factory
        self.link = link
        self.writes = writes
    }

    func connection(_ connected: Bool) {
        guard self.connected != connected else { return }
        self.connected = connected
        generation = UUID()
        reading?.cancel()
        reading = nil
        (confirmed, changing, readAgain) = (false, false, false)
        if connected {
            (readProblem, writeProblem) = (nil, nil)
            refresh()
        }
    }

    /// Events carry no state into the app: read the authoritative value.
    /// An event during a call schedules another read after its answer.
    public func refresh() {
        guard connected else { return }
        guard reading == nil, !changing else {
            readAgain = true
            return
        }
        confirmed = false
        let ticket = generation
        reading = Task {
            repeat {
                readAgain = false
                await read(ticket)
            } while valid(ticket) && readAgain
            guard valid(ticket) else { return }
            reading = nil
        }
    }

    public func pause() async {
        guard canChange, !isPaused else { return }
        await change(.factoryPause)
    }

    public func resume() async {
        guard canChange, isPaused else { return }
        await change(.factoryResume)
    }

    private func change(_ method: ForgeWire.Method) async {
        let ticket = generation
        (changing, confirmed) = (true, false)
        (readProblem, writeProblem) = (nil, nil)
        do {
            let params = WorkParams(factory: factory, requestId: UUID())
            let result: WorkState = try await writes.during { try await link.call(method, params) }
            guard valid(ticket) else { return }
            state = result
            confirmed = true
        } catch {
            guard valid(ticket) else { return }
            writeProblem = FactoryStore.words(for: error) ?? FactoryStore.notReached
            // The write may have reached the Mac. Reconcile with a read only.
            readAgain = true
        }
        changing = false
        if readAgain { refresh() }
    }

    private func read(_ ticket: UUID) async {
        do {
            let result: WorkState = try await link.call(.factoryWorkState, WorkParams(factory: factory))
            guard valid(ticket) else { return }
            state = result
            confirmed = true
            readProblem = nil
        } catch {
            guard valid(ticket) else { return }
            confirmed = false
            if case LinkError.refused(let refusal) = error, refusal.code == -32601 {
                state = nil
                (readProblem, writeProblem) = (nil, nil)
            } else {
                readProblem = FactoryStore.words(for: error) ?? FactoryStore.notReached
            }
        }
    }

    private func valid(_ ticket: UUID) -> Bool { connected && generation == ticket }

    func settled() async { await reading?.value }
}
