#if os(macOS)
import ForgeWire
import Foundation

/// The way to the forged on this Mac, by its socket. It comes back by itself
/// as a phone's does, and it can write: whoever may open the socket is you.
public final class LocalLink: DeskLink {
    public let canSend = true
    public var states: AsyncStream<LinkState> { lasting.states }
    public var notes: AsyncStream<Note> { lasting.notes }

    private let lasting: LastingLink

    /// `socket` is always said and never guessed, so that a Forge that's
    /// being worked on can't open the one you use. `client` is what the app
    /// calls itself, such as `forge-mac/0.1`.
    public init(socket: String, client: String, mac: String, patience: Patience = Patience()) {
        // A socket on this Mac needs no network, and none ends it.
        let (networks, _) = AsyncStream<PhoneNetwork?>.makeStream()
        lasting = LastingLink(
            over: LocalConnector(socket: socket, client: client, mac: mac, patience: patience),
            networks: networks, patience: patience)
    }

    public func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        try await lasting.call(method, params)
    }

    public func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        try await lasting.call(method, params)
    }

    public func connect() { lasting.connect() }

    public func close() { lasting.close() }
}

/// Makes the connections to the forged on this Mac.
struct LocalConnector: Connector {
    let socket: String
    let client: String
    let mac: String
    var patience = Patience()

    func connect(
        open: @escaping @Sendable (Hello, Calls) -> Void,
        take: @escaping @Sendable (Note) -> Void
    ) async -> Ending {
        let lines = SocketLines(to: socket)
        do {
            let end = try await withTaskCancellationHandler {
                try await lines.open()
                let calls = Calls(over: lines, patience: patience, take: take)
                let (hello, reading) = try await calls.beginHere(as: client, on: mac)
                open(hello, calls)
                await calls.keepAlive()
                return await reading.value
            } onCancel: {
                Task { await lines.close() }
            }
            return Self.ending(end)
        } catch {
            return Self.ending(error)
        }
    }

    /// What the end of a connection means for the next one.
    static func ending(_ error: any Error) -> Ending {
        guard case LinkError.refused(let refusal) = error,
            refusal.code == RpcError.versionMismatch
        else { return .known(.macAway) }
        return .known(.update(.app, words: refusal.message))
    }
}
#endif
