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
        /// Why what's narrowed isn't taken.
        var widens: String?
        var folder: String? = "~/code/shop"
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
        case .starterSuggest:
            let folder = hand.withLock(\.folder).map { "\"\($0)\"" } ?? "null"
            let refused = hand.withLock(\.widens).map { "[\"\($0)\"]" } ?? "[]"
            return Data(
                #"""
                {"folder":\#(folder),"found":"a Rust project","bots":[
                 {"id":"lead","name":"Lead","job":"Leads","permissions":"asks","bot_toml":"","ticked":true},
                 {"id":"qa","name":"QA","job":"Tests","permissions":"reads","bot_toml":"","ticked":true,"refused":\#(refused)},
                 {"id":"scout","name":"Scout","job":"Looks","permissions":"reads","bot_toml":"","ticked":false,"why":"later"}]}
                """#.utf8)
        case .starterAdd: return Data(#"{"bots":["qa"],"files":[]}"#.utf8)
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
        #expect(FactoryStore(id: "acme", link: link, clock: .demo()).firstBots() == nil)
        #expect(link.asked() == [])
    }

    /// Nothing in your folder is read before your yes.
    @Test func yourFolderIsReadOnlyOnYourYes() async {
        for may in [true, false] {
            let link = Empty()
            let first = FirstBots(link, factory: "shop", here: ["lead"])
            first.begin()
            await first.settled()
            #expect(first.stage == .asks(folder: "~/code/shop"))
            first.mayRead(may)
            await first.settled()
            #expect(first.stage == .helps(found: may ? "a Rust project" : nil, unread: nil))
            first.answer = "tests"
            first.suggestBots()
            await first.settled()
            let reads = link.asked.map { $0.contains(#""read":true"#) }
            #expect(reads == (may ? [false, true, true] : [false, false]))
            #expect(first.picks.map(\.id) == ["qa", "scout"], "not one that's there")
            #expect(first.picks.map(\.isTicked) == [true, false])
        }
    }

    @Test func onlyTheTickedAreAdded() async {
        let link = Empty()
        link.hand.withLock { $0.folder = nil }
        let first = FirstBots(link, factory: "shop", here: ["lead"])
        first.begin()
        await first.settled()
        #expect(first.stage == .helps(found: nil, unread: nil), "there's no folder to ask about")
        first.suggestBots()
        await first.settled()
        link.hand.withLock { $0.refuses = "no" }
        first.add()
        await first.settled()
        #expect(first.stage == .picks && first.problem == "no")
        link.hand.withLock { $0.refuses = nil }
        first.add()
        await first.settled()
        #expect(first.stage == .added(["qa"]))
        #expect(link.asked.last == #"starter.add {"bots":["qa"],"factory":"shop","narrowed":{}}"#)
        let count = link.asked.count
        first.picks = first.picks.map { FirstBots.Pick(bot: $0.bot, isTicked: false) }
        first.add()
        #expect(link.asked.count == count)
    }

    /// Of the bots you add, those you let do less are added so.
    @Test func aBotCanDoLessBeforeItsAdded() async {
        let link = Empty()
        link.hand.withLock { $0.folder = nil }
        let first = FirstBots(link, factory: "shop", here: ["lead"])
        first.begin()
        await first.settled()
        first.suggestBots()
        await first.settled()
        link.hand.withLock { $0.widens = "that's more" }
        #expect(await first.narrow("qa", to: "more") == "that's more")
        #expect(first.picks.first?.rules == "")
        link.hand.withLock { $0.widens = nil }
        #expect(await first.narrow("qa", to: "less") == nil)
        #expect(await first.narrow("scout", to: "less") == nil)
        #expect(first.picks.map(\.isTicked) == [true, false], "what you ticked stays")
        first.add()
        await first.settled()
        #expect(link.asked.last == #"starter.add {"bots":["qa"],"factory":"shop","narrowed":{"qa":"less"}}"#)
        #expect(await first.narrow("qa", to: "less") != nil, "it's added already")
    }
}
