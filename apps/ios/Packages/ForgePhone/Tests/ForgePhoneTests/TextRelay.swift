import Foundation
import Network

/// A WebSocket on this Mac that sends each phone one message, a text or a
/// piece, if it has one, and then keeps the socket open.
final class TextRelay: Sendable {
    private let listener: NWListener
    private let left: AsyncStream<Void>
    private let leaves: AsyncStream<Void>.Continuation

    /// `127.0.0.1:<port>`
    let address: String

    /// `pongs` is whether it answers a ping.
    convenience init(_ words: String? = "hello", pongs: Bool = true) async throws {
        try await self.init(words.map { (Data($0.utf8), .text) }, pongs: pongs)
    }

    /// It sends a piece, as a relay does.
    convenience init(piece: Data) async throws {
        try await self.init((piece, .binary), pongs: true)
    }

    private init(_ first: (Data, NWProtocolWebSocket.Opcode)?, pongs: Bool) async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let webSocket = NWProtocolWebSocket.Options()
        webSocket.autoReplyPing = pongs
        parameters.defaultProtocolStack.applicationProtocols.insert(webSocket, at: 0)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        (left, leaves) = AsyncStream.makeStream()
        let (states, state) = AsyncStream<NWListener.State>.makeStream()
        listener.stateUpdateHandler = { state.yield($0) }
        listener.newConnectionHandler = { [leaves] in Self.serve($0, first, leaves) }
        listener.start(queue: .global())
        for await now in states {
            if case .ready = now { break }
            if case .failed(let why) = now { throw why }
        }
        address = "127.0.0.1:\(listener.port?.rawValue ?? 0)"
    }

    deinit { listener.cancel() }

    /// Whether a phone closed its socket, within a few seconds.
    func wasLeft() async -> Bool {
        let late = Task { [leaves] in
            guard (try? await Task.sleep(for: .seconds(5))) != nil else { return }
            leaves.finish()
        }
        defer { late.cancel() }
        for await _ in left { return true }
        return false
    }

    private static func serve(
        _ connection: NWConnection, _ first: (Data, NWProtocolWebSocket.Opcode)?,
        _ leaves: AsyncStream<Void>.Continuation
    ) {
        connection.start(queue: .global())
        if let (content, kind) = first {
            let message = NWConnection.ContentContext(
                identifier: "message", metadata: [NWProtocolWebSocket.Metadata(opcode: kind)])
            connection.send(
                content: content, contentContext: message,
                completion: .contentProcessed { _ in })
        }
        listen(to: connection, leaves)
    }

    private static func listen(
        to connection: NWConnection, _ leaves: AsyncStream<Void>.Continuation
    ) {
        connection.receiveMessage { _, context, _, error in
            let said = context?.protocolMetadata(definition: NWProtocolWebSocket.definition)
            let isClose = (said as? NWProtocolWebSocket.Metadata)?.opcode == .close
            if isClose || error != nil {
                leaves.yield()
                connection.cancel()
            } else {
                listen(to: connection, leaves)
            }
        }
    }
}
