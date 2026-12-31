import ForgeLink
import ForgeWire
import Foundation
import LocalAuthentication

/// Pairs this phone by a code: makes the keys, asks the Mac, and keeps the
/// pairing once somebody confirmed it there. Every other way out deletes the
/// keys (docs/spec-ios.md §5.1, §9.1).
public struct Pairer: Sendable {
    /// A Mac that was asked. A test has its own.
    struct Asked: Sendable {
        var digits: String
        var answer: @Sendable () async throws -> Asking.Paired
        var cancel: @Sendable () async -> Void
    }
    typealias Ask = @Sendable (PairingCode, _ name: String, NewKeys) async throws -> Asked

    private let pairings: Pairings
    private let name: String
    private let ask: Ask

    /// `name` is what the phone calls itself, `client` what the app does,
    /// such as `forge-ios/0.1`.
    public init(_ pairings: Pairings, name: String, client: String) {
        self.init(pairings, name: name) { code, name, keys in
            let asking = try await Asking.start(
                with: code, name: name, connection: keys.connection, answerKey: keys.answerKey,
                client: client)
            return Asked(
                digits: asking.digits, answer: { try await asking.answer() },
                cancel: { await asking.cancel() })
        }
    }

    init(_ pairings: Pairings, name: String, ask: @escaping Ask) {
        (self.pairings, self.name, self.ask) = (pairings, name, ask)
    }

    /// `show` gets the six digits, to compare with the Mac's. Cancelling the
    /// task it runs in stops the pairing.
    ///
    /// Connect with what it returns at once: a Mac that doesn't see the phone
    /// again within 30 seconds forgets it.
    public func pair(
        with code: PairingCode, show: @Sendable (String) async -> Void
    ) async throws(PairingEnd) -> Pairing {
        let keys: NewKeys
        do {
            keys = try await pairings.makeKeys(for: code.place)
        } catch {
            throw PairingEnd(keeping: error)
        }
        do {
            let paired = try await confirmed(code, keys, show)
            // The Mac forgets a phone that left just now.
            if Task.isCancelled { throw PairingEnd.left }
            do {
                return try await pairings.keep(paired, with: keys, name: name)
            } catch {
                throw PairingEnd(keeping: error)
            }
        } catch {
            // One that can't be deleted opens nothing, and goes at the next
            // start.
            try? await pairings.drop(keys)
            if Task.isCancelled { throw .left }
            throw error as? PairingEnd ?? .unreadable
        }
    }

    private func confirmed(
        _ code: PairingCode, _ keys: NewKeys, _ show: @Sendable (String) async -> Void
    ) async throws(PairingEnd) -> Asking.Paired {
        let asked: Asked
        do {
            asked = try await ask(code, name, keys)
        } catch {
            throw PairingEnd(error, relay: code.relay)
        }
        do {
            return try await withTaskCancellationHandler {
                await show(asked.digits)
                return try await asked.answer()
            } onCancel: {
                Task { await asked.cancel() }
            }
        } catch LinkError.noAnswer {
            throw .ranOut
        } catch {
            throw PairingEnd(error, relay: code.relay)
        }
    }
}

extension PairingEnd {
    /// What the end of a connection means to whoever pairs.
    init(_ error: any Error, relay: String) {
        switch error {
        case let end as SocketEnd: self.init(end, relay: relay)
        case LinkError.refused(let refusal): self.init(refusal)
        case LinkError.noAnswer: self = .noAnswer
        case LinkError.notConnected, LinkError.cut, PhoneError.Closed: self = .ranOut
        case PhoneError.WrongKey: self = .wrongMac
        case PhoneError.Signing: self = .notKept
        default: self = .unreadable
        }
    }

    private init(_ end: SocketEnd, relay: String) {
        switch end {
        case .closed(.door), .closed(.noMac), .closed(.closed), .closed(.again): self = .ranOut
        case .closed(.tooMany), .refused(.slowDown): self = .tooMany
        case .offline: self = .offline
        case .closed, .refused, .noRelay, .unreachable, .lost, .nonsense: self = .relayAway(relay)
        }
    }

    /// Goes by the code and by `why`, never by forged's sentence.
    private init(_ refusal: RpcError) {
        switch (refusal.code, refusal.why) {
        case (RpcError.versionMismatch, _):
            // Without a word it knows, the app doesn't send you to the store.
            self = .update(refusal.update == .known(.app) ? .app : .mac, words: refusal.message)
        case (RpcError.forbidden, .known(.badCode)): self = .badCode
        case (RpcError.forbidden, .known(.refused)): self = .refused
        case (RpcError.forbidden, .known(.notConfirmed)): self = .notConfirmed
        default: self = .said(refusal.message)
        }
    }

    /// Why no key was made, or the pairing wasn't kept.
    fileprivate init(keeping error: any Error) {
        let isOff = (error as? LAError)?.code == .biometryNotAvailable
        self = isOff ? .faceIDOff : .notKept
    }
}
