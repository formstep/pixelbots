import ForgeLink
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgePhone

private let door = String(repeating: "d0", count: 16)

private func way(to relay: String) -> Way {
    Way(relay: relay, place: Data(repeating: 0xa1, count: 16), door: Secret(door),
        mac: Data(repeating: 7, count: 32))
}

private func link(to relay: String, _ patience: Patience = Patience()) -> RelayLink {
    RelayLink(way(to: relay), signer: SoftwareSigner(), client: "forge-ios/test", patience: patience)
}

/// What it says until it isn't connected any more.
private func states(of link: RelayLink) async -> [LinkState] {
    var said: [LinkState] = []
    for await state in link.states {
        said.append(state)
        if case .closed = state { break }
    }
    return said
}

@Test func onlyThisMachineIsReachedWithoutTLS() throws {
    let address = { try way(to: $0).request(as: "x").url?.absoluteString }
    #expect(try address("relay.example") == "wss://relay.example/v1/phone")
    #expect(try address("relay.example:8443") == "wss://relay.example:8443/v1/phone")
    #expect(try address("127.0.0.1.example") == "wss://127.0.0.1.example/v1/phone")
    #expect(try address("localhost.example:80") == "wss://localhost.example:80/v1/phone")
    #expect(try address("localhost:8787") == "ws://localhost:8787/v1/phone")
    #expect(try address("127.0.0.1") == "ws://127.0.0.1/v1/phone")
}

/// An address is checked when it's read; what isn't one gets no door.
@Test(arguments: ["", "me@relay.example", "relay.example/elsewhere", "relay.example?a", "a b"])
func whatIsNoAddressIsntAsked(relay: String) {
    #expect(throws: PhoneError.self) { try way(to: relay).request(as: "x") }
}

