import ForgeLink
import ForgeWire
import os

/// Makes the connections to a Mac this phone is paired with, through its
/// relay. Each knocks by the phone's own door, and says nothing before it's
/// sure of the Mac's key.
struct RelayConnector: Connector {
    /// The version of what a phone and a Mac say to each other that this app
    /// speaks.
    static let version = 1

    private static let log = Logger(subsystem: "forge", category: "relay")

    private let way: Way
    private let signer: any PhoneSigner
    private let client: String
    private let patience: Patience

    /// `signer` holds the connection key made at pairing. `client` is what
    /// the app calls itself, such as `forge-ios/0.1`.
    init(
        _ way: Way, signer: any PhoneSigner, client: String, patience: Patience = Patience()
    ) {
        (self.way, self.signer, self.client, self.patience) = (way, signer, client, patience)
    }

    func connect(
        open: @escaping @Sendable (Hello, Calls) -> Void,
        take: @escaping @Sendable (Note) -> Void
    ) async -> Ending {
        let end: any Error
        do {
            let lines = try PhoneLines(way, signer: signer, client: client)
            end = try await withTaskCancellationHandler {
                try await talk(over: lines, open: open, take: take)
            } onCancel: {
                Task { await lines.close() }
            }
        } catch {
            end = error
        }
        if case SocketEnd.closed(let why) = end { Self.logIfOurs(why) }
        return Ending(end)
    }

    /// Gives why the connection ended once it was open, and throws if it
    /// never was.
    private func talk(
        over lines: PhoneLines, open: @Sendable (Hello, Calls) -> Void,
        take: @escaping @Sendable (Note) -> Void
    ) async throws -> any Error {
        try await lines.shakeHands(within: patience.handshake)
        let calls = Calls(over: lines, patience: patience, take: take)
        let (hello, reading) = try await calls.begin(
            with: HelloParams(client: client, phone: Self.version))
        open(hello, calls)
        await calls.keepAlive()
        return await reading.value
    }

    /// The two that only a mistake in this app brings.
    private static func logIfOurs(_ why: CloseReason) {
        guard why == .badFrame || why == .tooLarge else { return }
        log.error("the relay closed the socket: \(String(describing: why), privacy: .public)")
    }
}

extension LastingLink {
    /// The link to a Mac this phone is paired with.
    convenience init(
        _ way: Way, signer: any PhoneSigner, client: String, answerMeans: AnswerMeans = .none,
        networks: AsyncStream<PhoneNetwork?> = PhoneNetwork.changes()
    ) {
        self.init(
            over: RelayConnector(way, signer: signer, client: client), networks: networks,
            answerMeans: answerMeans)
    }
}

extension Ending {
    /// What the end of a connection means for the next one.
    init(_ error: any Error) {
        switch error {
        case let end as SocketEnd: self.init(end)
        case PhoneError.WrongKey: self = .known(.wrongMac)
        case LinkError.refused(let refusal) where refusal.code == RpcError.versionMismatch:
            // Without a word it knows, the app doesn't send you to the store.
            let side: Why.Side = refusal.update == .known(.app) ? .app : .mac
            self = .known(.update(side, words: refusal.message))
        // The Mac's end is what didn't answer, or ended it.
        default: self = .known(.macAway)
        }
    }

    private init(_ end: SocketEnd) {
        switch end {
        case .closed(.door): self = .known(.notLetIn)
        case .closed(.noMac): self = .known(.macAway)
        case .closed(.again): self = .again
        case .closed(.tooMany), .refused(.slowDown): self = .known(.tooMany)
        case .offline: self = .known(.offline)
        case .closed, .lost: self = .lost
        // Whoever answered there, it's no relay that works.
        case .refused, .noRelay, .nonsense, .unreachable: self = .unreached
        }
    }
}
