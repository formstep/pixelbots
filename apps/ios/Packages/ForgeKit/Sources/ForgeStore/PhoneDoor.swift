import ForgeLink
import ForgeWire
import Observation

/// Lets a phone, or another Mac, in: the relay it comes by, the code it
/// gets, and your yes to its digits (docs/spec-relay.md §4.5).
///
/// Only `answer(true)` ever says yes, and only to the digits on screen.
@MainActor @Observable
public final class PhoneDoor {
    public enum Stage: Hashable, Sendable {
        /// No relay is known yet.
        case needsRelay
        /// `why` is forged's words.
        case needsPass(relay: String, why: String)
        case opening
        /// For two minutes, then forged says it ran out.
        case shows(code: String)
        case asks(PairAsks)
        /// You said yes, and it comes back by its own door.
        case checking
        case paired(PairAsks)
        case refused
        case failed(String)
    }

    public private(set) var stage: Stage
    @ObservationIgnored private let link: any DeskLink
    /// The one that's open at forged.
    @ObservationIgnored private var pairing: String?
    @ObservationIgnored private var work: Task<Void, Never>?
    /// Counts the tries: what a try that's over still hears changes nothing.
    @ObservationIgnored private var turn = 0

    init(_ link: any DeskLink, relay: String?) {
        self.link = link
        stage = relay == nil ? .needsRelay : .opening
    }

    /// Opens it by the relay that's known, if there's one.
    public func begin() { if stage == .opening { open() } }

    /// With an empty `pass` it's the one forged keeps.
    public func open(relay: String? = nil, pass: String = "") {
        turn += 1
        stage = .opening
        let params = PairStartParams(relay: relay, pass: pass.isEmpty ? nil : pass)
        work = Task { [turn] in await self.go(params, turn) }
    }

    private func go(_ params: PairStartParams, _ mine: Int) async {
        do {
            let started: PairStarted = try await link.call(.phonePairStart, params)
            guard mine == turn else { return await close(started.pairing) }
            pairing = started.pairing
            stage = .shows(code: started.code)
            let asks: PairAsks = try await link.call(
                .phonePairWait, PairParams(pairing: started.pairing))
            if mine == turn { stage = .asks(asks) }
        } catch {
            guard mine == turn else { return }
            pairing = nil
            if case LinkError.refused(let refusal) = error, let relay = refusal.needsPassFor {
                stage = .needsPass(relay: relay, why: refusal.message)
            } else {
                stage = .failed(FactoryStore.words(for: error) ?? FactoryStore.notReached)
            }
        }
    }

    /// Whether the phone in your hand shows the digits that stand here.
    public func answer(_ isTheirs: Bool) {
        guard case .asks(let asks) = stage, let pairing else { return }
        self.pairing = nil
        stage = .checking
        work = Task { [turn] in
            do {
                let done: PairConfirmed = try await link.call(
                    .phonePairConfirm, PairConfirmParams(pairing: pairing, yes: isTheirs))
                if turn == self.turn { stage = done.number == nil ? .refused : .paired(asks) }
            } catch {
                guard turn == self.turn else { return }
                stage = .failed(FactoryStore.words(for: error) ?? FactoryStore.notReached)
            }
        }
    }

    /// Closes it. One that asked and got no answer isn't let in.
    public func cancel() {
        turn += 1
        guard let pairing else { return }
        self.pairing = nil
        Task { await close(pairing) }
    }

    private func close(_ pairing: String) async {
        // If forged doesn't hear it, the code runs out by itself.
        _ = try? await link.call(.phonePairCancel, Wire.encode(PairParams(pairing: pairing)))
    }

    /// Waits until what's going on is done.
    func settled() async { await work?.value }
}

extension FactoryStore {
    /// None where the forged isn't beside the app.
    public func openDoor() -> PhoneDoor? {
        (link as? any DeskLink).map { PhoneDoor($0, relay: shelf.phones.value?.relay) }
    }

    /// It's shut out at once. Gives what to say if that didn't work.
    public func remove(phone number: Int) async -> String? {
        await change(.phoneRemove, PhoneNumberParams(number: number), then: .phones)
    }
}
