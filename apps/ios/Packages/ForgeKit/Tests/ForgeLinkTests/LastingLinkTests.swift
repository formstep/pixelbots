import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink

/// Lines nobody is at the other end of.
private struct NoLines: Lines {
    func send(_ line: String) {}
    func next() async throws -> String { throw LinkError.notConnected }
    func close() {}
}

/// Connections, a network and a clock in a test's hands.
private final class Hands: Connector {
    private struct State {
        var made = 0
        var cut = 0
        var isOpen: (@Sendable (Hello, Calls) -> Void)?
        var end: CheckedContinuation<Ending, Never>?
        /// Whether one that's cut ends only when the test says so.
        var endsLate = false
        var sleeps: [Duration] = []
        var sleeper: CheckedContinuation<Void, any Error>?
    }
    private let state = Mutex(State())
    let networks: AsyncStream<PhoneNetwork?>
    let network: AsyncStream<PhoneNetwork?>.Continuation

    init() { (networks, network) = AsyncStream.makeStream() }

    func connect(
        open: @escaping @Sendable (Hello, Calls) -> Void,
        take: @escaping @Sendable (Note) -> Void
    ) async -> Ending {
        await withTaskCancellationHandler {
            await withCheckedContinuation { end in
                state.withLock { ($0.made, $0.isOpen, $0.end) = ($0.made + 1, open, end) }
                if Task.isCancelled { cut() }
            }
        } onCancel: {
            cut()
        }
    }

    private func cut() {
        let isLate = state.withLock { state in
            state.cut += 1
            return state.endsLate
        }
        if !isLate { end(.lost) }
    }

    func sleep(for time: Duration) async throws {
        try Task.checkCancellation()
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { sleeper in
                state.withLock { state in
                    state.sleeps.append(time)
                    state.sleeper = sleeper
                }
                if Task.isCancelled { wake(CancellationError()) }
            }
        } onCancel: {
            wake(CancellationError())
        }
    }

    private func wake(_ error: (any Error)?) {
        let sleeper = state.withLock { state in
            defer { state.sleeper = nil }
            return state.sleeper
        }
        if let error { sleeper?.resume(throwing: error) } else { sleeper?.resume() }
    }

    // MARK: The test's side

    /// How many connections were begun, and how many ended from the app's side.
    var made: Int { state.withLock(\.made) }
    var cuts: Int { state.withLock(\.cut) }
    var isWaiting: Bool { state.withLock { $0.sleeper != nil } }
    var sleeps: [Duration] { state.withLock(\.sleeps) }
    func endsLate() { state.withLock { $0.endsLate = true } }

    func open() {
        let open = state.withLock(\.isOpen)
        open?(Hello(mac: "studio-mac"), Calls(over: NoLines()) { _ in })
    }

    func end(_ ending: Ending) {
        let end = state.withLock { state in
            defer { state.end = nil }
            return state.end
        }
        end?.resume(returning: ending)
    }

    /// The time it sleeps for is over.
    func passes() { wake(nil) }
}

