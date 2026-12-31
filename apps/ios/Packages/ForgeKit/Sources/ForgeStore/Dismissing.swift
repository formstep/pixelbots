import ForgeLink
import ForgeWire
import Foundation

/// Your answer to a mention, from the tap until the Mac no longer lists the
/// ask (docs/spec-ios.md §10.3).
public struct Dismissal: Hashable, Sendable {
    enum State: Hashable, Sendable {
        case going
        /// The connection ended first. The same goes again if it's back soon.
        case lost(since: Int)
        /// It wasn't back in time: whether the ask still waits is read.
        case dropped
        /// The Mac took it.
        case taken
        case failed(String)
    }

    public let answer: AnswerParams.Answer
    let request: UUID
    var state = State.going
    /// Whether the Mac may have done it without this phone knowing. The same
    /// answer goes by the same request then.
    var isOpen = true

    /// For how long the same goes again by itself.
    static let recent = 2 * 60 * 1_000
    nonisolated static let didntReach = "Your answer didn't reach your Mac. Answer again."

    /// Whether it's on its way, or may be. While the Mac `isAway` that ends
    /// with the last try.
    public func isGoing(isAway: Bool) -> Bool {
        switch state {
        case .going, .lost, .taken: true
        case .dropped: !isAway
        case .failed: false
        }
    }

    /// Why it wasn't taken.
    public var failure: String? {
        if case .failed(let words) = state { words } else { nil }
    }
}

extension FactoryStore {
    public func dismissal(of ask: Int) -> Dismissal? { dismissals[ask] }

    /// Answers a mention, and nothing else: whatever another ask lets a bot
    /// do needs more than a tap. It's never held.
    public func answer(mention ask: Int, _ answer: AnswerParams.Answer) async {
        guard isConnected, let info = asks.value?.first(where: { $0.id == ask }),
            case .mention = info.ask, !info.holdsMore
        else { return }
        let before = dismissals[ask]
        guard before?.isGoing(isAway: false) != true else { return }
        let again = before.flatMap { $0.isOpen && $0.answer == answer ? $0.request : nil }
        dismissals[ask] = Dismissal(answer: answer, request: again ?? UUID())
        await give(ask)
    }

    /// The Mac is reached again: an answer whose connection ended just before
    /// goes once more, as it was.
    func sendLostAnswers() {
        for (ask, its) in dismissals {
            guard case .lost(let since) = its.state else { continue }
            if abs(now - since) < Dismissal.recent {
                dismissals[ask]?.state = .going
                Task { await give(ask) }
            } else {
                drop(ask)
            }
        }
    }

    /// Those the Mac lists still wait, and the others are answered.
    func asksWereRead() {
        let waiting = Set((asks.value ?? []).map(\.id))
        for (ask, its) in dismissals {
            guard waiting.contains(ask) else {
                dismissals[ask] = nil
                continue
            }
            switch its.state {
            case .taken: dismissals[ask] = nil
            case .dropped: dismissals[ask]?.state = .failed(Dismissal.didntReach)
            case .going, .lost, .failed: break
            }
        }
    }

    private func give(_ ask: Int) async {
        guard let its = dismissals[ask] else { return }
        let params = AnswerParams(factory: id, id: ask, answer: its.answer, requestId: its.request)
        do {
            let _: Data = try await writes.during {
                try await link.call(.approvalResolve, Wire.encode(params))
            }
            dismissals[ask]?.state = .taken
        } catch LinkError.cut, LinkError.notConnected {
            return lose(ask)
        } catch {
            if case LinkError.refused = error { dismissals[ask]?.isOpen = false }
            dismissals[ask]?.state = .failed(Self.words(for: error) ?? Self.noAnswer)
        }
        self.ask(.asks)
    }

    private func lose(_ ask: Int) {
        // Without that the Mac could do it twice.
        guard link.writesOnce else { return drop(ask) }
        let lost = Dismissal.State.lost(since: now)
        dismissals[ask]?.state = lost
        Task {
            try? await Task.sleep(for: .milliseconds(Dismissal.recent))
            if dismissals[ask]?.state == lost { drop(ask) }
        }
    }

    private func drop(_ ask: Int) {
        dismissals[ask]?.state = .dropped
        dismissals[ask]?.isOpen = false
        if isConnected { self.ask(.asks) }
    }
}
