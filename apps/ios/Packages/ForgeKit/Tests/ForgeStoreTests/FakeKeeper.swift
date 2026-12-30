import Synchronization

@testable import ForgeLink

/// A phone's keys in a test's hands: what's kept, and how a pairing goes.
final class FakeKeeper: MacKeeper {
    struct Hand {
        /// The Mac it's paired with, and why it can't be said.
        var mac: KeptMac?
        var end: KeysEnd?
        /// How the next pairing ends; none is a yes from `next`.
        var pairingEnd: PairingEnd?
        var next: KeptMac?
        /// Whether the Mac waits for its `y` until the phone leaves.
        var waits = false
        /// Whether its yes comes in just as the phone leaves.
        var saysYesTooLate = false
        var refusesToForget = false
        /// Whether forgetting takes until this is off again.
        var holdsForgetting = false
        var asked: [String] = []
    }
    let hand = Mutex(Hand())

    var asked: [String] { hand.withLock(\.asked) }

    private func note(_ what: String) { hand.withLock { $0.asked.append(what) } }

    func reading(of text: String) -> CodeReading {
        text == "FORGE1:x" ? .code : text.hasPrefix("FORGE2:") ? .newer : .none
    }

    func current() async throws(KeysEnd) -> KeptMac? {
        note("current")
        let hand = hand.withLock { $0 }
        if let end = hand.end { throw end }
        return hand.mac
    }

    func pair(
        with text: String, show: @escaping @Sendable (String) async -> Void
    ) async throws(PairingEnd) {
        note("pair \(text)")
        await show("482913")
        let hand = hand.withLock { $0 }
        if hand.waits {
            while !Task.isCancelled { try? await Task.sleep(for: .milliseconds(5)) }
            if !hand.saysYesTooLate { throw .left }
        }
        if let end = hand.pairingEnd { throw end }
        self.hand.withLock { ($0.mac, $0.end) = ($0.next, nil) }
    }

    struct Refused: Error {}

    func forget() async throws {
        note("forget")
        while hand.withLock(\.holdsForgetting) { try await Task.sleep(for: .milliseconds(5)) }
        try hand.withLock { hand in
            if hand.refusesToForget { throw Refused() }
            hand.mac = nil
        }
    }
}