/// docs/spec-ios.md §10.1 and §10.4, a test for each row.
@Suite(.timeLimit(.minutes(1))) struct LastingLinkTests {
    private let hands = Hands()
    private let link: LastingLink
    private let opens = LinkState.open(Hello(mac: "studio-mac"))

    init() {
        link = LastingLink(over: hands, networks: hands.networks) { [hands] in
            try await hands.sleep(for: $0)
        }
    }

    /// The next `count` things it says.
    private func says(_ count: Int = 1) async -> [LinkState] {
        var said: [LinkState] = []
        for await state in link.states.prefix(count) { said.append(state) }
        return said
    }

    private func until(_ isSo: () -> Bool) async throws {
        for _ in 0..<2_000 {
            if isSo() { return }
            try await Task.sleep(for: .milliseconds(1))
        }
        try #require(isSo(), "it never came")
    }

    /// Long enough for what shouldn't happen.
    private func aMoment() async throws { try await Task.sleep(for: .milliseconds(30)) }

    private func isMade(_ number: Int) async throws { try await until { hands.made == number } }

    /// It says that it connects, and opens. From then on it looks whether it
    /// lasts for a minute.
    private func opens(as number: Int) async throws {
        try await isMade(number)
        hands.open()
        #expect(await says(2) == [.connecting, opens])
        try await until { hands.isWaiting }
        #expect(hands.sleeps.last == .seconds(60))
    }

    /// The connection ends so, and it says why.
    private func ends(_ ending: Ending, _ why: Why) async {
        hands.end(ending)
        #expect(await says() == [.closed(why)], "\(ending)")
    }

    /// It waits this long, and then connects.
    private func waits(_ time: Duration, then number: Int) async throws {
        try await until { hands.isWaiting }
        #expect(hands.sleeps.last == time && hands.made == number - 1)
        hands.passes()
        try await isMade(number)
    }

    @Test func eachWaitIsTwiceTheLastUpToHalfAMinute() async throws {
        link.connect()
        for (at, seconds) in [1, 2, 4, 8, 16, 30, 30].enumerated() {
            try await isMade(at + 1)
            #expect(await says() == [.connecting])
            await ends(.known(.macAway), .macAway)
            try await waits(.seconds(seconds), then: at + 2)
        }
    }

    @Test func theWaitsStartOverOnceAConnectionLasted() async throws {
        link.connect()
        try await opens(as: 1)
        await ends(.lost, .unknown)
        try await waits(.seconds(1), then: 2)
        // One that opens and is gone again soon doesn't count.
        try await opens(as: 2)
        await ends(.lost, .unknown)
        try await waits(.seconds(2), then: 3)
        try await opens(as: 3)
        hands.passes()
        try await aMoment()
        await ends(.lost, .unknown)
        try await waits(.seconds(1), then: 4)
    }

    /// The relay may have gone, or the network: the Mac isn't blamed.
    @Test func anOpenConnectionThatsLostSaysNothingOfTheMac() async throws {
        link.connect()
        try await opens(as: 1)
        await ends(.lost, .unknown)
        let ends: [(Ending, Why)] = [
            (.unreached, .unknown), (.unreached, .relayAway), (.lost, .macAway),
        ]
        for (at, (ending, why)) in ends.enumerated() {
            try await until { hands.isWaiting }
            hands.passes()
            try await isMade(at + 2)
            #expect(await says() == [.connecting])
            await self.ends(ending, why)
        }
        // One that was open when you left says nothing of the next.
        link.connect()
        try await opens(as: 5)
        link.close()
        link.connect()
        #expect(await says(2) == [.closed(.left), .connecting])
        try await isMade(6)
        await self.ends(.lost, .macAway)
    }

    @Test func aMacThatComesBackIsConnectedToAtOnceButNotWithoutEnd() async throws {
        link.connect()
        try await opens(as: 1)
        hands.end(.again)
        try await isMade(2)
        #expect(await says(2) == [.closed(.unknown), .connecting])
        await ends(.again, .macAway)
        try await waits(.seconds(1), then: 3)
    }

    @Test func theRelayIsAwayOnceTwoInARowNeverReachedIt() async throws {
        link.connect()
        let ends: [(Ending, Why)] = [
            (.unreached, .unknown), (.unreached, .relayAway), (.unreached, .relayAway),
            (.lost, .macAway), (.unreached, .unknown), (.known(.macAway), .macAway),
            (.unreached, .unknown),
        ]
        for (at, (ending, why)) in ends.enumerated() {
            try await isMade(at + 1)
            #expect(await says() == [.connecting])
            await self.ends(ending, why)
            try await until { hands.isWaiting }
            hands.passes()
        }
    }

    @Test func afterTooMuchItWaitsAMinute() async throws {
        link.connect()
        try await opens(as: 1)
        await ends(.known(.tooMany), .tooMany)
        try await waits(.seconds(60), then: 2)
        #expect(await says() == [.connecting])
        await ends(.known(.macAway), .macAway)
        try await waits(.seconds(1), then: 3)
    }

    // MARK: What stops it

    static let stops: [Why] = [
        .notLetIn, .wrongMac, .update(.app, words: "old"), .update(.mac, words: "old"),
    ]

    /// Neither a wait, nor a network, nor how a try you asked for ends.
    @Test(arguments: stops) func aMacThatDoesntLetItInIsOnlyTriedWhenAsked(why: Why) async throws {
        hands.network.yield(PhoneNetwork(name: "en0"))
        link.connect()
        try await opens(as: 1)
        await ends(.known(why), why)
        hands.network.yield(nil)
        hands.network.yield(PhoneNetwork(name: "pdp_ip0"))
        try await aMoment()
        #expect(hands.made == 1 && !hands.isWaiting)

        let tries: [(Ending, Why)] = [
            (.known(.macAway), .macAway), (.unreached, .relayAway), (.again, .macAway),
            (.lost, .macAway), (.known(.tooMany), .tooMany), (.known(why), why),
        ]
        for (at, (ending, said)) in tries.enumerated() {
            link.connect()
            try await isMade(at + 2)
            #expect(await says() == [.connecting])
            await ends(ending, said)
            try await aMoment()
            #expect(hands.made == at + 2 && !hands.isWaiting, "\(ending)")
        }
        // Once it's let in, it comes back by itself again.
        link.connect()
        try await opens(as: tries.count + 2)
        await ends(.lost, .unknown)
        try await waits(.seconds(1), then: tries.count + 3)
    }

    /// Being offline doesn't hide it, nor does a network bring a try.
    @Test(arguments: stops) func aMacThatDoesntLetItInSaysSoOfflineToo(why: Why) async throws {
        hands.network.yield(PhoneNetwork(name: "en0"))
        link.connect()
        try await opens(as: 1)
        hands.network.yield(nil)
        #expect(await says() == [.closed(.offline)])
        link.connect()
        try await isMade(2)
        #expect(await says() == [.connecting])
        await ends(.known(why), why)
        hands.network.yield(PhoneNetwork(name: "en0"))
        hands.network.yield(PhoneNetwork(name: "pdp_ip0"))
        try await aMoment()
        #expect(hands.made == 2 && !hands.isWaiting)
    }

    // MARK: Asking and leaving

    @Test func askingWhileItWaitsTriesNowAndWhileItConnectsDoesNothing() async throws {
        link.connect()
        link.connect()
        try await isMade(1)
        #expect(await says() == [.connecting])
        await ends(.known(.macAway), .macAway)
        try await until { hands.isWaiting }
        link.connect()
        try await opens(as: 2)
        link.connect()
        try await aMoment()
        #expect(hands.made == 2 && hands.cuts == 0)
    }

    @Test func aLinkThatsLeftTriesNothing() async throws {
        link.close()
        link.connect()
        try await opens(as: 1)
        link.close()
        #expect(await says() == [.closed(.left)])
        try await until { hands.cuts == 1 }
        // Also while it waits.
        link.connect()
        try await isMade(2)
        #expect(await says() == [.connecting])
        await ends(.known(.macAway), .macAway)
        try await until { hands.isWaiting }
        link.close()
        #expect(await says() == [.closed(.left)])
        hands.network.yield(PhoneNetwork(name: "en0"))
        hands.network.yield(PhoneNetwork(name: "pdp_ip0"))
        try await aMoment()
        #expect(hands.made == 2 && !hands.isWaiting)
    }

    /// The app is left and opened again before the connection has ended.
    @Test func comingStraightBackMakesANewConnection() async throws {
        hands.endsLate()
        link.connect()
        try await opens(as: 1)
        link.close()
        link.connect()
        #expect(await says() == [.closed(.left)])
        try await until { hands.cuts == 1 }
        try await aMoment()
        #expect(hands.made == 1, "one at a time")
        // What the old one still says is nobody's.
        hands.open()
        hands.end(.known(.notLetIn))
        try await opens(as: 2)

        // And whoever leaves again stays away.
        link.close()
        link.connect()
        link.close()
        #expect(await says(2) == [.closed(.left), .closed(.left)])
        hands.end(.lost)
        try await aMoment()
        #expect(hands.made == 2)
    }

    @Test func withoutAConnectionNothingIsAsked() async throws {
        let asks = { try await link.call(.botList, Data("{}".utf8)) }
        await #expect(throws: LinkError.notConnected) { try await asks() }
        link.connect()
        try await opens(as: 1)
        link.close()
        #expect(await says() == [.closed(.left)])
        await #expect(throws: LinkError.notConnected) { try await asks() }
    }

    // MARK: The network

    @Test func withoutANetworkItWaitsForOne() async throws {
        hands.network.yield(PhoneNetwork(name: "en0"))
        link.connect()
        try await opens(as: 1)
        hands.network.yield(nil)
        #expect(await says() == [.closed(.offline)])
        try await until { hands.cuts == 1 }
        // Asked for, it's tried, and says the same.
        link.connect()
        try await isMade(2)
        #expect(await says() == [.connecting])
        await ends(.unreached, .offline)
        try await aMoment()
        #expect(hands.made == 2 && !hands.isWaiting)
        hands.network.yield(PhoneNetwork(name: "en0"))
        try await opens(as: 3)
    }

    /// The socket may know before the system tells.
    @Test func aSocketThatFindsNoNetworkIsTriedAgain() async throws {
        link.connect()
        try await isMade(1)
        #expect(await says() == [.connecting])
        await ends(.known(.offline), .offline)
        try await waits(.seconds(1), then: 2)
    }

    @Test func anotherNetworkIsConnectedOverAnew() async throws {
        link.connect()
        try await opens(as: 1)
        // The first word of it, and the same again, change nothing.
        hands.network.yield(PhoneNetwork(name: "en0"))
        hands.network.yield(PhoneNetwork(name: "en0"))
        try await aMoment()
        #expect(hands.cuts == 0)
        hands.network.yield(PhoneNetwork(name: "pdp_ip0"))
        #expect(await says() == [.closed(.unknown)])
        try await opens(as: 2)
        // A wait for the next try is over then too.
        await ends(.known(.macAway), .macAway)
        try await until { hands.sleeps.last == .seconds(1) }
        hands.network.yield(PhoneNetwork(name: "en0"))
        try await opens(as: 3)
    }
}
