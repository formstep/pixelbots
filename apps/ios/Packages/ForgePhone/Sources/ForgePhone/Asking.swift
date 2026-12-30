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
    /// Throws a `PhoneError`, a `SocketEnd` or a `LinkError`. Whoever made
    /// the keys deletes them then, as when `answer` throws.
    public static func start(
        with code: PairingCode, name: String, connection: any PhoneSigner, answerKey: Data?,
        client: String, patience: Patience = Patience()
    ) async throws -> Asking {
        let lines = try PhoneLines(
            Way(pairing: code), signer: connection, client: client)
        try await lines.shakeHands(within: patience.handshake)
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
        let params = HelloParams(client: client, phone: RelayLink.version, pair: pair)
        // It has one line: this one, and never a ping.
        let calls = Calls(over: lines, patience: patience) { _ in }
        let hello = Task {
            let reading = Task { await calls.run() }
            do {
                let hello = try await calls.hello(params)
                await lines.close()
                return hello
            } catch {
                await lines.close()
                let end = await reading.value
                throw error as? LinkError == .notConnected ? end : error
            }
        }
        return Asking(digits: digits, code: code, lines: lines, hello: hello)
    }

    /// Waits for the answer on the Mac.
    public func answer() async throws -> Paired {
        let hello = try await hello.value
        guard let paired = hello.paired, paired.door.bare.wholeMatch(of: /[0-9a-f]{32}/) != nil
        else { throw LinkError.unreadable }
        let way = Way(relay: code.relay, place: code.place, door: paired.door, mac: code.mac)
        return Paired(way: way, number: paired.number, mac: hello.mac)
    }

    /// Stops asking. The Mac says that the phone left.
    public func cancel() async {
        await lines.close()
    }
}
