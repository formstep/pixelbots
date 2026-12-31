import Foundation
import Testing

@testable import ForgeLink
@testable import ForgeStore
@testable import ForgeWire

/// What you wrote and the Mac doesn't have yet, on disk (docs/spec-ios.md
/// §9.3, §10.2).
@MainActor
@Suite(.timeLimit(.minutes(1))) final class OutboxTests {
    private static let day = 24 * 60 * 60.0

    /// The Mac's own, as the pairing makes it.
    private let mac = FileManager.default.temporaryDirectory
        .appending(path: "forge-outbox-\(UUID().uuidString)", directoryHint: .isDirectory)

    init() throws {
        try FileManager.default.createDirectory(at: mac, withIntermediateDirectories: true)
    }

    deinit { try? FileManager.default.removeItem(at: mac) }

    private var outbox: URL { mac.appending(path: "acme/outbox") }

    private func names() -> [String] {
        ((try? FileManager.default.contentsOfDirectory(atPath: outbox.path)) ?? []).sorted()
    }

    private func onDisk() throws -> [Outbox.Kept] {
        try names().map {
            try JSONDecoder().decode(
                Outbox.Kept.self, from: Data(contentsOf: outbox.appending(path: $0)))
        }
    }

    /// The app as it's started: nothing of the one before is in memory.
    private func start() async throws -> (World, FactoryStore) {
        let world = try await World.open(in: mac)
        let store = try world.acme
        store.show([.runs, .chat(.lead)])
        await world.session.settled()
        _ = world.link.asked()
        return (world, store)
    }

    private func isAway(_ world: World) async throws {
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
    }

    private func post(_ world: World) throws -> PostParams {
        try Wire.decode(PostParams.self, from: try #require(world.link.last(.channelPost)))
    }

    // MARK: Before it's sent

    @Test func aMessageIsOnDiskBeforeItsSentAndGoneOnceItsThere() async throws {
        let (world, store) = try await start()
        world.link.hold(.channelPost)
        let sending = Task { await store.send("Go", to: .lead) }
        try await world.until { world.link.isHolding }
        let kept = try #require(try onDisk().first)
        let sent = try post(world)
        #expect(kept.text == "Go" && kept.place == "all" && kept.refusal == nil)
        #expect(kept.request.uuidString.lowercased() == sent.requestId, "the id it's sent by")
        #expect(kept.firstSent == store.now)
        world.link.letGo()
        _ = await sending.value
        #expect(names() == [])
    }

    /// Sent without that, the next start couldn't tell it from another.
    @Test func whatCantBeKeptIsntSent() async throws {
        let (world, store) = try await start()
        try FileManager.default.removeItem(at: mac)
        #expect(await store.send("Go", to: .lead) == .refused(ChatStore.notKept))
        #expect(world.link.asked() == [])
        let chat = store.chat(.lead)
        let id = try #require(chat.outgoing.first?.id)
        #expect(chat.outgoing.map(\.state) == [.refused(ChatStore.notKept)])
        #expect(!FileManager.default.fileExists(atPath: mac.path), "a forgotten Mac's isn't made again")
        #expect(await store.sendAgain(id, in: .lead) == .refused(ChatStore.notKept))
        #expect(world.link.asked() == [])
        try FileManager.default.createDirectory(at: mac, withIntermediateDirectories: true)
        _ = await store.sendAgain(id, in: .lead)
        #expect(chat.outgoing == [] && world.link.asked() == ["channel.post acme all"])
        // A page has its words back.
        try FileManager.default.removeItem(at: mac)
        #expect(await store.send("Go", to: .lead, fromPage: true) == .refused(ChatStore.notKept))
        #expect(chat.outgoing == [])
    }

    // MARK: After iOS ended the app

    @Test func aMessageThatWasBeingSentIsThereAgainAndGoesByItsId() async throws {
        let (world, store) = try await start()
        world.link.hold(.channelPost)
        Task { await store.send("Go", to: .lead) }
        try await world.until { world.link.isHolding }
        let first = try post(world)

        let next = World(in: mac)
        next.session.start()
        try await next.connect()
        // Soon after, it goes by itself, from any chat.
        try await next.until { next.link.last(.channelPost) != nil }
        #expect(try post(next) == first)
        try await next.until { self.names().isEmpty }
        #expect(try next.acme.chat(.lead).outgoing == [])
        world.link.letGo()
    }

    @Test func whatWasntSentIsThereAgainAsItWas() async throws {
        let (world, store) = try await start()
        world.link.fail(.channelPost, .refused(RpcError(code: 3, message: "not now")))
        _ = await store.send("refused", to: .lead)
        world.link.fail(.channelPost, .cut)
        _ = await store.send("unconfirmed", to: .card(85))
        world.link.fail(.channelPost, .noAnswer)
        _ = await store.send("another", to: .project("shop"))
        try await isAway(world)
        for text in ["one", "two", "three"] { _ = await store.send(text, to: .lead) }
        let before = store.chat(.lead).outgoing

        let next = World(in: mac)
        next.pass(11 * 60)
        next.session.start()
        try await next.connect()
        let again = try next.acme
        #expect(again.chat(.lead).outgoing == before, "in the order they were written")
        #expect(before.map(\.state) == [.refused("not now"), .held, .held, .held])
        #expect(again.chat(.card(85)).outgoing.map(\.state) == [.unconfirmed])
        #expect(again.chat(.project("shop")).outgoing.map(\.text) == ["another"])
        #expect(next.link.last(.channelPost) == nil, "nothing goes by itself hours later")
        // One more comes after them.
        try await isAway(next)
        _ = await again.send("four", to: .lead)
        let last = try await start().1
        #expect(last.chat(.lead).outgoing.map(\.text) == ["refused", "one", "two", "three", "four"])
    }

    @Test func aDeletedMessageStaysDeleted() async throws {
        let (world, store) = try await start()
        try await isAway(world)
        _ = await store.send("Go", to: .lead)
        store.chat(.lead).delete(try #require(store.chat(.lead).outgoing.first?.id))
        #expect(names() == [])
        #expect(try await start().1.chat(.lead).outgoing == [])
    }

    /// Else it would be back at the next start, and might be sent then.
    @Test func oneWhoseFileStaysIsntDeleted() async throws {
        let (world, store) = try await start()
        try await isAway(world)
        _ = await store.send("Go", to: .lead)
        let files = FileManager.default
        try files.setAttributes([.posixPermissions: 0o500], ofItemAtPath: outbox.path)
        defer { try? files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: outbox.path) }
        store.chat(.lead).delete(try #require(store.chat(.lead).outgoing.first?.id))
        #expect(store.chat(.lead).outgoing.map(\.text) == ["Go"] && names().count == 1)
    }

    /// It keeps none of the others back, and isn't deleted either.
    @Test func aFileThatCantBeReadHurtsNoOther() async throws {
        let (world, store) = try await start()
        try await isAway(world)
        _ = await store.send("one", to: .lead)
        _ = await store.send("two", to: .lead)
        let name = try #require(names().first { name in
            store.chat(.lead).outgoing[0].id.uuidString.lowercased() + ".json" == name
        })
        try Data("{".utf8).write(to: outbox.appending(path: name))
        // Another's under a name of its own would be sent beside it.
        let other = try #require(names().first { $0 != name })
        try FileManager.default.copyItem(
            at: outbox.appending(path: other), to: outbox.appending(path: "copy.json"))
        #expect(try await start().1.chat(.lead).outgoing.map(\.text) == ["two"])
        #expect(names().count == 3)
    }

    // MARK: Six days

    /// The Mac knows an id for 7 days. After that it would do it again.
    @Test func anIdIsUsedForSixDaysAtMost() async throws {
        let (world, store) = try await start()
        world.link.fail(.channelPost, .cut)
        _ = await store.send("Go", to: .lead)
        world.link.fail(.channelPost, nil)
        let first = try post(world)
        let next = World(in: mac)
        next.session.start()
        next.pass(6 * Self.day - 1)
        try await next.connect()
        let again = try next.acme
        let chat = again.chat(.lead)
        let message = try #require(chat.outgoing.first)
        #expect(!again.isTooOld(message))
        next.pass(1)
        #expect(again.isTooOld(message))
        #expect(await again.sendAgain(message.id, in: .lead) == .unconfirmed)
        #expect(next.link.last(.channelPost) == nil && chat.outgoing == [message])
        // It's taken back like any other.
        next.pass(-1)
        next.link.fail(.channelPost, .cut)
        _ = await again.sendAgain(message.id, in: .lead)
        #expect(try post(next).requestId == first.requestId)
        #expect(chat.outgoing.first?.firstSent == message.firstSent, "another try makes it no younger")
        chat.delete(message.id)
        #expect(chat.outgoing == [] && names() == [])
    }

    /// The Mac may have done it even if it's refused by now.
    @Test func aRefusedOneIsTooOldAsWell() async throws {
        let (world, store) = try await start()
        world.link.fail(.channelPost, .refused(RpcError(code: 3, message: "not now")))
        _ = await store.send("Go", to: .lead)
        world.link.fail(.channelPost, nil)
        _ = world.link.asked()
        world.pass(6 * Self.day)
        let id = try #require(store.chat(.lead).outgoing.first?.id)
        _ = await store.sendAgain(id, in: .lead)
        #expect(world.link.asked() == [] && store.chat(.lead).outgoing.count == 1)
    }

    /// A clock that was set back says nothing of how long ago it was.
    @Test func aClockSetBackMakesNothingYoung() async throws {
        let (world, store) = try await start()
        world.link.fail(.channelPost, .cut)
        _ = await store.send("Go", to: .lead)
        let message = try #require(store.chat(.lead).outgoing.first)
        world.pass(-6 * Self.day)
        #expect(store.isTooOld(message))
        world.pass(12 * Self.day)
        #expect(store.isTooOld(message))
    }

    /// One that never left the phone has no age: it's another try, by the
    /// same id, that nobody has seen.
    @Test func aMessageThatWasNeverTriedIsNeverTooOld() async throws {
        let (world, store) = try await start()
        world.link.fail(.channelPost, .notConnected)
        #expect(await store.send("Go", to: .lead) == .held)
        #expect(try onDisk().map(\.firstSent) == [nil])
        world.pass(30 * Self.day)
        #expect(!store.isTooOld(try #require(store.chat(.lead).outgoing.first)))
        // One that may be there stays so, whatever a later try says.
        world.link.fail(.channelPost, .cut)
        let id = try #require(store.chat(.lead).outgoing.first?.id)
        #expect(await store.sendAgain(id, in: .lead) == .unconfirmed)
        world.link.fail(.channelPost, .notConnected)
        #expect(await store.sendAgain(id, in: .lead) == .unconfirmed)
        #expect(try onDisk().map(\.firstSent) == [store.now])
    }

    /// Once you've looked it's another message, also after a restart.
    @Test func theNewIdOfOneTheMacStoppedInIsKept() async throws {
        let (world, store) = try await start()
        world.link.fail(.channelPost, .refused(RpcError(code: RpcError.conflict, message: "look")))
        _ = await store.send("Go", to: .lead)
        let first = try post(world)
        let kept = try #require(try onDisk().first)
        #expect(kept.request.uuidString.lowercased() != first.requestId)
        #expect(kept.firstSent == nil && kept.refusal == "look")
    }

    // MARK: Where

    /// The Mac says what its factories are called.
    @Test(arguments: ["../../x", "..", ".", "a/b", "", "Ä", "a%2Fb"])
    func aFactorysNameLeadsNowhereElse(id: String) throws {
        let inside = mac.appending(path: "mac", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: inside, withIntermediateDirectories: true)
        try? Outbox(of: id, in: inside).keep(
            Outgoing(id: UUID(), text: "Go", state: .held), of: .lead)
        #expect(try FileManager.default.contentsOfDirectory(atPath: mac.path) == ["mac"])
        let made = try FileManager.default.contentsOfDirectory(atPath: inside.path)
        #expect(made.count <= 1 && !made.contains("outbox"), "\(made)")
    }

    @Test func eachFactoryHasItsOwn() throws {
        let message = Outgoing(id: UUID(), text: "Go", state: .held)
        try Outbox(of: "acme", in: mac).keep(message, of: .lead)
        #expect(Outbox(of: "acme", in: mac).read().map(\.id) == [message.id])
        #expect(Outbox(of: "notes-app", in: mac).read() == [])
    }

    /// The Forge on this Mac, and the made-up one.
    @Test func withoutAFolderNothingIsWritten() throws {
        let box = Outbox(of: "acme", in: nil)
        try box.keep(Outgoing(id: UUID(), text: "Go", state: .held), of: .lead)
        #expect(box.read() == [])
        try box.remove(UUID())
    }
}
