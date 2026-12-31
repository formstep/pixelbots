import ForgeDemo
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// A forged that connects services, in a test's hands.
private final class Porter: DeskLink {
    struct Hand {
        var page: String?
        var connectFails: String?
        var waitFails: String?
        var holdsStart = false
        var asked: [String] = []
    }
    let hand = Mutex(Hand())
    private let demo = DemoLink()

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    let canSend = true
    var asked: [String] { hand.withLock(\.asked) }

    func connect() {}
    func close() {}
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        throw LinkError.notConnected
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        let given = try JSONSerialization.data(
            withJSONObject: JSONSerialization.jsonObject(with: params), options: .sortedKeys)
        hand.withLock { $0.asked.append("\(method.rawValue) \(String(decoding: given, as: UTF8.self))") }
        switch method {
        case .serverConnect:
            while hand.withLock(\.holdsStart) { try? await Task.sleep(for: .milliseconds(5)) }
            try refuse(hand.withLock(\.connectFails))
            let page = hand.withLock(\.page).map { "\"\($0)\"" } ?? "null"
            return Data(#"{"sign_in":\#(page)}"#.utf8)
        case .serverConnectWait:
            try refuse(hand.withLock(\.waitFails))
            return Data("null".utf8)
        default: return Data("null".utf8)
        }
    }

