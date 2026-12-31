#if os(macOS)
import Foundation
import Network

/// Lines to the forged on this Mac and back, by its Unix socket.
actor SocketLines: Lines {
    enum End: Error {
        /// No forged answers there.
        case notThere
        case closed
        /// More came without an end than a line may have.
        case tooLong
    }

    /// The longest line that's taken. A chat's page is far under it.
    static let longest = 64 * 1_024 * 1_024
    private static let piece = 256 * 1_024
    private static let newline = UInt8(ascii: "\n")

    private let connection: NWConnection
    private var buffer = Data()
    /// How much of `buffer` was looked through for a line's end.
    private var searched = 0

    init(to socket: String) {
        connection = NWConnection(to: .unix(path: socket), using: .tcp)
    }

    /// Throws if nobody listens there.
    func open() async throws {
        let (states, state) = AsyncStream<NWConnection.State>.makeStream()
        connection.stateUpdateHandler = { state.yield($0) }
        connection.start(queue: .global(qos: .userInitiated))
        defer { connection.stateUpdateHandler = nil }
        for await now in states {
            switch now {
            case .ready: return
            // A socket nobody listens on is waited for, which is the link's.
            case .waiting, .failed, .cancelled:
                connection.cancel()
                throw End.notThere
            default: continue
            }
        }
        throw End.notThere
    }

    func send(_ line: String) async throws {
        try await withCheckedThrowingContinuation { (sent: CheckedContinuation<Void, any Error>) in
            connection.send(
                content: Data((line + "\n").utf8),
                completion: .contentProcessed { error in
                    if let error { sent.resume(throwing: error) } else { sent.resume() }
                })
        }
    }

    func next() async throws -> String {
        while true {
            if let line = takeLine() { return line }
            guard buffer.count <= Self.longest else {
                close()
                throw End.tooLong
            }
            buffer.append(try await receive())
        }
    }

    func close() {
        connection.cancel()
    }

    private func takeLine() -> String? {
        let from = buffer.startIndex + searched
        guard let end = buffer[from...].firstIndex(of: Self.newline) else {
            searched = buffer.count
            return nil
        }
        let line = String(decoding: buffer[..<end], as: UTF8.self)
        buffer = Data(buffer[(end + 1)...])
        searched = 0
        return line
    }

    private func receive() async throws -> Data {
        try await withCheckedThrowingContinuation { got in
            connection.receive(minimumIncompleteLength: 1, maximumLength: Self.piece) {
                data, _, _, error in
                if let data, !data.isEmpty {
                    got.resume(returning: data)
                } else {
                    got.resume(throwing: error ?? End.closed)
                }
            }
        }
    }
}
#endif
