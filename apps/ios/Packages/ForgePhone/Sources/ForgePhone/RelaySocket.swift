import Foundation

/// How the socket to the relay ended, or why there was none
/// (docs/spec-relay.md §3.6).
public enum SocketEnd: Error, Hashable, Sendable {
    /// The relay closed it, and says why.
    case closed(CloseReason)
    /// The relay refused it before it was open.
    case refused(RelayRefusal)
    /// Whoever answers there isn't a relay.
    case noRelay
    case unreachable
    /// This phone has no network.
    case offline
    /// It was open, and ended without a reason of the relay's.
    case lost
    /// The relay sent what no relay sends.
    case nonsense
}

/// A socket that carries pieces of the TLS between the phone and the Mac.
protocol PieceSocket: Sendable {
    /// Queues a piece behind those before it. That one didn't go shows when
    /// the next is received.
    func send(_ piece: Data)
    /// The next piece, for one reader. Throws a `SocketEnd`.
    func receive() async throws -> Data
    func close()
}

/// The WebSocket to a relay.
final class RelaySocket: NSObject, PieceSocket, URLSessionTaskDelegate {
    /// Nothing of a connection is kept for the next one, nor on the disk.
    private static let session: URLSession = {
        let settings = URLSessionConfiguration.ephemeral
        settings.urlCache = nil
        settings.httpCookieStorage = nil
        settings.urlCredentialStorage = nil
        return URLSession(configuration: settings)
    }()

    private let task: URLSessionWebSocketTask

    init(_ request: URLRequest) {
        task = Self.session.webSocketTask(with: request)
        task.maximumMessageSize = Int(relayWire().longestMessage)
        super.init()
        task.delegate = self
        task.resume()
    }

    /// Queued at once and in order, which the `async` one can't promise.
    func send(_ piece: Data) {
        task.send(.data(piece)) { _ in }
    }

    func receive() async throws -> Data {
        let message: URLSessionWebSocketTask.Message
        do {
            message = try await task.receive()
        } catch {
            throw end(error)
        }
        guard case .data(let piece) = message else { throw SocketEnd.nonsense }
        return piece
    }

    func close() {
        task.cancel(with: .normalClosure, reason: nil)
    }

    private func end(_ error: any Error) -> SocketEnd {
        if let code = UInt16(exactly: task.closeCode.rawValue), let why = closeReason(code: code) {
            return .closed(why)
        }
        if let status = (task.response as? HTTPURLResponse)?.statusCode {
            if status == 101 { return .lost }
            let why = UInt16(exactly: status).flatMap(relayRefusal)
            return why.map(SocketEnd.refused) ?? .noRelay
        }
        return (error as? URLError)?.code == .notConnectedToInternet ? .offline : .unreachable
    }

    /// A relay sends a phone nowhere else: its door would go along.
    func urlSession(
        _ session: URLSession, task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest
    ) async -> URLRequest? {
        nil
    }
}