    private func refuse(_ why: String?) throws {
        guard let why else { return }
        throw LinkError.refused(
            try Wire.decode(RpcError.self, from: Data(#"{"code":5,"message":"\#(why)"}"#.utf8)))
    }
}

private func server(_ connect: String) throws -> ServerInfo {
    try Wire.decode(
        ServerInfo.self,
        from: Data(
            #"""
            {"id":"calendar","reach":"https://calendar.example","instances":"shared","running":false,
             "tools":null,"last_error":null,"connect":{"kind":\#(connect)},"connected":false}
            """#.utf8))
}

private let token = #""token""#
private let signIn = #""sign_in""#

@MainActor
@Suite(.timeLimit(.minutes(1))) struct ServerDoorTests {
    @Test func whatItNeedsGoesToForgedAndIsForgotten() async throws {
        let porter = Porter()
        let door = ServerDoor(try server(#""values","names":["A_KEY","A_NAME"]"#), porter, factory: "acme")
        door.begin()
        #expect(door.stage == .needs(["A_KEY", "A_NAME"], why: nil) && porter.asked.isEmpty)
        door.connect(["A_KEY": "s3cret-value", "A_NAME": "kim"])
        await door.settled()
        #expect(door.stage == .connected)
        #expect(
            porter.asked == [
                #"mcp.connect {"factory":"acme","server":"calendar","values":{"A_KEY":"s3cret-value","A_NAME":"kim"}}"#
            ])
        var kept = ""
        dump(door, to: &kept)
        #expect(!kept.contains("s3cret"))
    }

    @Test func aTokenIsAskedForAgainWithWhyItWasntTaken() async throws {
        let porter = Porter()
        porter.hand.withLock { $0.connectFails = "it said 401" }
        let door = ServerDoor(try server(token), porter, factory: "acme")
        door.connect(["token": "abcdefgh"])
        await door.settled()
        #expect(door.stage == .needs(["token"], why: "it said 401"))
    }

    @Test func aSignInWaitsForYou() async throws {
        let porter = Porter()
        porter.hand.withLock { ($0.page, $0.waitFails) = ("https://calendar.example/allow", "you said no there") }
        let door = ServerDoor(try server(signIn), porter, factory: "acme")
        door.begin()
        await door.settled()
        #expect(door.stage == .failed("you said no there"))
        porter.hand.withLock { $0.waitFails = nil }
        door.connect()
        await door.settled()
        #expect(door.stage == .connected)
        #expect(porter.asked.last == #"mcp.connect_wait {"factory":"acme","server":"calendar"}"#)
    }

    /// The service says which page it is, so it could say anything.
    @Test(arguments: [
        "file:///etc/passwd", "http://calendar.example/allow", "javascript:alert(1)", "forge://x",
        "https://", "calendar.example", "https://apple.com@calendar.example/", "",
    ])
    func onlyAWebPageIsOpened(page: String) async throws {
        #expect(ServerDoor.page(page) == nil)
        let porter = Porter()
        porter.hand.withLock { $0.page = page }
        let door = ServerDoor(try server(signIn), porter, factory: "acme")
        door.begin()
        await door.settled()
        if case .failed = door.stage {} else { Issue.record("\(door.stage)") }
        #expect(porter.asked.count == 1, "nothing waits for it")
    }

    @Test func aPageOnThisMacIsOpened() {
        #expect(ServerDoor.page("http://127.0.0.1:8080/x") != nil)
        #expect(ServerDoor.page("https://calendar.example/allow?a=b") != nil)
    }

    @Test func whatComesAfterYouClosedItChangesNothing() async throws {
        let porter = Porter()
        porter.hand.withLock { $0.holdsStart = true }
        let door = ServerDoor(try server(token), porter, factory: "acme")
        door.connect(["token": "abcdefgh"])
        door.cancel()
        porter.hand.withLock { $0.holdsStart = false }
        await door.settled()
        #expect(door.stage == .starting)
    }

    /// Nor in a log or a crash report.
    @Test func noValueIsPrinted() {
        let secret = SecretSetParams(factory: "acme", name: "NPM_TOKEN", value: "s3cret-value")
        let connect = ConnectParams(factory: "acme", server: "x", values: ["token": "s3cret-value"])
        for words in ["\(secret)", String(reflecting: secret), "\(connect)", String(reflecting: connect)] {
            #expect(!words.contains("s3cret"), "\(words)")
        }
        var dumped = ""
        dump(secret, to: &dumped)
        dump(connect, to: &dumped)
        #expect(!dumped.contains("s3cret"))
    }

    @Test func secretsGoByName() async throws {
        let porter = Porter()
        let store = FactoryStore(id: "acme", link: porter, clock: .demo())
        #expect(await store.set(secret: "NPM_TOKEN", to: "s3cret-value") == nil)
        #expect(await store.delete(secret: "NPM_TOKEN") == nil)
        #expect(await store.disconnect(server: "x") == nil)
        #expect(porter.asked.contains(#"secret.set {"factory":"acme","name":"NPM_TOKEN","value":"s3cret-value"}"#))
        #expect(porter.asked.contains(#"secret.delete {"factory":"acme","name":"NPM_TOKEN"}"#))
        #expect(porter.asked.contains(#"mcp.disconnect {"factory":"acme","server":"x"}"#))
    }

    /// A phone's link has no way to.
    @Test func overAPhonesLinkNoneIsSetOrConnected() async throws {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        #expect(store.door(to: try server(token)) == nil)
        #expect(await store.set(secret: "NPM_TOKEN", to: "s3cret-value") != nil)
        #expect(await store.delete(secret: "NPM_TOKEN") != nil)
        #expect(await store.disconnect(server: "x") != nil)
        #expect(link.asked() == [])
    }
}

@Test func forgedsServersAndSecretsAreRead() throws {
    let servers = try Wire.decode(
        [ServerInfo].self,
        from: Data(
            #"""
            [{"id":"a","reach":"x","instances":"shared","running":true,"tools":3,"last_error":null,
              "connect":{"kind":"values","names":["K"]},"connected":true},
             {"id":"b","reach":"x","instances":"shared","running":false,"tools":null,
              "last_error":"it stopped","connect":{"kind":"sign_in"},"connected":false},
             {"id":"c","reach":"x","instances":"shared","running":false,"tools":null,
              "last_error":null,"connect":{"kind":"smoke"},"connected":false}]
            """#.utf8))
    #expect(servers.map(\.connect) == [.values(["K"]), .signIn, .other("smoke")])
}
