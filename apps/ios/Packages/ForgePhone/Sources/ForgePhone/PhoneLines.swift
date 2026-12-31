import ForgeLink
import Foundation

/// Lines to the Mac and back: a socket to the relay, and in it the TLS that
/// the relay can't read (docs/spec-relay.md §4.3).
actor PhoneLines: Lines {
    private let socket: any PieceSocket
    private let channel: PhoneChannel

    /// `signer` holds the phone's connection key.
    init(_ way: Way, signer: any PhoneSigner, client: String) throws {
        // The key first: a phone that has none doesn't knock.
        let channel = try PhoneChannel(mac: way.mac, signer: signer)
        self.init(RelaySocket(try way.request(as: client)), channel)
    }

    init(_ socket: any PieceSocket, _ channel: PhoneChannel) {
        (self.socket, self.channel) = (socket, channel)
    }

    /// Makes sure of the Mac, and shows it who this phone is. Throws
    /// `LinkError.noAnswer` when that takes longer than `limit`, and
    /// `SocketEnd.unreachable` when not even the relay answered by then.
    func shakeHands(within limit: Duration) async throws {
        let isLate = Task {
            guard (try? await Task.sleep(for: limit)) != nil else { return false }
            socket.close()
            return true
        }
        do {
            flush()
            while !channel.isOpen() { try await takeIn() }
            isLate.cancel()
        } catch {
            isLate.cancel()
            guard await isLate.value else { throw error }
            if socket.isReached { throw LinkError.noAnswer }
            throw SocketEnd.unreachable
        }
    }

    /// The Mac's public key, once hands were shaken.
    var macKey: Data? { channel.macKey() }

    func send(_ line: String) throws {
        do {
            try channel.sendLine(line: line)
        } catch PhoneError.LineTooLong {
            throw LineIsTooLong()
        }
        flush()
    }

    func next() async throws -> String {
        while true {
            do {
                if let line = try channel.nextLine() { return line }
            } catch {
                leave()
                throw error
            }
            try await takeIn()
        }
    }

    func close() {
        channel.close()
        leave()
    }

    /// Whatever goes wrong here ends the socket too: nobody reads it again.
    private func takeIn() async throws {
        do {
            try channel.received(bytes: try await socket.receive())
        } catch {
            leave()
            throw error
        }
        flush()
    }

    private func flush() {
        while let piece = channel.toSend() { socket.send(piece) }
    }

    /// Sends TLS's last words and ends the socket.
    private func leave() {
        flush()
        socket.close()
    }
}
