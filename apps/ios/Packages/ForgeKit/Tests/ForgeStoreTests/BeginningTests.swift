import ForgeDemo
import ForgeWire
import Foundation
import Synchronization
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// A forged without a factory, in a test's hands.
private final class Empty: DeskLink {
    struct Hand {
        var made: String?
        var refuses: String?
        var asked: [String] = []
    }
    let hand = Mutex(Hand())
    private let state = AsyncStream<LinkState>.makeStream()

    var states: AsyncStream<LinkState> { state.stream }
    var notes: AsyncStream<Note> { AsyncStream { _ in } }
    let canSend = true
    var asked: [String] { hand.withLock(\.asked) }

    func connect() { state.continuation.yield(.open(Hello(mac: "studio"))) }
    func close() {}
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        guard method == .factoryList else { throw LinkError.noAnswer }
        let made = hand.withLock(\.made).map { #"{"id":"\#($0)","name":"\#($0)","state":"ok"}"# }
        return Data("[\(made ?? "")]".utf8)
    }

    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        let given = try JSONSerialization.data(
            withJSONObject: JSONSerialization.jsonObject(with: params),
            options: [.sortedKeys, .withoutEscapingSlashes])
        hand.withLock { $0.asked.append("\(method.rawValue) \(String(decoding: given, as: UTF8.self))") }
        if let why = hand.withLock(\.refuses) {
            throw LinkError.refused(
                try Wire.decode(RpcError.self, from: Data(#"{"code":5,"message":"\#(why)"}"#.utf8)))
        }
        switch method {
        case .factoryInit:
            hand.withLock { $0.made = "shop" }
            return Data("{}".utf8)
        default: throw LinkError.noAnswer
        }
    }
}

@MainActor
@Suite(.timeLimit(.minutes(1))) struct BeginningTests {
    private let home = URL(filePath: "/Users/made-up")

    @Test func theFactorysFolderFollowsYourCodesUntilYouChoose() {
        let new = NewFactory(home: home)
        #expect(NewFactory.written(new.place, home: home) == "~/factories/my-factory")
        new.code = home.appending(path: "code/Web Shop")
        #expect(NewFactory.written(new.place, home: home) == "~/factories/web-shop")
        new.place = home.appending(path: "bots")
        new.code = home.appending(path: "code/till")
        #expect(NewFactory.written(new.place, home: home) == "~/bots")
        #expect(NewFactory.written(URL(filePath: "/Users/made-upon/x"), home: home) == "/Users/made-upon/x")
    }

    @Test func aFolderThatWontDoIsToldBeforeForgedIsAsked() async throws {
        let link = Empty()
        let session = Session(link: link, clock: .demo())
        let new = NewFactory(home: home)
        new.place = home.appending(path: "2048")
        #expect(await new.make(in: session) == false)
        #expect(new.problem?.contains("needs a letter") == true)
        // One that's there is never taken for a new one.
        let there = URL.temporaryDirectory.appending(path: "forge-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: there, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: there) }
        try Data().write(to: there.appending(path: "forge.toml"))
        new.place = there
        #expect(await new.make(in: session) == false)
        #expect(new.problem?.contains("already") == true)
        new.place = home.appending(path: "ok")
        new.code = home.appending(path: "2048")
        #expect(await new.make(in: session) == false)
        #expect(link.asked == [])
    }

    @Test func itsMadeAndShown() async throws {
        let link = Empty()
        let session = Session(link: link, clock: .demo())
        session.start()
        while session.factories.value == nil { try await Task.sleep(for: .milliseconds(5)) }
        #expect(session.shown == nil)
        let new = NewFactory(home: home)
        new.code = home.appending(path: "code/shop")
        link.hand.withLock { $0.refuses = "that folder is full" }
        #expect(await new.make(in: session) == false)
        #expect(new.problem == "that folder is full" && session.shown == nil)
        link.hand.withLock { $0.refuses = nil }
        #expect(await new.make(in: session))
        #expect(session.shown?.id == "shop")
        #expect(
            link.asked.last
                == #"factory.init {"folder":{"name":"shop","path":"/Users/made-up/code/shop"},"id":"shop","name":"shop","path":"/Users/made-up/factories/shop"}"#)
        session.end()
    }

    /// A paired Mac makes none on the other.
    @Test func overAPhonesLinkNoneIsMade() async {
        let link = FakeLink()
        let session = Session(link: link, clock: .demo())
        let new = NewFactory(home: home)
        #expect(await new.make(in: session) == false)
        #expect(link.asked() == [])
    }
}
