import ForgeLink
import ForgeWire
import Foundation
import Synchronization

/// The way to a Mac this phone is paired with, through its relay. It connects
/// once each time it's asked to, and says how that ended; when to ask again
/// comes with the connection's life (docs/spec-ios.md §10.1).
public final class RelayLink: Link {
    /// The version of what a phone and a Mac say to each other that this app
    /// speaks.
    static let version = 1

    public let states: AsyncStream<LinkState>
    public let notes: AsyncStream<Note>

    private let state: AsyncStream<LinkState>.Continuation
    private let note: AsyncStream<Note>.Continuation
    private let way: Way
    private let signer: any PhoneSigner
    private let client: String
    private let patience: Patience

    private struct Now {
        /// Whether it connects, or is connected.
        var isOn = false
        /// Whether the app asked it to end.
        var isLeaving = false
        var lines: PhoneLines?
        /// Once the hello was answered.
        var calls: Calls?
    }
    private let now = Mutex(Now())

    /// `signer` holds the connection key made at pairing. `client` is what
    /// the app calls itself, such as `forge-ios/0.1`.
    public init(
        _ way: Way, signer: any PhoneSigner, client: String, patience: Patience = Patience()
    ) {
        (self.way, self.signer, self.client, self.patience) = (way, signer, client, patience)
        (states, state) = AsyncStream.makeStream()
        (notes, note) = AsyncStream.makeStream()
    }

    public func connect() {
        now.withLock { now in
            guard !now.isOn else { return }
            now.isOn = true
            state.yield(.connecting)
            Task { await live() }
        }
    }

    public func close() {
        let lines = now.withLock { now in
            if now.isOn { now.isLeaving = true }
            return now.lines
        }
        if let lines { Task { await lines.close() } }
    }

    public func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        guard let calls = now.withLock(\.calls) else { throw LinkError.notConnected }
        return try await calls.call(method, params)
    }

    /// One connection, from its beginning to its end.
    private func live() async {
        var why = Why.left
        do {
            let lines = try PhoneLines(way, signer: signer, client: client)
            try await talk(over: lines)
        } catch {
            why = Why(error)
        }
        // In one step, so that a new one's states come after this one's end.
        now.withLock { now in
            state.yield(.closed(now.isLeaving ? .left : why))
            now = Now()
        }
    }

    private func talk(over lines: PhoneLines) async throws {
        let isLeaving = now.withLock { now in
            now.lines = lines
            return now.isLeaving
        }
        if isLeaving {
            await lines.close()
            return
        }
        try await lines.shakeHands(within: patience.handshake)
        let calls = Calls(over: lines, patience: patience) { [note] in note.yield($0) }
        let reading = Task { await calls.run() }
        do {
            let hello = try await calls.hello(HelloParams(client: client, phone: Self.version))
            now.withLock { now in
                now.calls = calls
                state.yield(.open(hello))
            }
        } catch {
            await lines.close()
            let end = await reading.value
            // Without an answer, how the connection ended says more.
            throw error as? LinkError == .notConnected ? end : error
        }
        await calls.keepAlive()
        throw await reading.value
    }
}

extension Why {
    /// What the end of a connection means to whoever holds the phone.
    init(_ error: any Error) {
        switch error {
        case SocketEnd.closed(.door): self = .notLetIn
        case SocketEnd.closed(.noMac), SocketEnd.closed(.again): self = .macAway
        case SocketEnd.closed(.tooMany), SocketEnd.refused(.slowDown): self = .tooMany
        case SocketEnd.offline: self = .offline
        case is SocketEnd: self = .relayAway
        case PhoneError.WrongKey: self = .wrongMac
        case LinkError.refused(let refusal) where refusal.code == RpcError.versionMismatch:
            // Without a word it knows, the app doesn't send you to the store.
            self = .update(refusal.update == .known(.app) ? .app : .mac, words: refusal.message)
        // The Mac's end is what didn't answer, or ended it.
        default: self = .macAway
        }
    }
}