/// The relay reads them from the headers alone, and Cloudflare may refuse a
/// library's own name.
@Test(.timeLimit(.minutes(1)))
func aPhoneSaysWhereItWantsToInTheHeaders() async throws {
    let relay = try await OddRelay("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
    let link = link(to: relay.address)
    link.connect()
    #expect(await states(of: link) == [.connecting, .closed(.relayAway)])
    let lines = try #require(relay.requests.first).components(separatedBy: "\r\n")
    #expect(lines.first == "GET /v1/phone HTTP/1.1")
    let headers = lines.dropFirst().map { $0.lowercased() }
    #expect(headers.contains("forge-place: " + String(repeating: "a1", count: 16)))
    #expect(headers.contains("forge-door: \(door)"))
    #expect(headers.filter { $0.hasPrefix("user-agent:") } == ["user-agent: forge-ios/test"])
    #expect(!headers.contains { $0.hasPrefix("cookie:") })
}

@Test(.timeLimit(.minutes(1)), arguments: [
    ("429 Too Many Requests", Why.tooMany), ("500 Internal Server Error", .relayAway),
    ("200 OK", .relayAway),
])
func aRelayThatRefusesIsToldApart(status: String, why: Why) async throws {
    let relay = try await OddRelay("HTTP/1.1 \(status)\r\nContent-Length: 0\r\n\r\n")
    let link = link(to: relay.address)
    link.connect()
    #expect(await states(of: link) == [.connecting, .closed(why)])
}

/// Its door would go along.
@Test(.timeLimit(.minutes(1)))
func aPhoneIsntSentToAnotherRelay() async throws {
    let other = try await OddRelay("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
    let relay = try await OddRelay(
        "HTTP/1.1 302 Found\r\nLocation: http://\(other.address)/v1/phone\r\nContent-Length: 0\r\n\r\n")
    let link = link(to: relay.address)
    link.connect()
    #expect(await states(of: link) == [.connecting, .closed(.relayAway)])
    #expect(relay.requests.count == 1)
    #expect(other.requests.isEmpty)
}

@Test(.timeLimit(.minutes(1)))
func withoutAConnectionNothingIsAskedAndItCanBeTriedAgain() async throws {
    // Nobody listens there.
    let link = link(to: "127.0.0.1:1")
    await #expect(throws: LinkError.notConnected) { try await link.call(.botList, Data("{}".utf8)) }
    for _ in 0..<2 {
        link.connect()
        #expect(await states(of: link) == [.connecting, .closed(.relayAway)])
    }
}

/// A socket in a test's hands.
private final class HeldSocket: PieceSocket {
    let sent = Mutex<[Data]>([])
    private let coming: AsyncThrowingStream<Data, any Error>
    private let says: AsyncThrowingStream<Data, any Error>.Continuation

    private let closed = Mutex(false)
    var isClosed: Bool { closed.withLock(\.self) }

    /// It gives the pieces, and then ends with `end` or stays open.
    init(_ pieces: [Data] = [], end: SocketEnd? = nil) {
        (coming, says) = AsyncThrowingStream.makeStream()
        pieces.forEach { says.yield($0) }
        if let end { says.finish(throwing: end) }
    }

    func send(_ piece: Data) { sent.withLock { $0.append(piece) } }
    func receive() async throws -> Data {
        for try await piece in coming { return piece }
        throw SocketEnd.lost
    }
    func close() {
        closed.withLock { $0 = true }
        says.finish()
    }
}

private func lines(over socket: HeldSocket) throws -> PhoneLines {
    let channel = try PhoneChannel(mac: Data(repeating: 7, count: 32), signer: SoftwareSigner())
    return PhoneLines(socket, channel)
}

/// The Mac sleeps, and its socket still looks open to the relay.
@Test(.timeLimit(.minutes(1)))
func aMacThatShakesNoHandsIsGivenUp() async throws {
    let socket = HeldSocket()
    let lines = try lines(over: socket)
    await #expect(throws: LinkError.noAnswer) {
        try await lines.shakeHands(within: .milliseconds(20))
    }
    #expect(socket.sent.withLock(\.count) == 1)
    #expect(await lines.macKey == nil)
}

/// Nothing is said to whoever isn't the Mac, and what it said is passed on
/// to nobody.
@Test(.timeLimit(.minutes(1)))
func whatIsNoHandshakeEndsIt() async throws {
    let socket = HeldSocket([Data("HTTP/1.1 200 OK\r\n\r\n".utf8)])
    let lines = try lines(over: socket)
    await #expect(throws: PhoneError.self) { try await lines.shakeHands(within: .seconds(10)) }
    await #expect(throws: PhoneError.self) { try await lines.send("hello") }
    #expect(socket.isClosed)
}

/// What the socket itself refuses ends it too, though it's still open.
@Test(.timeLimit(.minutes(1)))
func aSocketThatFailsIsClosed() async throws {
    let shaking = HeldSocket(end: .nonsense)
    let first = try lines(over: shaking)
    await #expect(throws: SocketEnd.nonsense) { try await first.shakeHands(within: .seconds(10)) }
    #expect(shaking.isClosed)

    let reading = HeldSocket(end: .nonsense)
    let second = try lines(over: reading)
    await #expect(throws: SocketEnd.nonsense) { try await second.next() }
    #expect(reading.isClosed)
}

/// The pieces are bytes; text comes from no relay.
@Test(.timeLimit(.minutes(1)))
func aRelayThatSendsTextIsLeft() async throws {
    let relay = try await TextRelay()
    let link = link(to: relay.address)
    link.connect()
    #expect(await states(of: link) == [.connecting, .closed(.relayAway)])
    #expect(await relay.wasLeft())
}

@Test func aRelayIsPingedAsOftenAsTheSpecSays() {
    let pings = RelaySocket.Pings()
    #expect(pings.every == .seconds(25) && pings.within == .seconds(10))
}

/// A network that's gone ends no socket by itself.
@Test(.timeLimit(.minutes(1)))
func aRelayThatAnswersNoPingIsLeft() async throws {
    let relay = try await TextRelay(nil, pongs: false)
    let socket = RelaySocket(
        try way(to: relay.address).request(as: "x"),
        pings: .init(every: .milliseconds(100), within: .milliseconds(200)))
    await #expect(throws: SocketEnd.lost) { try await socket.receive() }
    #expect(await relay.wasLeft())
}

@Test(.timeLimit(.minutes(1)))
func aRelayThatAnswersItsPingsIsKept() async throws {
    let relay = try await TextRelay(nil)
    let socket = RelaySocket(
        try way(to: relay.address).request(as: "x"),
        pings: .init(every: .milliseconds(50), within: .seconds(5)))
    let ended = Mutex(false)
    let reading = Task {
        _ = try? await socket.receive()
        ended.withLock { $0 = true }
    }
    try await Task.sleep(for: .milliseconds(600))
    let hasEnded = ended.withLock(\.self)
    #expect(!hasEnded)
    socket.close()
    await reading.value
    #expect(await relay.wasLeft())
}

@Test func anEndIsSaidAsWhatItMeans() {
    let update = { RpcError(code: 1, message: "old", update: $0) }
    let ends: [(any Error, Why)] = [
        (SocketEnd.closed(.door), .notLetIn), (SocketEnd.closed(.noMac), .macAway),
        (SocketEnd.closed(.tooMany), .tooMany), (SocketEnd.closed(.replaced), .relayAway),
        (SocketEnd.offline, .offline), (SocketEnd.lost, .relayAway),
        (SocketEnd.nonsense, .relayAway), (PhoneError.WrongKey, .wrongMac),
        (PhoneError.Handshake("x"), .macAway), (LinkError.noAnswer, .macAway),
        (LinkError.refused(update(.known(.app))), .update(.app, words: "old")),
        (LinkError.refused(update(.known(.mac))), .update(.mac, words: "old")),
        (LinkError.refused(update(.other("both"))), .update(.mac, words: "old")),
        (LinkError.refused(RpcError(code: 7, message: "no")), .macAway),
    ]
    for (end, why) in ends { #expect(Why(end) == why, "\(end)") }
}
