import Foundation
import Network
import Synchronization

/// Something on this Mac that answers each request with the same HTTP and is
/// no relay. It keeps what it was asked.
final class OddRelay: Sendable {
    private let listener: NWListener
    /// None is a relay that takes the request and says nothing.
    private let answer: String?
    private let heard = Mutex<[String]>([])

    /// `127.0.0.1:<port>`
    let address: String
    var requests: [String] { heard.withLock(\.self) }

    init(_ answer: String?) async throws {
        let parameters = NWParameters.tcp
        parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        let listener = try NWListener(using: parameters)
        (self.listener, self.answer) = (listener, answer)
        let (states, state) = AsyncStream<NWListener.State>.makeStream()
        let (connections, connection) = AsyncStream<NWConnection>.makeStream()
        listener.stateUpdateHandler = { state.yield($0) }
        listener.newConnectionHandler = { connection.yield($0) }
        listener.start(queue: .global())
        for await now in states {
            if case .ready = now { break }
            if case .failed(let why) = now { throw why }
        }
        address = "127.0.0.1:\(listener.port?.rawValue ?? 0)"
        Task { [weak self] in
            for await connection in connections { self?.serve(connection) }
        }
    }

    deinit { listener.cancel() }

    private func serve(_ connection: NWConnection) {
        connection.start(queue: .global())
        connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { data, _, _, _ in
            self.heard.withLock { $0.append(String(decoding: data ?? Data(), as: UTF8.self)) }
            guard let answer = self.answer else {
                // Until the phone goes.
                connection.receive(minimumIncompleteLength: 1, maximumLength: 1) { _, _, _, _ in
                    connection.cancel()
                }
                return
            }
            connection.send(
                content: Data(answer.utf8), isComplete: true,
                completion: .contentProcessed { _ in })
        }
    }
}
