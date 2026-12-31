import ForgeLink
import ForgeWire
import Foundation

/// A phone that asks to be paired, and shows its digits until somebody
/// compared them on the Mac (docs/spec-relay.md §4.5).
public struct Asking: Sendable {
    /// What the phone is once it's paired. It must connect at once: a Mac
    /// that doesn't see it again within 30 seconds forgets it.
    public struct Paired: Hashable, Sendable {
        /// By the phone's own door.
        public var way: Way
        /// The phone's number on the Mac.
        public var number: Int
        /// The Mac's name.
        public var mac: String

        /// Throws `LinkError.unreadable` if the Mac's answer pairs nobody, or
        /// gives a door that is none.
        init(_ hello: Hello, by code: PairingCode) throws {
            guard let paired = hello.paired, paired.door.isDoor else { throw LinkError.unreadable }
            way = Way(relay: code.relay, place: code.place, door: paired.door, mac: code.mac)
            (number, mac) = (paired.number, hello.mac)
        }
    }

    /// Six of them. The Mac asks whether they're the same as its own.
    public let digits: String

    private let code: PairingCode
    private let lines: PhoneLines
    private let hello: Task<Hello, any Error>

    /// Comes in by the pairing door and asks. `connection` holds the key made
    /// for this Mac, `answerKey` is the public half of the one that will sign
    /// answers; a phone without Face ID or Touch ID has none.
    ///
    /// Throws a `PhoneError`, a `SocketEnd` or a `LinkError`, or whatever a
    /// cancelled task ends with. Whoever made the keys deletes them then, as
    /// when `answer` throws.
    public static func start(
        with code: PairingCode, name: String, connection: any PhoneSigner, answerKey: Data?,
        client: String, patience: Patience = Patience()
    ) async throws -> Asking {
        let lines = try PhoneLines(
            Way(pairing: code), signer: connection, client: client)
        try await withTaskCancellationHandler {
            try await lines.shakeHands(within: patience.handshake)
        } onCancel: {
            Task { await lines.close() }
        }
        // Whoever left sends no secret.
        guard !Task.isCancelled else {
            await lines.close()
            throw CancellationError()
        }
        guard let mac = await lines.macKey else { throw PhoneError.NotOpen }
        let digits: String
        do {
            digits = try pairingDigits(
                mac: mac, connectionKey: connection.publicKey(), answerKey: answerKey,
                secret: code.secret)
        } catch {
            await lines.close()
            throw error
        }
        let pair = HelloParams.Pairing(
            secret: Secret(code.secret.hex), name: name,
            answerKey: answerKey?.base64EncodedString())
        let params = HelloParams(client: client, phone: RelayConnector.version, pair: pair)
        // It has one line: this one, and never a ping.
        let calls = Calls(over: lines, patience: patience) { _ in }
        let hello = Task {
            let hello = try await calls.begin(with: params).hello
            await lines.close()
            return hello
        }
        return Asking(digits: digits, code: code, lines: lines, hello: hello)
    }

    /// Waits for the answer on the Mac.
    public func answer() async throws -> Paired {
        try Paired(try await hello.value, by: code)
    }

    /// Stops asking. The Mac says that the phone left.
    public func cancel() async {
        await lines.close()
    }
}
