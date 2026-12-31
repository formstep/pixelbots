import ForgeDemo
import ForgeText
import ForgeWire
import Foundation
import Testing

@testable import ForgeLink
@testable import ForgeStore

/// The made-up factory, whose answer to a delete is lost on the way. One that
/// isn't connected never got it.
private final class NoAnswerLink: DeskLink {
    private let demo = DemoLink()
    private let error: LinkError

    init(_ error: LinkError) { self.error = error }

    var states: AsyncStream<LinkState> { demo.states }
    var notes: AsyncStream<Note> { demo.notes }
    func connect() { demo.connect() }
    func close() { demo.close() }
    func call(_ method: ForgeWire.Method, _ params: Data) async throws -> Data {
        try await demo.call(method, params)
    }
    func call(_ method: DeskMethod, _ params: Data) async throws -> Data {
        guard method == .projectDelete else { return try await demo.call(method, params) }
        if error != .notConnected { _ = try await demo.call(method, params) }
        throw error
    }
}

/// ADR 71: a project that's deleted, here or elsewhere, leaves nothing of it
/// to show.
@MainActor
@Suite(.timeLimit(.minutes(1))) struct DeletingTests {
    private func mac() async -> FactoryStore {
        let store = FactoryStore(id: "acme", link: DemoLink(), clock: .demo())
        store.show([.projects, .boards])
        await store.settled()
        return store
    }

    @Test func whatGoesIsSaidBeforeItGoes() async throws {
        let store = await mac()
        let deleting = Deleting()
        await deleting.ask("csv import", in: store)
        guard case .goes(let what) = deleting.asked else { Issue.record("\(deleting.asked as Any)"); return }
        #expect(what.name == "csv import")
        #expect(store.project("csv import") != nil)
        deleting.asked = nil
        await deleting.delete(what)
        await store.settled()
        #expect(deleting.asked == nil)
        #expect(store.project("csv import") == nil && store.project("shop") != nil)
        // Said yes to twice, it says why there's nothing to delete.
        await deleting.delete(what)
        #expect(deleting.asked == .failed("there's no project `csv import`"))
    }

    @Test func aRefusalNamesNoCommand() async throws {
        let store = await mac()
        let deleting = Deleting()
        await deleting.ask("shop", in: store)
        let main = Deletion.refused(
            project: "shop", why: "It's the main project, which takes the work that names no other.")
        #expect(deleting.asked == main)
        // The dialog that's open stays what it is.
        await deleting.ask("csv import", in: store)
        #expect(deleting.asked == main)
    }

    /// A phone, or a Mac that's paired like one, has no way to ask.
    @Test func overAPhonesLinkNothingIsAsked() async {
        let link = FakeLink()
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        #expect(await store.deletion(of: "shop") == .refused(project: "shop", why: Unanswered.noWay.said))
        #expect(await store.delete(project: "shop") != nil)
        #expect(link.asked() == [])
    }

    /// `project.list` or `board.list` without checkout.
    private func without(_ method: ForgeWire.Method, _ key: String) async throws -> String {
        let data = try await DemoLink().call(method, Wire.encode(FactoryParams(factory: "acme")))
        let all = try #require(JSONSerialization.jsonObject(with: data) as? [[String: Any]])
        let left = all.filter { $0[key] as? String != "checkout" }
        #expect(left.count == all.count - 1)
        return String(decoding: try JSONSerialization.data(withJSONObject: left), as: UTF8.self)
    }

    /// The iPhone has its page, its chat and one of its cards open.
    @Test func aPhoneKeepsNothingOfAProjectThatWasDeleted() async throws {
        let world = try await World.open()
        let store = try world.acme
        let needs: Set<Need> = [
            .projects, .boards, .board(project: "checkout"), .newest(in: "checkout"), .chat(.project("checkout")),
            .card(40), .chat(.card(40)), .board(project: "shop"), .chat(.project("shop")), .card(83),
        ]
        store.show(needs)
        await store.settled()
        #expect(store[card: 40].value?.card.project == "checkout")
        let shops = store.chat(.project("shop")).messages.count
        store.chat(.project("checkout")).draft = "for nobody"

        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.answer(.boardList, try await without(.boardList, "project"))
        world.link.fail(.cardShow, .refused(RpcError(code: 4, message: "there's no card #40")))
        try await world.happen("project.deleted", "factory")

        #expect(store.project("checkout") == nil)
        #expect(store.boards.value?.contains { $0.project == "checkout" } == false)
        #expect(store[card: 40].value == nil && store[card: 40].problem == "there's no card #40")
        #expect(store.chat(.project("checkout")).draft.isEmpty)
        #expect(!store.hasNews(in: "checkout"))
        // What's another's stays.
        #expect(store[board: "shop"].value != nil && store[card: 83].value != nil)
        #expect(store.chat(.project("shop")).messages.count == shops && shops > 0)
    }

    /// Deleted while the phone was away: no event says so any more.
    @Test func itsGoneAfterATimeAwayToo() async throws {
        let world = try await World.open()
        let store = try world.acme
        store.show([.projects, .board(project: "checkout")])
        await store.settled()
        world.link.lose(.macAway)
        try await world.until { !world.session.isOpen }
        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.fail(.boardShow, .refused(RpcError(code: 4, message: "there's no project checkout")))
        try await world.connect()
        #expect(store.project("checkout") == nil && store[board: "checkout"].value == nil)
    }

    // MARK: What the Mac doesn't have yet

    /// A Mac's folder, as the pairing makes it, and what's written in it.
    private func folder() throws -> URL {
        let mac = FileManager.default.temporaryDirectory
            .appending(path: "forge-deleting-\(UUID().uuidString)", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: mac, withIntermediateDirectories: true)
        return mac
    }

    private func kept(in mac: URL) -> [String] {
        Outbox(of: "acme", in: mac).read().map(\.text).sorted()
    }

    /// The app started again, after checkout was deleted.
    private func startedWithoutCheckout(in mac: URL) async throws -> World {
        let world = World(in: mac)
        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.answer(.boardList, try await without(.boardList, "project"))
        world.session.start()
        try await world.connect()
        try world.acme.show([.projects])
        try await world.acme.settled()
        return world
    }

    /// Kept, it would go to a new project of the same name.
    @Test func whatWasntSentToItIsGoneAfterARestartToo() async throws {
        let mac = try folder()
        defer { try? FileManager.default.removeItem(at: mac) }
        let world = try await World.open(in: mac)
        let store = try world.acme
        store.show([.projects, .boards])
        await store.settled()
        world.link.fail(.channelPost, .notConnected)
        for (text, talk) in [
            ("its", Talk.project("checkout")), ("its card's", .card(40)), ("shop's", .project("shop")),
        ] {
            #expect(await store.send(text, to: talk) == .held)
        }
        #expect(kept(in: mac) == ["its", "its card's", "shop's"])

        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.answer(.boardList, try await without(.boardList, "project"))
        try await world.happen("project.deleted", "factory")
        try await world.until { self.kept(in: mac) == ["shop's"] }

        let next = World(in: mac)
        next.session.start()
        try await next.connect()
        #expect(try next.acme.chat(.project("checkout")).outgoing == [])
        #expect(try next.acme.chat(.card(40)).outgoing == [])
        #expect(try next.acme.chat(.project("shop")).outgoing.map(\.text) == ["shop's"])
    }

    /// Nothing that was read before the restart says which cards were its.
    @Test func whatWasntSentGoesWhenItWasDeletedWhileTheAppWasClosed() async throws {
        let mac = try folder()
        defer { try? FileManager.default.removeItem(at: mac) }
        let box = Outbox(of: "acme", in: mac)
        for (text, talk) in [
            ("its", Talk.project("checkout")), ("its card's", .card(40)), ("shop's", .project("shop")),
            ("shop's card's", .card(83)), ("lead's", .lead),
        ] {
            try box.keep(Outgoing(id: UUID(), text: text, state: .held), of: talk)
        }
        let world = try await startedWithoutCheckout(in: mac)
        try await world.until { self.kept(in: mac) == ["lead's", "shop's", "shop's card's"] }
        #expect(try world.acme.chat(.project("checkout")).outgoing == [])
        #expect(try world.acme.chat(.card(40)).outgoing == [])
        #expect(world.link.last(.channelPost) == nil)
    }

    /// A list that couldn't be read says nothing of what's gone.
    @Test func whatWasntSentStaysWhileTheListsArentRead() async throws {
        let mac = try folder()
        defer { try? FileManager.default.removeItem(at: mac) }
        let box = Outbox(of: "acme", in: mac)
        try box.keep(Outgoing(id: UUID(), text: "its", state: .held), of: .project("checkout"))
        try box.keep(Outgoing(id: UUID(), text: "its card's", state: .held), of: .card(40))
        let world = World(in: mac)
        let no = LinkError.refused(RpcError(code: 3, message: "not now"))
        world.link.fail(.projectList, no)
        world.link.fail(.boardList, no)
        world.session.start()
        try await world.connect()
        try world.acme.show([.projects, .boards])
        try await world.acme.settled()
        #expect(kept(in: mac) == ["its", "its card's"])
    }

    /// What the Mac says to it comes after its chat is gone.
    @Test func aMessageOnItsWayIsntKeptAgain() async throws {
        let mac = try folder()
        defer { try? FileManager.default.removeItem(at: mac) }
        let world = try await World.open(in: mac)
        let store = try world.acme
        store.show([.projects, .boards])
        await store.settled()
        world.link.fail(.channelPost, .refused(RpcError(code: 4, message: "there's no project checkout")))
        world.link.hold(.channelPost)
        let sending = Task { await store.send("its", to: .project("checkout")) }
        try await world.until { world.link.isHolding }
        #expect(kept(in: mac) == ["its"])
        world.link.answer(.projectList, try await without(.projectList, "name"))
        world.link.answer(.boardList, try await without(.boardList, "project"))
        store.show([.projects])
        try await world.happen("project.deleted", "factory")
        try await world.until { store.project("checkout") == nil }
        world.link.letGo()
        _ = await sending.value
        #expect(kept(in: mac) == [])
        #expect(store.chat(.project("checkout")).outgoing == [])
    }

    // MARK: No answer

    /// forged commits what's in every card's copy first, which can take
    /// longer than the app waits: it may be deleted all the same.
    @Test(arguments: [LinkError.noAnswer, .cut, .unreadable])
    func withoutAnAnswerItIsntSaidToHaveFailed(_ error: LinkError) async throws {
        let link = NoAnswerLink(error)
        let store = FactoryStore(id: "acme", link: link, clock: .demo())
        store.show([.projects])
        await store.settled()
        #expect(await store.delete(project: "csv import") == .unknown(project: "csv import"))
        await store.settled()
        #expect(store.project("csv import") == nil, "the list was read again")
    }

    /// It was never asked, so nothing was deleted.
    @Test func whatNeverReachedTheMacFailed() async {
        let store = FactoryStore(id: "acme", link: NoAnswerLink(.notConnected), clock: .demo())
        #expect(await store.delete(project: "csv import") == .failed(FactoryStore.notReached))
    }
}
