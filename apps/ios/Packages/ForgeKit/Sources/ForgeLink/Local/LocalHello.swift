import ForgeWire

/// What a client on forged's own Mac says first, by its socket. A paired
/// phone's hello is another one (`HelloParams`).
struct LocalHelloParams: Encodable, Sendable {
    /// `forge-mac/0.1`
    var client: String
    var `protocol`: Int
}

/// forged's answer to it.
struct LocalHello: Decodable, Sendable {
    var daemonVersion: String
    var `protocol`: Int
}

/// The version of what a client and forged say to each other by the socket.
/// A test holds it to forge-proto's.
enum LocalProtocol {
    static let version = 41
}

extension Calls {
    /// Says hello as a client on this Mac and reads from then on, as `begin`
    /// does for a phone. `mac` is what this Mac is called: forged doesn't say.
    func beginHere(
        as client: String, on mac: String
    ) async throws -> (hello: Hello, reading: Task<any Error, Never>) {
        let reading = Task { await run() }
        do {
            let params = LocalHelloParams(client: client, protocol: LocalProtocol.version)
            let answer = try await call(.hello, Wire.encode(params))
            guard (try? Wire.decode(LocalHello.self, from: answer)) != nil else {
                throw LinkError.unreadable
            }
            return (Hello(mac: mac), reading)
        } catch {
            await end()
            let end = await reading.value
            // Without an answer, how the connection ended says more.
            throw [.notConnected, .cut].contains(error as? LinkError) ? end : error
        }
    }
}
