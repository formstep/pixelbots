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
    /// Whether whoever is at the other end ever answered.
    var isReached: Bool { get }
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

    /// How often the relay is asked whether it's still there, and how long
    /// its answer may take (docs/spec-relay.md §3.4).
    struct Pings {
        var every = Duration.seconds(relayWire().pingEvery)
        var within = Duration.seconds(relayWire().pongWithin)
    }

    /// The most bytes a relay sends in one message.
    private static let longest = Int(relayWire().longestMessage)

    /// The system always offers to take messages compressed, a relay on
    /// Cloudflare does so, and TLS only gets longer by it: a few bytes for each
    /// block. The system counts them as they come, so a piece of the longest
    /// kind needs room for those.
    private static let compressing = 1_024

    private let task: URLSessionWebSocketTask
    private let pinging: Task<Void, Never>

    init(_ request: URLRequest, pings: Pings = Pings()) {
        let task = Self.session.webSocketTask(with: request)
        task.maximumMessageSize = Self.longest + Self.compressing
        self.task = task
        pinging = Task { await Self.ping(task, pings) }
        super.init()
        task.delegate = self
        task.resume()
    }

    deinit { pinging.cancel() }

    /// Ends the socket once a pong doesn't come. A network that's gone says
    /// nothing, and while a phone waits for its pairing nobody else asks.
    private static func ping(_ task: URLSessionWebSocketTask, _ pings: Pings) async {
        while (try? await Task.sleep(for: pings.every)) != nil {
            // The system may call back more than once, which a stream takes.
            let (pongs, pong) = AsyncStream<Void>.makeStream()
            task.sendPing { error in
                if error == nil { pong.yield() }
                pong.finish()
            }
            let late = Task {
                try? await Task.sleep(for: pings.within)
                pong.finish()
            }
            let came: Void? = await pongs.first { true }
            late.cancel()
            // It was closed meanwhile, and says goodbye itself.
            if Task.isCancelled { return }
            if came == nil { return task.cancel() }
        }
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
        guard case .data(let piece) = message, piece.count <= Self.longest else {
            throw SocketEnd.nonsense
        }
        return piece
    }

    func close() {
        pinging.cancel()
        task.cancel(with: .normalClosure, reason: nil)
    }

    var isReached: Bool { task.response != nil }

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
