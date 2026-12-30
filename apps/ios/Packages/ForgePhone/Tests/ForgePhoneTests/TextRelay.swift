import Foundation
import Network

/// A WebSocket on this Mac that sends each phone a text and then keeps the
/// socket open.
final class TextRelay: Sendable {
    private let listener: NWListener
    private let left: AsyncStream<Void>
    private let leaves: AsyncStream<Void>.Continuation

    /// `127.0.0.1:<port>`
    let address: String

    init() async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        parameters.defaultProtocolStack.applicationProtocols.insert(
            NWProtocolWebSocket.Options(), at: 0)
        let listener = try NWListener(using: parameters)
        self.listener = listener
        (left, leaves) = AsyncStream.makeStream()
        let (states, state) = AsyncStream<NWListener.State>.makeStream()
        listener.stateUpdateHandler = { state.yield($0) }
        listener.newConnectionHandler = { [leaves] in Self.serve($0, leaves) }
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
        _ connection: NWConnection, _ leaves: AsyncStream<Void>.Continuation
    ) {
        connection.start(queue: .global())
        let text = NWConnection.ContentContext(
            identifier: "text", metadata: [NWProtocolWebSocket.Metadata(opcode: .text)])
        connection.send(
            content: Data("hello".utf8), contentContext: text, completion: .contentProcessed { _ in })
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
